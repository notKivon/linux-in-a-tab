//! More virtio devices: a network card, a line to the web page, and sound.

use crate::cpu::Cpu;
use crate::state::State;
use crate::virtio::{config_bytes, Segment, Transport};
use std::collections::VecDeque;

/// Copies data into the parts of a request that the device may write.
fn fill(ram: &mut [u8], cpu: &mut Cpu, segments: &[Segment], mut data: &[u8]) -> usize {
    let mut written = 0;
    for s in segments.iter().filter(|s| s.writable) {
        let n = s.len.min(data.len());
        ram[s.at..s.at + n].copy_from_slice(&data[..n]);
        cpu.ram_written(s.at, n);
        data = &data[n..];
        written += n;
    }
    written
}

/// Joins the parts of a request that the driver wrote.
fn gather(ram: &[u8], segments: &[Segment]) -> Vec<u8> {
    let mut data = Vec::new();
    for s in segments.iter().filter(|s| !s.writable) {
        data.extend_from_slice(&ram[s.at..s.at + s.len]);
    }
    data
}

/// A network card. The host plays the part of the whole network.
pub struct Net {
    pub line: Transport,
    /// Frames from the guest, and frames on their way to it.
    pub sent: VecDeque<Vec<u8>>,
    pub arrived: VecDeque<Vec<u8>>,
}

const MAC: [u8; 6] = [0x52, 0x54, 0, 0x12, 0x34, 0x56];
/// Every frame starts with this many bytes about offloading, which is not used.
const HEADER: usize = 12;

impl Net {
    pub fn new() -> Self {
        Net { line: Transport::new(1, 2, 1 << 5), sent: VecDeque::new(), arrived: VecDeque::new() }
    }

    pub fn load(&self, at: u64, size: usize) -> u64 {
        config_bytes(&MAC, at, size).unwrap_or_else(|| self.line.load(at) as u64)
    }

    pub fn service(&mut self, ram: &mut [u8], cpu: &mut Cpu) {
        if core::mem::take(&mut self.line.notified) {
            while let Some((head, segments)) = self.line.next(ram, 1) {
                let mut frame = gather(ram, &segments);
                if frame.len() > HEADER {
                    frame.drain(..HEADER);
                    self.sent.push_back(frame);
                }
                self.line.finish(ram, cpu, 1, head, 0);
            }
        }
        while let Some(frame) = self.arrived.front() {
            let Some((head, segments)) = self.line.next(ram, 0) else { break };
            let mut data = vec![0; HEADER];
            data[10] = 1;
            data.extend(frame);
            self.arrived.pop_front();
            let written = fill(ram, cpu, &segments, &data);
            self.line.finish(ram, cpu, 0, head, written);
        }
    }

    /// Connections do not survive a snapshot, so frames need not either.
    pub fn state(&mut self, s: &mut State) {
        self.line.state(s);
    }
}

/// A console that carries messages to and from the page, not text.
/// `guest/image/files/bridge.c` describes them.
pub struct Bridge {
    pub line: Transport,
    pub input: VecDeque<u8>,
    output: Vec<u8>,
}

impl Bridge {
    pub fn new() -> Self {
        Bridge { line: Transport::new(3, 2, 0), input: VecDeque::new(), output: Vec::new() }
    }

    pub fn load(&self, at: u64, size: usize) -> u64 {
        config_bytes(&[80, 0, 24, 0], at, size).unwrap_or_else(|| self.line.load(at) as u64)
    }

    /// Takes one whole message from the guest: its type, then its contents.
    pub fn message(&mut self) -> Option<Vec<u8>> {
        let head = self.output.get(1..5)?;
        let len = u32::from_le_bytes(head.try_into().unwrap()) as usize;
        if len > 1 << 20 {
            // Not a message, so there is no telling where the next one starts.
            self.output.clear();
            return None;
        }
        if self.output.len() < 5 + len {
            return None;
        }
        let mut message: Vec<u8> = self.output.drain(..5 + len).collect();
        message.drain(1..5);
        Some(message)
    }

    pub fn service(&mut self, ram: &mut [u8], cpu: &mut Cpu) {
        if core::mem::take(&mut self.line.notified) {
            while let Some((head, segments)) = self.line.next(ram, 1) {
                self.output.extend(gather(ram, &segments));
                self.line.finish(ram, cpu, 1, head, 0);
            }
        }
        while !self.input.is_empty() {
            let Some((head, segments)) = self.line.next(ram, 0) else { break };
            let room: usize = segments.iter().filter(|s| s.writable).map(|s| s.len).sum();
            let data: Vec<u8> = self.input.drain(..room.min(self.input.len())).collect();
            let written = fill(ram, cpu, &segments, &data);
            self.line.finish(ram, cpu, 0, head, written);
        }
    }

    pub fn state(&mut self, s: &mut State) {
        self.line.state(s);
        s.byte_queue(&mut self.input);
        s.bytes(&mut self.output);
    }
}

/// A sound card with one stereo output.
pub struct Sound {
    pub line: Transport,
    playing: bool,
    pub rate: u32,
    channels: u32,
    /// Buffers waiting their turn, and the time the first one ends if it has
    /// already been handed to the host.
    waiting: VecDeque<(u16, Vec<Segment>)>,
    ends: Option<u64>,
    /// 16-bit stereo samples for the host.
    pub output: Vec<u8>,
}

const RATES: [u32; 8] = [5512, 8000, 11025, 16000, 22050, 32000, 44100, 48000];
const S16: u8 = 5;
const OK: u32 = 0x8000;
const BAD: u32 = 0x8001;
const UNSUPPORTED: u32 = 0x8002;
const TICKS: u64 = 10_000_000;

impl Sound {
    pub fn new() -> Self {
        Sound {
            line: Transport::new(25, 4, 0),
            playing: false,
            rate: 44100,
            channels: 2,
            waiting: VecDeque::new(),
            ends: None,
            output: Vec::new(),
        }
    }

    pub fn load(&self, at: u64, size: usize) -> u64 {
        // No jacks, one stream and no channel maps.
        config_bytes(&[0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0], at, size)
            .unwrap_or_else(|| self.line.load(at) as u64)
    }

    /// When the buffer being played ends.
    pub fn due(&self) -> Option<u64> {
        self.ends
    }

    fn control(&mut self, request: &[u8]) -> Vec<u8> {
        let word = |i: usize| {
            request.get(i * 4..i * 4 + 4).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()))
        };
        let mut reply = Vec::new();
        let code = match word(0) {
            0x100 if word(1) == 0 && word(2) == 1 => {
                reply.extend([0; 8]);
                reply.extend((1u64 << S16).to_le_bytes());
                reply.extend(0xfcu64.to_le_bytes());
                reply.extend([0, 1, 2, 0, 0, 0, 0, 0]);
                OK
            }
            0x101 => {
                let (channels, format, rate) = match request.get(20..23) {
                    Some(v) => (v[0], v[1], v[2]),
                    None => (0, 0, 0),
                };
                if format != S16 || !(1..=2).contains(&channels) || !(2..=7).contains(&rate) {
                    UNSUPPORTED
                } else {
                    self.channels = channels as u32;
                    self.rate = RATES[rate as usize];
                    OK
                }
            }
            0x102 => OK,
            0x103 | 0x105 => {
                self.playing = false;
                OK
            }
            0x104 => {
                self.playing = true;
                OK
            }
            0x100 => BAD,
            _ => UNSUPPORTED,
        };
        let mut out = code.to_le_bytes().to_vec();
        out.extend(reply);
        out
    }

    fn finish(&mut self, ram: &mut [u8], cpu: &mut Cpu, head: u16, segments: &[Segment]) {
        let mut status = OK.to_le_bytes().to_vec();
        status.extend([0; 4]);
        let written = fill(ram, cpu, segments, &status);
        self.line.finish(ram, cpu, 2, head, written);
    }

    pub fn service(&mut self, ram: &mut [u8], cpu: &mut Cpu) {
        if core::mem::take(&mut self.line.notified) {
            while let Some((head, segments)) = self.line.next(ram, 0) {
                let request = gather(ram, &segments);
                let reply = self.control(&request);
                // The driver takes back its buffers when it releases the stream.
                if request.first() == Some(&3) && request.get(1) == Some(&1) {
                    self.ends = None;
                    while let Some((head, segments)) = self.waiting.pop_front() {
                        self.finish(ram, cpu, head, &segments);
                    }
                }
                let written = fill(ram, cpu, &segments, &reply);
                self.line.finish(ram, cpu, 0, head, written);
            }
            while let Some(request) = self.line.next(ram, 2) {
                self.waiting.push_back(request);
            }
        }
        // Buffers are used up at the speed they would be heard.
        while self.playing {
            let mut start = cpu.now();
            if let Some(end) = self.ends {
                if start < end {
                    break;
                }
                self.ends = None;
                if let Some((head, segments)) = self.waiting.pop_front() {
                    self.finish(ram, cpu, head, &segments);
                }
                // Follow on exactly, unless the host has fallen far behind.
                if start - end < TICKS / 10 {
                    start = end;
                }
            }
            let Some((_, segments)) = self.waiting.front() else { break };
            let data = gather(ram, segments);
            let samples = data.get(4..).unwrap_or(&[]);
            let frames = samples.len() as u64 / (2 * self.channels as u64);
            // Without a page to listen, nothing collects the output.
            if self.output.len() < 1 << 20 {
                if self.channels == 2 {
                    self.output.extend_from_slice(samples);
                } else {
                    for s in samples.chunks_exact(2) {
                        self.output.extend([s[0], s[1], s[0], s[1]]);
                    }
                }
            }
            self.ends = Some(start + (frames * TICKS / self.rate as u64).max(1));
        }
    }

    pub fn reset(&mut self) {
        self.playing = false;
        self.ends = None;
        self.waiting.clear();
    }

    pub fn state(&mut self, s: &mut State) {
        self.line.state(s);
        s.bool(&mut self.playing);
        s.u32(&mut self.rate);
        s.u32(&mut self.channels);
        s.queue(&mut self.waiting, crate::virtio::request_state);
        let mut ends = self.ends.unwrap_or(0);
        s.u64(&mut ends);
        self.ends = (ends != 0).then_some(ends);
    }
}
