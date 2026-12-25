//! Virtio devices over MMIO: a disk, a keyboard and a mouse. `media.rs` has more.

use crate::cpu::{Cpu, RAM_BASE};
use crate::disk::Disk;
use crate::state::State;
use std::collections::VecDeque;

const MAX_QUEUE: u32 = 256;

#[derive(Default, Clone, Copy)]
struct Ring {
    size: u32,
    ready: bool,
    desc: u64,
    driver: u64,
    device: u64,
    seen: u16,
}

/// One piece of a request, already checked to be inside RAM.
#[derive(Default)]
pub struct Segment {
    pub at: usize,
    pub len: usize,
    pub writable: bool,
}

type Request = (u16, Vec<Segment>);

pub fn request_state(s: &mut State, request: &mut Request) {
    s.u16(&mut request.0);
    let mut segments: VecDeque<Segment> = core::mem::take(&mut request.1).into();
    s.queue(&mut segments, |s, segment| {
        s.usize(&mut segment.at);
        s.usize(&mut segment.len);
        s.bool(&mut segment.writable);
    });
    request.1 = segments.into();
}

/// Reads a device's configuration, which starts at 0x100.
pub fn config_bytes(config: &[u8], at: u64, size: usize) -> Option<u64> {
    let at = at.checked_sub(0x100)? as usize;
    let byte = |i: usize| config.get(at + i).copied().unwrap_or(0) as u64;
    Some((0..size).rev().fold(0, |v, i| v << 8 | byte(i)))
}

/// The registers and rings that every virtio device has.
pub struct Transport {
    device_id: u32,
    features: u64,
    feature_page: u32,
    status: u32,
    selected: usize,
    queues: usize,
    rings: [Ring; 4],
    pub interrupt: u32,
    pub notified: bool,
}

fn get(ram: &[u8], pa: u64, size: usize) -> Option<u64> {
    let at = pa.checked_sub(RAM_BASE)? as usize;
    let bytes = ram.get(at..at.checked_add(size)?)?;
    Some(bytes.iter().rev().fold(0, |v, &b| v << 8 | b as u64))
}

fn put(ram: &mut [u8], pa: u64, size: usize, v: u64) {
    if let Some(at) = pa.checked_sub(RAM_BASE) {
        if let Some(bytes) = ram.get_mut(at as usize..at as usize + size) {
            bytes.copy_from_slice(&v.to_le_bytes()[..size]);
        }
    }
}

impl Transport {
    pub fn new(device_id: u32, queues: usize, features: u64) -> Self {
        Transport {
            device_id,
            features: features | 1 << 32,
            feature_page: 0,
            status: 0,
            selected: 0,
            queues,
            rings: [Ring::default(); 4],
            interrupt: 0,
            notified: false,
        }
    }

    pub fn load(&self, at: u64) -> u32 {
        match at {
            0x000 => 0x7472_6976,
            0x004 => 2,
            0x008 => self.device_id,
            0x00c => 0x554d_4551,
            0x010 if self.feature_page < 2 => (self.features >> (32 * self.feature_page)) as u32,
            0x034 if self.selected < self.queues => MAX_QUEUE,
            0x044 => self.rings[self.selected.min(3)].ready as u32,
            0x060 => self.interrupt,
            0x070 => self.status,
            _ => 0,
        }
    }

    pub fn store(&mut self, at: u64, v: u32) {
        let low = |old: u64| old & !0xffff_ffff | v as u64;
        let high = |old: u64| old & 0xffff_ffff | (v as u64) << 32;
        let ring = &mut self.rings[self.selected.min(3)];
        match at {
            0x014 => self.feature_page = v,
            0x030 => self.selected = v as usize,
            0x038 => ring.size = v.min(MAX_QUEUE),
            0x044 => {
                ring.ready = v != 0;
                ring.seen = 0;
            }
            0x050 => self.notified = true,
            0x064 => self.interrupt &= !v,
            0x070 => {
                self.status = v;
                if v == 0 {
                    self.rings = [Ring::default(); 4];
                    self.interrupt = 0;
                    self.notified = false;
                }
            }
            0x080 => ring.desc = low(ring.desc),
            0x084 => ring.desc = high(ring.desc),
            0x090 => ring.driver = low(ring.driver),
            0x094 => ring.driver = high(ring.driver),
            0x0a0 => ring.device = low(ring.device),
            0x0a4 => ring.device = high(ring.device),
            _ => {}
        }
    }

    /// Takes the next request the driver has queued.
    pub fn next(&mut self, ram: &[u8], queue: usize) -> Option<Request> {
        let ring = &mut self.rings[queue];
        if !ring.ready || ring.size == 0 {
            return None;
        }
        let latest = get(ram, ring.driver + 2, 2)? as u16;
        if latest == ring.seen {
            return None;
        }
        let slot = ring.seen as u64 % ring.size as u64;
        let head = get(ram, ring.driver + 4 + slot * 2, 2)? as u16;
        ring.seen = ring.seen.wrapping_add(1);
        let mut segments = Vec::new();
        let mut index = head as u64;
        for _ in 0..ring.size {
            let at = ring.desc + index * 16;
            let flags = get(ram, at + 12, 2)?;
            let pa = get(ram, at, 8)?;
            let len = get(ram, at + 8, 4)? as usize;
            let start = pa.checked_sub(RAM_BASE)? as usize;
            ram.get(start..start.checked_add(len)?)?;
            segments.push(Segment { at: start, len, writable: flags & 2 != 0 });
            if flags & 1 == 0 {
                break;
            }
            index = get(ram, at + 14, 2)?;
        }
        Some((head, segments))
    }

    pub fn finish(
        &mut self, ram: &mut [u8], cpu: &mut Cpu, queue: usize, head: u16, written: usize,
    ) {
        let ring = self.rings[queue];
        let used = get(ram, ring.device + 2, 2).unwrap_or(0) as u16;
        let at = ring.device + 4 + (used as u64 % ring.size as u64) * 8;
        put(ram, at, 4, head as u64);
        put(ram, at + 4, 4, written as u64);
        put(ram, ring.device + 2, 2, used.wrapping_add(1) as u64);
        for (pa, len) in [(at, 8), (ring.device + 2, 2)] {
            let start = pa.wrapping_sub(RAM_BASE) as usize;
            if start < ram.len() - 8 {
                cpu.ram_written(start, len);
            }
        }
        self.interrupt |= 1;
    }

    pub fn state(&mut self, s: &mut State) {
        s.u32(&mut self.feature_page);
        s.u32(&mut self.status);
        s.usize(&mut self.selected);
        for ring in &mut self.rings {
            s.u32(&mut ring.size);
            s.bool(&mut ring.ready);
            s.u64(&mut ring.desc);
            s.u64(&mut ring.driver);
            s.u64(&mut ring.device);
            s.u16(&mut ring.seen);
        }
        s.u32(&mut self.interrupt);
        s.bool(&mut self.notified);
    }
}

pub struct Block {
    pub queue: Transport,
    capacity: u64,
    waiting: VecDeque<Request>,
    /// Set when the host delivers data that a request was waiting for.
    pub retry: bool,
}

impl Block {
    pub fn new(size: usize) -> Self {
        // Offer the flush command, so file systems can order their writes.
        Block {
            queue: Transport::new(2, 1, 1 << 9),
            capacity: size as u64 / 512,
            waiting: VecDeque::new(),
            retry: false,
        }
    }

    pub fn load(&self, at: u64, size: usize) -> u64 {
        config_bytes(&self.capacity.to_le_bytes(), at, size)
            .unwrap_or_else(|| self.queue.load(at) as u64)
    }

    pub fn store(&mut self, at: u64, v: u32) {
        self.queue.store(at, v);
        if at == 0x070 && v == 0 {
            self.waiting.clear();
        }
    }

    pub fn service(&mut self, ram: &mut [u8], cpu: &mut Cpu, disk: &mut Disk) {
        if self.queue.notified {
            self.queue.notified = false;
            while let Some(request) = self.queue.next(ram, 0) {
                self.waiting.push_back(request);
            }
            self.retry = true;
        }
        if !self.retry {
            return;
        }
        self.retry = false;
        for _ in 0..self.waiting.len() {
            if let Some((head, segments)) = self.waiting.pop_front() {
                match Self::perform(ram, cpu, disk, &segments) {
                    Some(written) => self.queue.finish(ram, cpu, 0, head, written),
                    None => self.waiting.push_back((head, segments)),
                }
            }
        }
    }

    /// Carries out a request. Returns None if its data is not here yet.
    fn perform(ram: &mut [u8], cpu: &mut Cpu, disk: &mut Disk, s: &[Segment]) -> Option<usize> {
        let (Some(first), Some(last)) = (s.first(), s.last()) else { return Some(0) };
        if s.len() < 2 || first.len < 16 || last.len < 1 {
            return Some(0);
        }
        let kind = get(ram, first.at as u64 + RAM_BASE, 4)?;
        let sector = get(ram, first.at as u64 + RAM_BASE + 8, 8)? as usize;
        let data = &s[1..s.len() - 1];
        let total: usize = data.iter().map(|d| d.len).sum();
        let mut written = 1;
        let mut status = 0;
        let start = sector.saturating_mul(512);
        match kind {
            0 | 1 if start.saturating_add(total) > disk.size() => status = 1,
            0 | 1 => {
                if !disk.ready(start, total) {
                    return None;
                }
                let mut at = start;
                for d in data {
                    let part = &mut ram[d.at..d.at + d.len];
                    if kind == 1 {
                        disk.write(at, part);
                    } else if d.writable {
                        disk.read(at, part);
                        cpu.ram_written(d.at, d.len);
                        written += d.len;
                    }
                    at += d.len;
                }
            }
            4 => {}
            _ => status = 2,
        }
        ram[last.at] = status;
        cpu.ram_written(last.at, 1);
        Some(written)
    }

    pub fn state(&mut self, s: &mut State) {
        self.queue.state(s);
        s.queue(&mut self.waiting, request_state);
        // Requests may be waiting for data that has to be asked for again.
        self.retry = true;
    }
}

const EV_SYN: u16 = 0;
const EV_KEY: u16 = 1;
const EV_REL: u16 = 2;
const EV_ABS: u16 = 3;
const BTN_LEFT: u16 = 0x110;
const REL_WHEEL: u16 = 8;
/// The mouse reports positions from 0 to this, whatever the screen size.
pub const POINTER_MAX: u32 = 32767;
/// Linux keeps only 64 unread input events and drops the rest, so fast input
/// such as pasted text is spread out: one change per 4 ms, in clock ticks.
const INPUT_GAP: u64 = 40_000;

pub struct Input {
    pub events: Transport,
    is_mouse: bool,
    select: u8,
    subselect: u8,
    pending: VecDeque<(u16, u16, u32)>,
    next_at: u64,
}

impl Input {
    pub fn keyboard() -> Self {
        Self::new(false)
    }

    pub fn mouse() -> Self {
        Self::new(true)
    }

    fn new(is_mouse: bool) -> Self {
        Input {
            events: Transport::new(18, 2, 0),
            is_mouse,
            select: 0,
            subselect: 0,
            pending: VecDeque::new(),
            next_at: 0,
        }
    }

    /// When there is input waiting its turn, the time it will be sent.
    pub fn due(&self) -> Option<u64> {
        (!self.pending.is_empty()).then_some(self.next_at)
    }

    /// The configuration the driver asked about.
    fn config(&self) -> Vec<u8> {
        let bits = |list: &[u16]| {
            let mut map = vec![0u8; 128];
            for &bit in list {
                map[bit as usize / 8] |= 1 << (bit % 8);
            }
            while map.last() == Some(&0) {
                map.pop();
            }
            map
        };
        match (self.select, self.subselect as u16) {
            (1, 0) if self.is_mouse => b"Mouse".to_vec(),
            (1, 0) => b"Keyboard".to_vec(),
            (0x11, EV_KEY) if self.is_mouse => bits(&[BTN_LEFT, BTN_LEFT + 1, BTN_LEFT + 2]),
            (0x11, EV_KEY) => bits(&(1..=127).collect::<Vec<u16>>()),
            (0x11, EV_REL) if self.is_mouse => bits(&[REL_WHEEL]),
            (0x11, EV_ABS) if self.is_mouse => bits(&[0, 1]),
            (0x12, 0 | 1) if self.is_mouse => {
                let mut info = vec![0; 20];
                info[4..8].copy_from_slice(&POINTER_MAX.to_le_bytes());
                info
            }
            _ => Vec::new(),
        }
    }

    pub fn load(&self, at: u64, size: usize) -> u64 {
        if at < 0x100 {
            return self.events.load(at) as u64;
        }
        let config = self.config();
        let byte = |i: usize| match i {
            0 => self.select,
            1 => self.subselect,
            2 => config.len() as u8,
            _ if i >= 8 => config.get(i - 8).copied().unwrap_or(0),
            _ => 0,
        };
        let at = at as usize - 0x100;
        (0..size).rev().fold(0, |v, i| v << 8 | byte(at + i) as u64)
    }

    pub fn store(&mut self, at: u64, v: u32) {
        match at {
            0x100 => self.select = v as u8,
            0x101 => self.subselect = v as u8,
            _ => self.events.store(at, v),
        }
    }

    pub fn state(&mut self, s: &mut State) {
        self.events.state(s);
        s.u8(&mut self.select);
        s.u8(&mut self.subselect);
        s.queue(&mut self.pending, |s, event| {
            s.u16(&mut event.0);
            s.u16(&mut event.1);
            s.u32(&mut event.2);
        });
        s.u64(&mut self.next_at);
    }

    fn push(&mut self, events: &[(u16, u16, u32)]) {
        // Drop input rather than queue it for ever if nothing is listening.
        if self.pending.len() < 200_000 {
            self.pending.extend(events);
            self.pending.push_back((EV_SYN, 0, 0));
        }
    }

    pub fn key(&mut self, code: u16, down: bool) {
        self.push(&[(EV_KEY, code, down as u32)]);
    }

    pub fn move_to(&mut self, x: u32, y: u32) {
        self.push(&[(EV_ABS, 0, x.min(POINTER_MAX)), (EV_ABS, 1, y.min(POINTER_MAX))]);
    }

    pub fn button(&mut self, index: u16, down: bool) {
        self.push(&[(EV_KEY, BTN_LEFT + index.min(2), down as u32)]);
    }

    pub fn wheel(&mut self, steps: i32) {
        self.push(&[(EV_REL, REL_WHEEL, steps as u32)]);
    }

    pub fn service(&mut self, ram: &mut [u8], cpu: &mut Cpu) {
        if self.events.notified {
            self.events.notified = false;
            // Queue 1 carries keyboard lights, which we accept and ignore.
            while let Some((head, _)) = self.events.next(ram, 1) {
                self.events.finish(ram, cpu, 1, head, 0);
            }
        }
        while let Some(&(kind, code, value)) = self.pending.front() {
            if cpu.now() < self.next_at {
                break;
            }
            let Some((head, segments)) = self.events.next(ram, 0) else { break };
            self.pending.pop_front();
            if let Some(s) = segments.first().filter(|s| s.len >= 8 && s.writable) {
                let event = kind as u64 | (code as u64) << 16 | (value as u64) << 32;
                ram[s.at..s.at + 8].copy_from_slice(&event.to_le_bytes());
                cpu.ram_written(s.at, 8);
            }
            self.events.finish(ram, cpu, 0, head, 8);
            if kind == EV_SYN {
                self.next_at = cpu.now() + INPUT_GAP;
            }
        }
    }
}
