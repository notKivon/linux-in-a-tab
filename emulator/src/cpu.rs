//! An RV64GC processor with supervisor and user modes and Sv39 paging.
//!
//! There is no machine mode: firmware calls (SBI) are answered by the
//! emulator. Busy code is translated to WebAssembly by `jit.rs`; the
//! interpreter here runs the rest, and everything when built natively.

use crate::decode::{decode, Insn, Op, PAGE_END, UNDECODED};
use crate::devices::Devices;
use crate::fpu;
use crate::jit;
use crate::state::State;

pub const RAM_BASE: u64 = 0x8000_0000;

/// Slots in a decoded page: one per halfword, and one to mark the end.
pub const SLOTS: usize = 2049;
/// Decoded pages kept at once (about 16 KB each).
const POOL_PAGES: usize = 3000;
const TLB_SIZE: usize = 256;
/// Snapshots save RAM in pieces of this many bytes.
pub const PIECE: usize = 16384;

pub struct Trap {
    pub cause: u64,
    pub tval: u64,
}

type Res<T> = Result<T, Trap>;

#[derive(Clone, Copy, PartialEq)]
enum Access {
    Read,
    Write,
    Exec,
}

#[derive(Clone, Copy)]
#[repr(C)]
struct TlbEntry {
    /// Virtual page address, or all ones when empty.
    tag: u64,
    /// Added to a virtual address to give an offset into RAM.
    add: u64,
}

/// Marks, in `Insn::rd`, a slot that is jumped to from elsewhere.
pub const ENTRY: u8 = 128;

const EMPTY: TlbEntry = TlbEntry { tag: !0, add: 0 };

/// Three sets of entries: user mode, supervisor mode, and supervisor mode
/// with access to user memory switched on.
type Tlb = [TlbEntry; TLB_SIZE * 3];

const SIE: u64 = 1 << 1;
const SPIE: u64 = 1 << 5;
const SPP: u64 = 1 << 8;
const FS: u64 = 3 << 13;
const SUM: u64 = 1 << 18;
const MXR: u64 = 1 << 19;
const SSTATUS_MASK: u64 = SIE | SPIE | SPP | FS | SUM | MXR;

const SSIP: u64 = 1 << 1;
const STIP: u64 = 1 << 5;
const SEIP: u64 = 1 << 9;

pub struct Cpu {
    pub x: [u64; 64],
    pub f: [u64; 32],
    pub pc: u64,
    supervisor: bool,
    /// Which TLB set applies: 0, 256 or 512.
    set: usize,
    sstatus: u64,
    sie: u64,
    soft_pending: bool,
    stvec: u64,
    sscratch: u64,
    sepc: u64,
    scause: u64,
    stval: u64,
    satp: u64,
    stimecmp: u64,
    scounteren: u64,
    senvcfg: u64,
    fcsr: u32,
    reservation: u64,
    /// Clock ticks (100 ns), refreshed by the host between runs.
    time: u64,
    /// Halfwords of code executed, which stands in for an instruction count.
    pub executed: u64,
    slice_start: u64,
    pub waiting: bool,
    /// Set when the inner loop must stop to look at interrupts or stale code.
    stop: bool,
    read_tlb: Tlb,
    write_tlb: Tlb,
    exec_tlb: Tlb,
    jumps: Vec<Jump>,
    /// Changes whenever remembered jumps may have become wrong.
    epoch: u32,
    /// For each page of RAM, whether its decoded copy is current.
    has_code: Vec<bool>,
    /// Pages written to since they were decoded.
    stale: Vec<u32>,
    /// Pieces of RAM that may have changed since the last snapshot.
    dirty: Vec<bool>,
    /// How translated code ended, and the trap if it ended with one.
    jit_status: u32,
    jit_trap: Trap,
    /// Halfwords run by translated code in the current chunk.
    translated: i64,
    /// Whether the browser lets functions end by calling another.
    pub tail_calls: bool,
    /// Halfwords run by translated code since the start.
    pub translated_total: u64,
}

/// Remembers which translated function runs the code at an address.
#[derive(Clone, Copy)]
#[repr(C)]
struct Jump {
    /// The address, plus one in user mode.
    tag: u64,
    place: u32,
    /// The block in the low half, and in the high half the `epoch` in which
    /// this was true.
    block: u32,
}

pub const JUMPS: usize = 4096;

/// Where translated code finds things in WebAssembly's memory.
pub struct Layout {
    pub jumps: u32,
    pub epoch: u32,
    pub tail_calls: bool,
    pub x: u32,
    pub f: u32,
    pub pc: u32,
    pub sstatus: u32,
    pub fcsr: u32,
    pub status: u32,
    pub read_tlb: u32,
    pub write_tlb: u32,
    pub ram: u32,
}

/// Decoded instructions, kept apart from `Cpu` so both can be borrowed.
pub struct CodeCache {
    slots: Vec<Insn>,
    /// For each page of RAM, its index in `slots` plus one.
    page_of: Vec<u32>,
    used: usize,
    /// For each decoded page, the work the interpreter has done in it, how much
    /// is worth translating it for, and its functions in the table.
    heat: Vec<(i64, i64, Vec<u32>)>,
    /// Translate a page after this many halfwords. Zero turns it off.
    pub threshold: i64,
    pub table: Table,
}

/// Places in WebAssembly's function table.
#[derive(Default)]
pub struct Table {
    pub next: u32,
    free: Vec<u32>,
    /// Functions no longer used, which the host has yet to let go of.
    dropped: Vec<u32>,
}

impl Table {
    fn take(&mut self) -> u32 {
        self.free.pop().unwrap_or_else(|| {
            self.next += 1;
            self.next - 1
        })
    }

    /// Hands a place over to be emptied, after which it can be used again.
    pub fn release(&mut self) -> Option<u32> {
        let place = self.dropped.pop()?;
        self.free.push(place);
        Some(place)
    }
}

impl CodeCache {
    pub fn new(ram_size: usize) -> Self {
        CodeCache {
            slots: Vec::new(),
            page_of: vec![0; ram_size >> 12],
            used: 0,
            heat: Vec::new(),
            threshold: 0,
            table: Table::default(),
        }
    }

    fn find(&mut self, page: usize) -> (usize, bool) {
        let known = self.page_of[page] as usize;
        if known != 0 {
            return (known - 1, false);
        }
        if self.used == POOL_PAGES {
            self.page_of.fill(0);
            self.used = 0;
        }
        let index = self.used;
        self.used += 1;
        if self.slots.len() < self.used * SLOTS {
            self.slots.resize(self.used * SLOTS, UNDECODED);
            self.heat.resize_with(self.used, Default::default);
        }
        self.clear(index);
        self.page_of[page] = self.used as u32;
        (index, true)
    }

    fn clear(&mut self, index: usize) {
        let start = index * SLOTS;
        self.slots[start..start + SLOTS - 1].fill(UNDECODED);
        self.slots[start + SLOTS - 1] = PAGE_END;
        let functions = core::mem::take(&mut self.heat[index].2);
        self.heat[index].0 = 0;
        self.heat[index].1 = self.threshold;
        self.table.dropped.extend(functions);
    }

    /// Forgets everything, as when RAM is replaced.
    pub fn reset(&mut self) {
        for index in 0..self.used {
            self.clear(index);
        }
        self.page_of.fill(0);
        self.used = 0;
    }

    /// Counts work done by the interpreter, and translates the page if it has
    /// become busy.
    fn warm(&mut self, index: usize, page: usize, work: i64, ram: &[u8], at: impl Fn() -> Layout) -> bool {
        let heat = &mut self.heat[index];
        heat.0 += work;
        if heat.0 < heat.1 || self.threshold == 0 {
            return false;
        }
        // Code found later costs another translation, so ask for more each time.
        heat.0 = 0;
        heat.1 *= 2;
        let start = index * SLOTS;
        let slots = &mut self.slots[start..start + SLOTS];
        let code = &ram[page << 12..(page + 1) << 12];
        let table = &mut self.table;
        let mut places = Vec::new();
        let translation = jit::translate(slots, code, &at(), |n| {
            places = (0..n).map(|_| table.take()).collect();
            places.clone()
        });
        let Some(t) = translation else { return false };
        if !install(&t.module, table.next) {
            self.table.free.extend(places);
            return false;
        }
        for (slot, place, block) in t.entries {
            slots[slot] = Insn {
                op: Op::Jit, rd: block as u8, rs1: (block >> 8) as u8, rs2: 0, imm: place as i32,
            };
        }
        let old = core::mem::replace(&mut self.heat[index].2, places);
        self.table.dropped.extend(old);
        true
    }
}

#[cfg(target_arch = "wasm32")]
fn install(module: &[u8], table_size: u32) -> bool {
    #[link(wasm_import_module = "host")]
    extern "C" {
        /// Compiles a module, having made the table at least `size` long.
        fn install(module: *const u8, len: usize, size: u32) -> u32;
    }
    unsafe { install(module.as_ptr(), module.len(), table_size) != 0 }
}

#[cfg(not(target_arch = "wasm32"))]
fn install(_module: &[u8], _table_size: u32) -> bool {
    false
}

/// Runs translated code, which leaves `cpu.pc` where to go on from. Returns
/// what is left of the budget.
#[cfg(target_arch = "wasm32")]
fn enter(
    cpu: &mut Cpu, ram: &mut [u8], dev: &mut Devices, place: i32, block: u32, base: u64,
    budget: i64,
) -> i64 {
    let set = cpu.set as u32 * 16;
    // Remember the way here, for the next jump from translated code.
    let at = cpu.pc >> 1 & (JUMPS as u64 - 1);
    let user = (cpu.set == 0) as u64;
    cpu.jumps[at as usize] =
        Jump { tag: cpu.pc | user, place: place as u32, block: block | cpu.epoch << 16 };
    unsafe {
        jit::helpers::RAM = (ram.as_mut_ptr(), ram.len());
        jit::helpers::DEVICES = dev;
        jit::helpers::CPU = cpu;
        // In WebAssembly a function pointer is a place in the table.
        let function: jit::Entry = core::mem::transmute(place as usize);
        let mut left = function(block, base, budget as i32, set);
        // Go straight on to the next function for as long as it is known.
        let cpu = &raw mut *cpu;
        while left > 0 && (*cpu).jit_status == 0 && !(*cpu).stop {
            let pc = (*cpu).pc;
            let jump = (&(*cpu).jumps)[pc as usize >> 1 & (JUMPS - 1)];
            if jump.tag != pc | user || jump.block >> 16 != (*cpu).epoch {
                break;
            }
            let function: jit::Entry = core::mem::transmute(jump.place as usize);
            left = function(jump.block & 0xffff, pc & !0xfff, left, set);
        }
        left as i64
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn enter(
    _: &mut Cpu, _: &mut [u8], _: &mut Devices, _: i32, _: u32, _: u64, _: i64,
) -> i64 {
    unreachable!("translated code only exists in WebAssembly")
}

fn read_ram(ram: &[u8], at: usize, size: usize) -> u64 {
    match size {
        1 => ram[at] as u64,
        2 => u16::from_le_bytes(ram[at..at + 2].try_into().unwrap()) as u64,
        4 => u32::from_le_bytes(ram[at..at + 4].try_into().unwrap()) as u64,
        _ => u64::from_le_bytes(ram[at..at + 8].try_into().unwrap()),
    }
}

fn write_ram(ram: &mut [u8], at: usize, size: usize, value: u64) {
    ram[at..at + size].copy_from_slice(&value.to_le_bytes()[..size]);
}

fn boxed(v: u32) -> u64 {
    v as u64 | 0xffff_ffff_0000_0000
}

impl Cpu {
    pub fn new(ram_size: usize) -> Self {
        Cpu {
            x: [0; 64],
            f: [0; 32],
            pc: RAM_BASE,
            supervisor: true,
            set: TLB_SIZE,
            sstatus: 0,
            sie: 0,
            soft_pending: false,
            stvec: 0,
            sscratch: 0,
            sepc: 0,
            scause: 0,
            stval: 0,
            satp: 0,
            stimecmp: !0,
            scounteren: 0,
            senvcfg: 0,
            fcsr: 0,
            reservation: !0,
            time: 0,
            executed: 0,
            slice_start: 0,
            waiting: false,
            stop: false,
            read_tlb: [EMPTY; TLB_SIZE * 3],
            write_tlb: [EMPTY; TLB_SIZE * 3],
            exec_tlb: [EMPTY; TLB_SIZE * 3],
            jumps: vec![Jump { tag: !0, place: 0, block: 0 }; JUMPS],
            epoch: 1,
            has_code: vec![false; ram_size >> 12],
            stale: Vec::new(),
            dirty: vec![false; ram_size.div_ceil(PIECE)],
            jit_status: 0,
            jit_trap: Trap { cause: 0, tval: 0 },
            translated: 0,
            tail_calls: false,
            translated_total: 0,
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn layout(&self, ram: *const u8) -> Layout {
        macro_rules! at {
            ($field:ident) => {
                &raw const self.$field as usize as u32
            };
        }
        Layout {
            jumps: self.jumps.as_ptr() as usize as u32,
            epoch: at!(epoch),
            tail_calls: self.tail_calls,
            x: at!(x),
            f: at!(f),
            pc: at!(pc),
            sstatus: at!(sstatus),
            fcsr: at!(fcsr),
            status: at!(jit_status),
            read_tlb: at!(read_tlb),
            write_tlb: at!(write_tlb),
            ram: ram as usize as u32,
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn layout(&self, _ram: *const u8) -> Layout {
        unreachable!("translated code only exists in WebAssembly")
    }

    pub fn set_jit_trap(&mut self, trap: Trap) {
        self.jit_status = jit::TRAP;
        self.jit_trap = trap;
    }

    /// Tells translated code how to go on after a helper.
    pub fn jit_result(&mut self, result: Res<()>) -> u32 {
        if let Err(trap) = result {
            self.set_jit_trap(trap);
            jit::TRAP
        } else if self.stop {
            jit::STOP
        } else {
            0
        }
    }

    /// Saves or loads everything but the caches.
    pub fn state(&mut self, s: &mut State) {
        for v in self.x.iter_mut().chain(self.f.iter_mut()) {
            s.u64(v);
        }
        for v in [
            &mut self.pc, &mut self.sstatus, &mut self.sie, &mut self.stvec, &mut self.sscratch,
            &mut self.sepc, &mut self.scause, &mut self.stval, &mut self.satp, &mut self.stimecmp,
            &mut self.scounteren, &mut self.senvcfg, &mut self.reservation, &mut self.time,
            &mut self.executed, &mut self.slice_start,
        ] {
            s.u64(v);
        }
        s.u32(&mut self.fcsr);
        s.bool(&mut self.supervisor);
        s.bool(&mut self.soft_pending);
        s.bool(&mut self.waiting);
        if s.loading() {
            self.update_set();
            self.flush_tlb();
            self.has_code.fill(false);
            self.stale.clear();
        }
    }

    /// Takes the list of pieces of RAM that may have changed.
    pub fn take_dirty(&mut self) -> Vec<u32> {
        // A page is only noticed when it enters the write TLB, so empty that.
        self.write_tlb.fill(EMPTY);
        let mut list = Vec::new();
        for (i, dirty) in self.dirty.iter_mut().enumerate() {
            if core::mem::take(dirty) {
                list.push(i as u32);
            }
        }
        list
    }

    pub fn set_time(&mut self, ticks: u64) {
        self.time = self.now().max(ticks);
        self.slice_start = self.executed;
    }

    /// Between host updates, time creeps forward with the code executed. The
    /// rate is deliberately slow so that it never overtakes the real clock.
    pub fn now(&self) -> u64 {
        self.time + ((self.executed - self.slice_start) >> 9)
    }

    pub fn next_timer(&self) -> u64 {
        self.stimecmp
    }

    /// Tells the CPU that a device wrote to RAM.
    pub fn ram_written(&mut self, start: usize, len: usize) {
        if len == 0 {
            return;
        }
        for page in start >> 12..=(start + len - 1) >> 12 {
            self.note_write(page);
        }
    }

    fn note_write(&mut self, page: usize) {
        self.dirty[page / (PIECE >> 12)] = true;
        if self.has_code[page] {
            self.has_code[page] = false;
            self.stale.push(page as u32);
            self.stop = true;
        }
    }

    fn forget_jumps(&mut self) {
        self.epoch += 1;
        if self.epoch == 1 << 16 {
            self.epoch = 1;
            self.jumps.fill(Jump { tag: !0, place: 0, block: 0 });
        }
    }

    fn flush_tlb(&mut self) {
        self.forget_jumps();
        self.read_tlb.fill(EMPTY);
        self.write_tlb.fill(EMPTY);
        self.exec_tlb.fill(EMPTY);
    }

    fn flush_address(&mut self, va: u64) {
        self.forget_jumps();
        let slot = (va >> 12) as usize & (TLB_SIZE - 1);
        for set in 0..3 {
            let at = set * TLB_SIZE + slot;
            self.read_tlb[at] = EMPTY;
            self.write_tlb[at] = EMPTY;
            self.exec_tlb[at] = EMPTY;
        }
    }

    fn update_set(&mut self) {
        self.set = if !self.supervisor {
            0
        } else if self.sstatus & SUM == 0 {
            TLB_SIZE
        } else {
            TLB_SIZE * 2
        };
    }

    fn pending(&self, dev: &Devices) -> u64 {
        let mut p = 0;
        if self.soft_pending {
            p |= SSIP;
        }
        if self.now() >= self.stimecmp {
            p |= STIP;
        }
        if dev.interrupt_pending() {
            p |= SEIP;
        }
        p
    }

    fn take_interrupt(&mut self, dev: &Devices) {
        let ready = self.pending(dev) & self.sie;
        if ready == 0 {
            return;
        }
        self.waiting = false;
        if self.supervisor && self.sstatus & SIE == 0 {
            return;
        }
        let code = if ready & SEIP != 0 {
            9
        } else if ready & SSIP != 0 {
            1
        } else {
            5
        };
        self.enter_trap(1 << 63 | code, 0);
    }

    fn enter_trap(&mut self, cause: u64, tval: u64) {
        self.sepc = self.pc;
        self.scause = cause;
        self.stval = tval;
        let mut s = self.sstatus & !(SPP | SPIE | SIE);
        if self.supervisor {
            s |= SPP;
        }
        if self.sstatus & SIE != 0 {
            s |= SPIE;
        }
        self.sstatus = s;
        self.supervisor = true;
        self.update_set();
        self.pc = self.stvec & !3;
        if cause >> 63 != 0 && self.stvec & 1 != 0 {
            self.pc += 4 * (cause & 0xff);
        }
    }

    fn page_fault(va: u64, access: Access) -> Trap {
        let cause = match access {
            Access::Exec => 12,
            Access::Read => 13,
            Access::Write => 15,
        };
        Trap { cause, tval: va }
    }

    fn access_fault(va: u64, access: Access) -> Trap {
        let cause = match access {
            Access::Exec => 1,
            Access::Read => 5,
            Access::Write => 7,
        };
        Trap { cause, tval: va }
    }

    /// Walks the page tables.
    fn translate(&mut self, ram: &mut [u8], va: u64, access: Access) -> Res<u64> {
        if self.satp >> 60 == 0 {
            return Ok(va);
        }
        if ((va << 25) as i64 >> 25) as u64 != va {
            return Err(Self::page_fault(va, access));
        }
        let mut table = (self.satp & 0xfff_ffff_ffff) << 12;
        let mut level = 3;
        while level > 0 {
            level -= 1;
            let index = (va >> (12 + 9 * level)) & 511;
            let at = (table + index * 8).wrapping_sub(RAM_BASE) as usize;
            if at >= ram.len() {
                return Err(Self::access_fault(va, access));
            }
            let pte = read_ram(ram, at, 8);
            let (r, w, x) = (pte & 2 != 0, pte & 4 != 0, pte & 8 != 0);
            if pte & 1 == 0 || (w && !r) {
                break;
            }
            if !r && !x {
                table = (pte >> 10 & 0xfff_ffff_ffff) << 12;
                continue;
            }
            let user = pte & 16 != 0;
            let mode_ok = if self.supervisor {
                !user || (self.sstatus & SUM != 0 && access != Access::Exec)
            } else {
                user
            };
            let kind_ok = match access {
                Access::Read => r || (x && self.sstatus & MXR != 0),
                Access::Write => w,
                Access::Exec => x,
            };
            let offset_mask = (1u64 << (12 + 9 * level)) - 1;
            let base = (pte >> 10 & 0xfff_ffff_ffff) << 12;
            if !mode_ok || !kind_ok || base & offset_mask != 0 {
                break;
            }
            let used = pte | 0x40 | if access == Access::Write { 0x80 } else { 0 };
            if used != pte {
                write_ram(ram, at, 8, used);
                self.dirty[at / PIECE] = true;
            }
            return Ok(base | (va & offset_mask));
        }
        Err(Self::page_fault(va, access))
    }

    pub fn load_slow(&mut self, ram: &mut [u8], dev: &mut Devices, va: u64, size: usize) -> Res<u64> {
        if (va & 0xfff) as usize + size > 4096 {
            let mut value = 0;
            for i in 0..size {
                value |= self.load_slow(ram, dev, va.wrapping_add(i as u64), 1)? << (8 * i);
            }
            return Ok(value);
        }
        let pa = self.translate(ram, va, Access::Read)?;
        let at = pa.wrapping_sub(RAM_BASE);
        if at < ram.len() as u64 {
            let slot = self.set + ((va >> 12) as usize & (TLB_SIZE - 1));
            self.read_tlb[slot] = TlbEntry { tag: va & !0xfff, add: at.wrapping_sub(va) };
            return Ok(read_ram(ram, at as usize, size));
        }
        self.stop = true;
        dev.load(pa, size).ok_or(Self::access_fault(va, Access::Read))
    }

    pub fn store_slow(
        &mut self, ram: &mut [u8], dev: &mut Devices, va: u64, size: usize, value: u64,
    ) -> Res<()> {
        if (va & 0xfff) as usize + size > 4096 {
            // Check both pages first, so a fault leaves memory untouched.
            self.translate(ram, va, Access::Write)?;
            let next = (va | 0xfff).wrapping_add(1);
            self.translate(ram, next, Access::Write)?;
            for i in 0..size {
                self.store_slow(ram, dev, va.wrapping_add(i as u64), 1, value >> (8 * i))?;
            }
            return Ok(());
        }
        let pa = self.translate(ram, va, Access::Write)?;
        let at = pa.wrapping_sub(RAM_BASE);
        if at < ram.len() as u64 {
            self.note_write(at as usize >> 12);
            let slot = self.set + ((va >> 12) as usize & (TLB_SIZE - 1));
            self.write_tlb[slot] = TlbEntry { tag: va & !0xfff, add: at.wrapping_sub(va) };
            write_ram(ram, at as usize, size, value);
            return Ok(());
        }
        self.stop = true;
        if dev.store(pa, size, value) { Ok(()) } else { Err(Self::access_fault(va, Access::Write)) }
    }

    fn fetch_page(&mut self, ram: &mut [u8], va: u64) -> Res<usize> {
        let slot = self.set + ((va >> 12) as usize & (TLB_SIZE - 1));
        let entry = self.exec_tlb[slot];
        if entry.tag == va & !0xfff {
            return Ok(va.wrapping_add(entry.add) as usize >> 12);
        }
        let at = self.translate(ram, va, Access::Exec)?.wrapping_sub(RAM_BASE);
        if at >= ram.len() as u64 {
            return Err(Self::access_fault(va, Access::Exec));
        }
        self.exec_tlb[slot] = TlbEntry { tag: va & !0xfff, add: at.wrapping_sub(va) };
        Ok(at as usize >> 12)
    }

    /// Runs until about `budget` halfwords of code have executed, or until the
    /// guest waits for an interrupt or makes a firmware call the host handles.
    pub fn run(&mut self, code: &mut CodeCache, ram: &mut [u8], dev: &mut Devices, budget: i64) {
        let mut left = budget;
        while left > 0 {
            dev.service(ram, self);
            self.take_interrupt(dev);
            if self.waiting || dev.power_off || dev.reboot {
                return;
            }
            // Look at the timer regularly, even in a long uninterrupted run.
            let chunk = left.min(16384);
            let used = self.run_chunk(code, ram, dev, chunk);
            left -= used;
        }
    }

    fn run_chunk(
        &mut self, code: &mut CodeCache, ram: &mut [u8], dev: &mut Devices, budget: i64,
    ) -> i64 {
        let mut left = budget;
        self.stop = false;
        while left > 0 && !self.stop {
            while let Some(page) = self.stale.pop() {
                let index = code.page_of[page as usize];
                if index != 0 {
                    self.forget_jumps();
                    code.clear(index as usize - 1);
                }
            }
            let before = left;
            let result = match self.fetch_page(ram, self.pc) {
                Ok(page) => {
                    let (index, new) = code.find(page);
                    if new {
                        self.forget_jumps();
                    }
                    let start = index * SLOTS;
                    let slots: &mut [Insn; SLOTS] =
                        (&mut code.slots[start..start + SLOTS]).try_into().unwrap();
                    self.translated = 0;
                    let result = self.run_page(slots, page, ram, dev, &mut left);
                    let work = before - left - self.translated;
                    self.translated_total += self.translated as u64;
                    if work > 0 {
                        if code.warm(index, page, work, ram, || self.layout(ram.as_ptr())) {
                            self.forget_jumps();
                        }
                    }
                    result
                }
                Err(trap) => Err(trap),
            };
            // Always make progress, so that a loop of traps cannot hang us.
            left -= 1;
            self.executed += (before - left) as u64;
            if let Err(trap) = result {
                self.enter_trap(trap.cause, trap.tval);
            }
        }
        if !self.stale.is_empty() {
            for page in core::mem::take(&mut self.stale) {
                let index = code.page_of[page as usize];
                if index != 0 {
                    self.forget_jumps();
                    code.clear(index as usize - 1);
                }
            }
        }
        budget - left
    }

    /// Fetches and decodes the instruction at `idx`. The flag says whether the
    /// result may be kept: not if it continues on the next page, which can be
    /// remapped on its own.
    fn fetch(&mut self, ram: &mut [u8], page: usize, idx: usize, pc: u64) -> Res<(Insn, bool)> {
        let at = (page << 12) + idx * 2;
        let low = read_ram(ram, at, 2) as u32;
        if low & 3 != 3 {
            return Ok((decode(low), true));
        }
        if idx < 2047 {
            return Ok((decode(low | (read_ram(ram, at + 2, 2) as u32) << 16), true));
        }
        let next = self.fetch_page(ram, pc.wrapping_add(2))?;
        Ok((decode(low | (read_ram(ram, next << 12, 2) as u32) << 16), false))
    }

    /// Runs code until it leaves the page. Updates `self.pc` in every case.
    fn run_page(
        &mut self, slots: &mut [Insn; SLOTS], page: usize, ram: &mut [u8], dev: &mut Devices,
        left: &mut i64,
    ) -> Res<()> {
        let base = self.pc & !0xfff;
        let mut idx = (self.pc & 0xfff) as usize >> 1;
        // Where the current straight run of code began.
        let mut run_start = idx;
        let mut budget = *left;
        // Set when translated code cannot carry out the next instruction.
        let mut single = false;
        if slots[idx].op as u8 > Op::Jit as u8 {
            slots[idx].rd |= ENTRY;
        }

        macro_rules! pc {
            () => {
                base.wrapping_add(idx as u64 * 2)
            };
        }
        macro_rules! leave {
            ($pc:expr, $result:expr) => {{
                self.pc = $pc;
                *left = budget - (idx as i64 - run_start as i64);
                return $result;
            }};
        }
        macro_rules! check {
            ($e:expr) => {
                match $e {
                    Ok(v) => v,
                    Err(trap) => leave!(pc!(), Err(trap)),
                }
            };
        }

        loop {
            // An instruction that straddles the page end can skip past it.
            if idx >= SLOTS {
                leave!(pc!(), Ok(()));
            }
            let mut d = slots[idx];
            if d.op as u8 <= Op::Jit as u8 {
                if d.op == Op::Jit && !single {
                    budget -= idx as i64 - run_start as i64;
                    run_start = idx;
                    if budget <= 0 {
                        leave!(pc!(), Ok(()));
                    }
                    let block = d.rd as u32 | (d.rs1 as u32) << 8;
                    self.pc = pc!();
                    let after = enter(self, ram, dev, d.imm, block, base, budget);
                    self.translated += budget - after;
                    budget = after;
                    let status = core::mem::take(&mut self.jit_status);
                    let target = self.pc;
                    if status == jit::TRAP {
                        let trap = Trap { ..self.jit_trap };
                        leave!(target, Err(trap));
                    }
                    let offset = target.wrapping_sub(base);
                    if self.stop || budget <= 0 || offset >= 4096 {
                        leave!(target, Ok(()));
                    }
                    single = status == jit::BAIL;
                    idx = offset as usize >> 1;
                    run_start = idx;
                    continue;
                }
                single = false;
                let translated = d.op == Op::Jit;
                let (insn, keep) = check!(self.fetch(ram, page, idx, pc!()));
                d = insn;
                if keep && !translated {
                    if !self.has_code[page] {
                        // Make the next write to this page take the slow path.
                        self.has_code[page] = true;
                        self.write_tlb.fill(EMPTY);
                    }
                    slots[idx] = d;
                }
            }
            let next = idx + (d.rs2 >> 5) as usize;

            macro_rules! a {
                () => {
                    self.x[(d.rs1 & 63) as usize]
                };
            }
            macro_rules! b {
                () => {
                    self.x[(d.rs2 & 31) as usize]
                };
            }
            macro_rules! set {
                ($v:expr) => {{
                    let v: u64 = $v;
                    self.x[(d.rd & 63) as usize] = v;
                }};
            }
            macro_rules! set32 {
                ($v:expr) => {{
                    let v: u32 = $v;
                    self.x[(d.rd & 63) as usize] = v as i32 as u64;
                }};
            }
            macro_rules! imm {
                () => {
                    d.imm as u64
                };
            }
            macro_rules! branch {
                ($taken:expr) => {
                    if $taken {
                        budget -= next as i64 - run_start as i64;
                        let target = idx.wrapping_add(d.imm as usize);
                        if target < 2048 && budget > 0 {
                            idx = target;
                            run_start = target;
                            continue;
                        }
                        let target = pc!().wrapping_add((d.imm as i64 * 2) as u64);
                        idx = run_start;
                        leave!(target, Ok(()));
                    }
                };
            }
            macro_rules! load {
                ($t:ty, $size:expr) => {{
                    let va = a!().wrapping_add(imm!());
                    let e = self.read_tlb[(self.set + ((va >> 12) as usize & 255)) % (TLB_SIZE * 3)];
                    if e.tag == va & (!0xfff | ($size - 1)) {
                        let at = va.wrapping_add(e.add) as usize;
                        <$t>::from_le_bytes(ram[at..at + $size].try_into().unwrap())
                    } else {
                        check!(self.load_slow(ram, dev, va, $size)) as $t
                    }
                }};
            }
            macro_rules! store {
                ($t:ty, $size:expr, $v:expr) => {{
                    let va = a!().wrapping_add(imm!());
                    let v = $v as $t;
                    let e = self.write_tlb[(self.set + ((va >> 12) as usize & 255)) % (TLB_SIZE * 3)];
                    if e.tag == va & (!0xfff | ($size - 1)) {
                        let at = va.wrapping_add(e.add) as usize;
                        ram[at..at + $size].copy_from_slice(&v.to_le_bytes());
                    } else {
                        check!(self.store_slow(ram, dev, va, $size, v as u64));
                        if self.stop {
                            idx = next;
                            leave!(pc!(), Ok(()));
                        }
                    }
                }};
            }
            macro_rules! fp_on {
                () => {
                    if self.sstatus & FS == 0 {
                        leave!(pc!(), Err(Trap { cause: 2, tval: 0 }));
                    }
                };
            }

            match d.op {
                Op::Undecoded | Op::Jit => {}
                Op::PageEnd => leave!(pc!(), Ok(())),
                Op::Illegal => leave!(pc!(), Err(Trap { cause: 2, tval: d.imm as u32 as u64 })),

                Op::Lui => set!(imm!()),
                Op::Auipc => set!(pc!().wrapping_add(imm!())),
                Op::Jal => {
                    set!(base.wrapping_add(next as u64 * 2));
                    branch!(true);
                }
                Op::Jalr => {
                    let target = a!().wrapping_add(imm!()) & !1;
                    set!(base.wrapping_add(next as u64 * 2));
                    budget -= next as i64 - run_start as i64;
                    let offset = target.wrapping_sub(base);
                    if offset < 4096 && budget > 0 {
                        idx = offset as usize >> 1;
                        run_start = idx;
                        if slots[idx].op as u8 > Op::Jit as u8 {
                            slots[idx].rd |= ENTRY;
                        }
                        continue;
                    }
                    idx = run_start;
                    leave!(target, Ok(()));
                }
                Op::Beq => branch!(a!() == b!()),
                Op::Bne => branch!(a!() != b!()),
                Op::Blt => branch!((a!() as i64) < b!() as i64),
                Op::Bge => branch!(a!() as i64 >= b!() as i64),
                Op::Bltu => branch!(a!() < b!()),
                Op::Bgeu => branch!(a!() >= b!()),

                Op::Lb => set!(load!(u8, 1) as i8 as u64),
                Op::Lh => set!(load!(u16, 2) as i16 as u64),
                Op::Lw => set!(load!(u32, 4) as i32 as u64),
                Op::Ld => set!(load!(u64, 8)),
                Op::Lbu => set!(load!(u8, 1) as u64),
                Op::Lhu => set!(load!(u16, 2) as u64),
                Op::Lwu => set!(load!(u32, 4) as u64),
                Op::Sb => store!(u8, 1, b!()),
                Op::Sh => store!(u16, 2, b!()),
                Op::Sw => store!(u32, 4, b!()),
                Op::Sd => store!(u64, 8, b!()),

                Op::Li => set!(imm!()),
                Op::Mv => set!(a!()),
                Op::Addi => set!(a!().wrapping_add(imm!())),
                Op::Slti => set!(((a!() as i64) < d.imm as i64) as u64),
                Op::Sltiu => set!((a!() < imm!()) as u64),
                Op::Xori => set!(a!() ^ imm!()),
                Op::Ori => set!(a!() | imm!()),
                Op::Andi => set!(a!() & imm!()),
                Op::Slli => set!(a!() << (d.imm & 63)),
                Op::Srli => set!(a!() >> (d.imm & 63)),
                Op::Srai => set!((a!() as i64 >> (d.imm & 63)) as u64),
                Op::Addiw => set32!((a!() as u32).wrapping_add(d.imm as u32)),
                Op::Slliw => set32!((a!() as u32) << (d.imm & 31)),
                Op::Srliw => set32!(a!() as u32 >> (d.imm & 31)),
                Op::Sraiw => set32!((a!() as i32 >> (d.imm & 31)) as u32),

                Op::Add => set!(a!().wrapping_add(b!())),
                Op::Sub => set!(a!().wrapping_sub(b!())),
                Op::Sll => set!(a!() << (b!() & 63)),
                Op::Slt => set!(((a!() as i64) < b!() as i64) as u64),
                Op::Sltu => set!((a!() < b!()) as u64),
                Op::Xor => set!(a!() ^ b!()),
                Op::Srl => set!(a!() >> (b!() & 63)),
                Op::Sra => set!((a!() as i64 >> (b!() & 63)) as u64),
                Op::Or => set!(a!() | b!()),
                Op::And => set!(a!() & b!()),
                Op::Addw => set32!((a!() as u32).wrapping_add(b!() as u32)),
                Op::Subw => set32!((a!() as u32).wrapping_sub(b!() as u32)),
                Op::Sllw => set32!((a!() as u32) << (b!() & 31)),
                Op::Srlw => set32!(a!() as u32 >> (b!() & 31)),
                Op::Sraw => set32!((a!() as i32 >> (b!() & 31)) as u32),

                Op::Mul => set!(a!().wrapping_mul(b!())),
                Op::Mulh => set!(((a!() as i64 as i128 * b!() as i64 as i128) >> 64) as u64),
                Op::Mulhsu => set!(((a!() as i64 as i128 * b!() as i128) >> 64) as u64),
                Op::Mulhu => set!(((a!() as u128 * b!() as u128) >> 64) as u64),
                Op::Div => {
                    let (n, m) = (a!() as i64, b!() as i64);
                    set!(if m == 0 { !0 } else { n.wrapping_div(m) as u64 })
                }
                Op::Divu => set!(a!().checked_div(b!()).unwrap_or(!0)),
                Op::Rem => {
                    let (n, m) = (a!() as i64, b!() as i64);
                    set!(if m == 0 { n } else { n.wrapping_rem(m) } as u64)
                }
                Op::Remu => {
                    let (n, m) = (a!(), b!());
                    set!(if m == 0 { n } else { n % m })
                }
                Op::Mulw => set32!((a!() as u32).wrapping_mul(b!() as u32)),
                Op::Divw => {
                    let (n, m) = (a!() as i32, b!() as i32);
                    set32!(if m == 0 { !0 } else { n.wrapping_div(m) as u32 })
                }
                Op::Divuw => set32!((a!() as u32).checked_div(b!() as u32).unwrap_or(!0)),
                Op::Remw => {
                    let (n, m) = (a!() as i32, b!() as i32);
                    set32!(if m == 0 { n } else { n.wrapping_rem(m) } as u32)
                }
                Op::Remuw => {
                    let (n, m) = (a!() as u32, b!() as u32);
                    set32!(if m == 0 { n } else { n % m })
                }

                // Memory is always in order here, and writes to code are
                // noticed as they happen, so fences have nothing to do.
                Op::Fence | Op::FenceI => {}

                Op::Flw => {
                    fp_on!();
                    let v = load!(u32, 4);
                    self.f[(d.rd & 31) as usize] = boxed(v);
                    self.sstatus |= FS;
                }
                Op::Fld => {
                    fp_on!();
                    let v = load!(u64, 8);
                    self.f[(d.rd & 31) as usize] = v;
                    self.sstatus |= FS;
                }
                Op::Fsw => {
                    fp_on!();
                    store!(u32, 4, self.f[(d.rs2 & 31) as usize])
                }
                Op::Fsd => {
                    fp_on!();
                    store!(u64, 8, self.f[(d.rs2 & 31) as usize])
                }
                Op::Fp => {
                    fp_on!();
                    if !self.float(d.imm as u32) {
                        leave!(pc!(), Err(Trap { cause: 2, tval: d.imm as u32 as u64 }));
                    }
                    self.sstatus |= FS;
                }
                Op::Amo => {
                    check!(self.atomic(ram, dev, d));
                    if self.stop {
                        idx = next;
                        leave!(pc!(), Ok(()));
                    }
                }
                Op::System => {
                    // The time and return address must be right before this runs.
                    let here = pc!();
                    self.pc = base.wrapping_add(next as u64 * 2);
                    let result = self.system(ram, dev, d.imm as u32, here);
                    let resume = if result.is_err() { here } else { self.pc };
                    idx = next;
                    leave!(resume, result);
                }
            }
            idx = next;
        }
    }

    pub fn atomic(&mut self, ram: &mut [u8], dev: &mut Devices, d: Insn) -> Res<()> {
        let raw = d.imm as u32;
        let size = if raw >> 12 & 1 == 0 { 4 } else { 8 };
        let va = self.x[(d.rs1 & 31) as usize];
        let src = self.x[(d.rs2 & 31) as usize];
        let kind = raw >> 27;
        let rd = (d.rd & 63) as usize;
        let extend = |v: u64| if size == 4 { v as i32 as u64 } else { v };
        if va & (size as u64 - 1) != 0 {
            return Err(Trap { cause: if kind == 2 { 4 } else { 6 }, tval: va });
        }
        match kind {
            2 => {
                self.x[rd] = extend(self.load_slow(ram, dev, va, size)?);
                self.reservation = va;
                return Ok(());
            }
            3 => {
                let held = self.reservation == va;
                self.reservation = !0;
                if held {
                    self.store_slow(ram, dev, va, size, src)?;
                }
                self.x[rd] = !held as u64;
                return Ok(());
            }
            0 | 1 | 4 | 8 | 12 | 16 | 20 | 24 | 28 => {}
            _ => return Err(Trap { cause: 2, tval: raw as u64 }),
        }
        // Check for write access first: a failed atomic is a store fault.
        let slot = self.set + ((va >> 12) as usize & (TLB_SIZE - 1));
        let entry = self.write_tlb[slot];
        let at = if entry.tag == va & !0xfff {
            va.wrapping_add(entry.add)
        } else {
            self.translate(ram, va, Access::Write)?.wrapping_sub(RAM_BASE)
        };
        if at >= ram.len() as u64 {
            return Err(Self::access_fault(va, Access::Write));
        }
        let old = extend(read_ram(ram, at as usize, size));
        let src = extend(src);
        let narrow = |v: u64| if size == 4 { v as u32 as u64 } else { v };
        let new = match kind {
            0 => old.wrapping_add(src),
            1 => src,
            4 => old ^ src,
            8 => old | src,
            12 => old & src,
            16 => (old as i64).min(src as i64) as u64,
            20 => (old as i64).max(src as i64) as u64,
            24 => narrow(old).min(narrow(src)),
            _ => narrow(old).max(narrow(src)),
        };
        if entry.tag == va & !0xfff {
            write_ram(ram, at as usize, size, new);
        } else {
            self.store_slow(ram, dev, va, size, new)?;
        }
        self.x[rd] = old;
        Ok(())
    }

    fn system(&mut self, ram: &mut [u8], dev: &mut Devices, raw: u32, here: u64) -> Res<()> {
        let illegal = Trap { cause: 2, tval: raw as u64 };
        let f3 = raw >> 12 & 7;
        let rs1 = (raw >> 15 & 31) as usize;
        let rd = (raw >> 7 & 31) as usize;
        if f3 == 0 {
            match raw {
                0x0000_0073 => {
                    if !self.supervisor {
                        return Err(Trap { cause: 8, tval: 0 });
                    }
                    self.firmware(ram, dev);
                    return Ok(());
                }
                0x0010_0073 => return Err(Trap { cause: 3, tval: here }),
                _ if !self.supervisor => return Err(illegal),
                0x1020_0073 => {
                    self.pc = self.sepc;
                    self.supervisor = self.sstatus & SPP != 0;
                    let on = if self.sstatus & SPIE != 0 { SIE } else { 0 };
                    self.sstatus = (self.sstatus & !(SIE | SPP)) | SPIE | on;
                    self.update_set();
                    if on != 0 {
                        self.stop |= self.pending(dev) & self.sie != 0;
                    }
                    return Ok(());
                }
                0x1050_0073 => {
                    self.waiting = true;
                    self.stop = true;
                    return Ok(());
                }
                _ if raw >> 25 == 9 => {
                    if rs1 == 0 {
                        self.flush_tlb();
                    } else {
                        self.flush_address(self.x[rs1]);
                    }
                    return Ok(());
                }
                _ => return Err(illegal),
            }
        }
        let csr = raw >> 20;
        let operand = if f3 >= 4 { rs1 as u64 } else { self.x[rs1] };
        let writes = f3 & 3 == 1 || rs1 != 0;
        if (!self.supervisor && csr >> 8 & 3 != 0) || (writes && csr >> 10 == 3) || f3 == 4 {
            return Err(illegal);
        }
        let old = match self.read_csr(csr, dev) {
            Some(v) => v,
            None => return Err(illegal),
        };
        if writes {
            let new = match f3 & 3 {
                1 => operand,
                2 => old | operand,
                _ => old & !operand,
            };
            if !self.write_csr(csr, new, dev) {
                return Err(illegal);
            }
        }
        if rd != 0 {
            self.x[rd] = old;
        }
        Ok(())
    }

    fn read_csr(&self, csr: u32, dev: &Devices) -> Option<u64> {
        let fp = self.sstatus & FS != 0;
        Some(match csr {
            0x001 if fp => self.fcsr as u64 & 31,
            0x002 if fp => self.fcsr as u64 >> 5,
            0x003 if fp => self.fcsr as u64,
            0x100 => {
                let dirty = if self.sstatus & FS == FS { 1 << 63 } else { 0 };
                self.sstatus | dirty | 2 << 32
            }
            0x104 => self.sie,
            0x105 => self.stvec,
            0x106 => self.scounteren,
            0x10a => self.senvcfg,
            0x140 => self.sscratch,
            0x141 => self.sepc,
            0x142 => self.scause,
            0x143 => self.stval,
            0x144 => self.pending(dev),
            0x14d => self.stimecmp,
            0x180 => self.satp,
            0xc00..=0xc02 if !self.supervisor && self.scounteren >> (csr & 31) & 1 == 0 => {
                return None
            }
            0xc00 | 0xc02 => self.executed,
            0xc01 => self.now(),
            _ => return None,
        })
    }

    fn write_csr(&mut self, csr: u32, v: u64, dev: &Devices) -> bool {
        let fp = self.sstatus & FS != 0;
        match csr {
            0x001..=0x003 if fp => {
                self.fcsr = match csr {
                    1 => (self.fcsr & !31) | (v as u32 & 31),
                    2 => (self.fcsr & 31) | (v as u32 & 7) << 5,
                    _ => v as u32 & 0xff,
                };
                self.sstatus |= FS;
            }
            0x100 => {
                if (self.sstatus ^ v) & MXR != 0 {
                    self.flush_tlb();
                }
                self.sstatus = v & SSTATUS_MASK;
                self.update_set();
            }
            0x104 => self.sie = v & (SSIP | STIP | SEIP),
            0x105 => self.stvec = v & !2,
            0x106 => self.scounteren = v & 7,
            0x10a => self.senvcfg = v & 1,
            0x140 => self.sscratch = v,
            0x141 => self.sepc = v & !1,
            0x142 => self.scause = v,
            0x143 => self.stval = v,
            0x144 => self.soft_pending = v & SSIP != 0,
            0x14d => self.stimecmp = v,
            0x180 => {
                if v >> 60 == 0 || v >> 60 == 8 {
                    // Address space IDs are not supported and read as zero.
                    self.satp = v & !(0xffff << 44);
                    self.flush_tlb();
                }
            }
            _ => return false,
        }
        if self.sstatus & SIE != 0 && self.pending(dev) & self.sie != 0 {
            self.stop = true;
        }
        true
    }

    /// The SBI calls that Linux needs.
    fn firmware(&mut self, ram: &mut [u8], dev: &mut Devices) {
        let (a0, a1, a2) = (self.x[10], self.x[11], self.x[12]);
        let (extension, function) = (self.x[17], self.x[16]);
        const TIMER: u64 = 0x5449_4d45;
        const FENCE: u64 = 0x5246_4e43;
        const RESET: u64 = 0x5352_5354;
        const CONSOLE: u64 = 0x4442_434e;
        let result: Result<u64, i64> = match (extension, function) {
            (0x10, 0) => Ok(0x0200_0000),
            (0x10, 3) => {
                Ok([0x10, TIMER, FENCE, RESET, CONSOLE].contains(&a0) as u64)
            }
            (0x10, 1..=6) => Ok(0),
            (TIMER, 0) => {
                self.stimecmp = a0;
                Ok(0)
            }
            (FENCE, 0) => Ok(0),
            (FENCE, _) => {
                self.flush_tlb();
                Ok(0)
            }
            (RESET, 0) => {
                if a0 == 0 {
                    dev.power_off = true;
                } else {
                    dev.reboot = true;
                }
                self.stop = true;
                Ok(0)
            }
            (CONSOLE, 0) => {
                let at = a1.wrapping_sub(RAM_BASE) as usize;
                let _ = a2;
                match at.checked_add(a0 as usize).and_then(|end| ram.get(at..end)) {
                    Some(text) => {
                        dev.uart.output.extend_from_slice(text);
                        Ok(a0)
                    }
                    None => Err(-3),
                }
            }
            (CONSOLE, 2) => {
                dev.uart.output.push(a0 as u8);
                Ok(0)
            }
            // The original console call returns nothing in a1.
            (1, _) => {
                dev.uart.output.push(a0 as u8);
                self.x[10] = 0;
                return;
            }
            _ => Err(-2),
        };
        let (error, value) = match result {
            Ok(v) => (0, v),
            Err(e) => (e as u64, 0),
        };
        self.x[10] = error;
        self.x[11] = value;
    }

    /// Runs a floating-point instruction. Returns false if it is not valid.
    pub fn float(&mut self, w: u32) -> bool {
        let rd = (w >> 7 & 31) as usize;
        let rs1 = (w >> 15 & 31) as usize;
        let rs2 = (w >> 20 & 31) as usize;
        let f3 = w >> 12 & 7;
        let double = match w >> 25 & 3 {
            0 => false,
            1 => true,
            _ => return false,
        };
        let rm = if f3 == 7 { self.fcsr >> 5 & 7 } else { f3 };
        let mut fl = self.fcsr & 31;
        let single = |v: u64| {
            f32::from_bits(if v >> 32 == 0xffff_ffff { v as u32 } else { 0x7fc0_0000 })
        };
        let (av, bv) = (self.f[rs1], self.f[rs2]);
        let xd = if rd == 0 { 32 } else { rd };

        if w & 0x7f != 0x53 {
            if rm > 4 {
                return false;
            }
            let cv = self.f[(w >> 27) as usize];
            // The four forms differ only in the signs of the product and c.
            let (np, nc) = match w & 0x7f {
                0x43 => (false, false),
                0x47 => (false, true),
                0x4b => (true, false),
                _ => (true, true),
            };
            self.f[rd] = if double {
                let (a, b, c) = (f64::from_bits(av), f64::from_bits(bv), f64::from_bits(cv));
                let (a, c) = (if np { -a } else { a }, if nc { -c } else { c });
                fpu::d::madd(a, b, c, rm, &mut fl).to_bits()
            } else {
                let (a, b, c) = (single(av), single(bv), single(cv));
                let (a, c) = (if np { -a } else { a }, if nc { -c } else { c });
                boxed(fpu::s::madd(a, b, c, rm, &mut fl).to_bits())
            };
            self.fcsr = (self.fcsr & !31) | fl;
            return true;
        }

        let kind = w >> 27;
        let rounds = matches!(kind, 0 | 1 | 2 | 3 | 8 | 11 | 24 | 26);
        if rounds && rm > 4 {
            return false;
        }
        macro_rules! both {
            ($m:ident, $a:expr, $b:expr, $pack:expr, $sign:expr, $raw:expr) => {{
                let (a, b) = ($a, $b);
                let out = match kind {
                    0 => fpu::$m::add(a, b, rm, &mut fl),
                    1 => fpu::$m::add(a, if b.is_nan() { b } else { -b }, rm, &mut fl),
                    2 => fpu::$m::mul(a, b, rm, &mut fl),
                    3 => fpu::$m::div(a, b, rm, &mut fl),
                    11 => fpu::$m::sqrt(a, rm, &mut fl),
                    5 if f3 == 0 => fpu::$m::min(a, b, &mut fl),
                    5 if f3 == 1 => fpu::$m::max(a, b, &mut fl),
                    4 if f3 < 3 => {
                        let sign = match f3 {
                            0 => b.to_bits() & $sign,
                            1 => !b.to_bits() & $sign,
                            _ => (a.to_bits() ^ b.to_bits()) & $sign,
                        };
                        self.f[rd] = $pack(a.to_bits() & !$sign | sign);
                        return true;
                    }
                    20 if f3 < 3 => {
                        self.x[xd] = fpu::$m::compare(a, b, f3, &mut fl) as u64;
                        self.fcsr = (self.fcsr & !31) | fl;
                        return true;
                    }
                    24 if rs2 < 4 => {
                        self.x[xd] = fpu::$m::to_int(a, rs2 as u32, rm, &mut fl);
                        self.fcsr = (self.fcsr & !31) | fl;
                        return true;
                    }
                    26 if rs2 < 4 => {
                        let v = self.x[rs1];
                        let v = match rs2 {
                            0 => v as i32 as i128,
                            1 => v as u32 as i128,
                            2 => v as i64 as i128,
                            _ => v as i128,
                        };
                        fpu::$m::from_int(v, rm, &mut fl)
                    }
                    28 if f3 == 1 => {
                        self.x[xd] = fpu::$m::class(a);
                        return true;
                    }
                    28 if f3 == 0 => {
                        self.x[xd] = $raw(av);
                        return true;
                    }
                    30 if f3 == 0 => {
                        self.f[rd] = $pack(self.x[rs1] as _);
                        return true;
                    }
                    _ => return false,
                };
                self.f[rd] = $pack(out.to_bits());
            }};
        }
        if kind == 8 {
            self.f[rd] = match (double, rs2) {
                (false, 1) => {
                    boxed(fpu::narrow(f64::from_bits(av), rm, &mut fl).to_bits())
                }
                (true, 0) => fpu::widen(single(av), &mut fl).to_bits(),
                _ => return false,
            };
        } else if double {
            both!(d, f64::from_bits(av), f64::from_bits(bv), |v: u64| v, 1u64 << 63, |v: u64| v);
        } else {
            both!(s, single(av), single(bv), |v: u32| boxed(v), 1u32 << 31, |v: u64| v as i32
                as u64);
        }
        self.fcsr = (self.fcsr & !31) | fl;
        true
    }
}
