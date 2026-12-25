//! Translates busy pages of RISC-V code into WebAssembly.
//!
//! The interpreter counts how much work it does in each page. Once a page is
//! busy, everything decoded in it so far becomes one WebAssembly module. Its
//! straight runs of code (blocks) are grouped into functions by the jumps that
//! join them, and the first slot of each block is replaced with `Op::Jit`, so
//! the interpreter enters translated code whenever it reaches one.
//!
//! Guest registers live in WebAssembly locals while a function runs. Memory is
//! reached through the same TLB as in the interpreter. Whatever is rare or
//! complicated is left to a helper, or to the interpreter.

use crate::cpu::{Layout, ENTRY, JUMPS, SLOTS};
use crate::decode::{decode, Insn, Op};

/// What a function left in `Cpu::jit_status`.
pub const TRAP: u32 = 1;
pub const STOP: u32 = 2;
/// The interpreter must carry out the instruction at `pc`.
pub const BAIL: u32 = 3;

/// The arguments: block, page address, budget and TLB set.
pub type Entry = extern "C" fn(u32, u64, i32, u32) -> i32;

const PAGE: usize = SLOTS - 1;

const I32: u8 = 0x7f;
const I64: u8 = 0x7e;
const F64: u8 = 0x7c;
const F32: u8 = 0x7d;
const NOTHING: u8 = 0x40;

// Imported functions, in order.
const LOAD: u32 = 0;
const STORE: u32 = 1;
const ATOMIC: u32 = 2;
const FLOAT: u32 = 3;
const MULTIPLY: u32 = 4;
const IMPORTS: u32 = 5;

// Locals. The first four are the arguments.
const BLOCK: u32 = 0;
const BASE: u32 = 1;
const BUDGET: u32 = 2;
const SET: u32 = 3;
const PC: u32 = 4;
const VA: u32 = 5;
const VALUE: u32 = 6;
const WORD: u32 = 7;
const FLOATS_ON: u32 = 8;
const DOUBLE: u32 = 9;
const SINGLE: u32 = 10;
/// Set when the interpreter has to take over.
const LEAVING: u32 = 11;
const FIRST_REGISTER: u32 = 12;

struct Block {
    start: usize,
    /// The slot after the last instruction.
    end: usize,
    function: usize,
}

#[derive(Default)]
struct Wasm {
    out: Vec<u8>,
}

impl Wasm {
    fn op(&mut self, byte: u8) {
        self.out.push(byte);
    }
    fn unsigned(&mut self, mut v: u32) {
        while v >= 128 {
            self.out.push(v as u8 | 128);
            v >>= 7;
        }
        self.out.push(v as u8);
    }
    fn signed(&mut self, mut v: i64) {
        loop {
            let byte = v as u8 & 127;
            v >>= 7;
            if (v == 0 && byte & 64 == 0) || (v == -1 && byte & 64 != 0) {
                self.out.push(byte);
                return;
            }
            self.out.push(byte | 128);
        }
    }
    fn i32(&mut self, v: i32) {
        self.op(0x41);
        self.signed(v as i64);
    }
    fn i64(&mut self, v: i64) {
        self.op(0x42);
        self.signed(v);
    }
    fn get(&mut self, local: u32) {
        self.op(0x20);
        self.unsigned(local);
    }
    fn set(&mut self, local: u32) {
        self.op(0x21);
        self.unsigned(local);
    }
    fn tee(&mut self, local: u32) {
        self.op(0x22);
        self.unsigned(local);
    }
    fn call(&mut self, function: u32) {
        self.op(0x10);
        self.unsigned(function);
    }
    /// A load or store at a fixed address plus what is on the stack.
    fn memory(&mut self, op: u8, offset: u32) {
        self.op(op);
        self.unsigned(0);
        self.unsigned(offset);
    }
    fn section(&mut self, id: u8, body: Wasm) {
        self.op(id);
        self.unsigned(body.out.len() as u32);
        self.out.extend(body.out);
    }
    fn name(&mut self, text: &str) {
        self.unsigned(text.len() as u32);
        self.out.extend(text.as_bytes());
    }
}

const I32_LOAD: u8 = 0x28;
const I64_LOAD: u8 = 0x29;
const F32_LOAD: u8 = 0x2a;
const F64_LOAD: u8 = 0x2b;
const I32_STORE: u8 = 0x36;
const I64_STORE: u8 = 0x37;
const ADD: u8 = 0x7c;
const AND: u8 = 0x83;
const OR: u8 = 0x84;
const XOR: u8 = 0x85;
const SHL: u8 = 0x86;
const SHR: u8 = 0x88;
const EQ: u8 = 0x51;
const NE: u8 = 0x52;
const EQZ: u8 = 0x50;
const I32_EQZ: u8 = 0x45;
const I32_EQ: u8 = 0x46;
const I32_AND: u8 = 0x71;
const I32_ADD: u8 = 0x6a;
const I32_SUB: u8 = 0x6b;
const WRAP: u8 = 0xa7;
const EXTEND_S: u8 = 0xac;
const EXTEND_U: u8 = 0xad;
const EXTEND32: u8 = 0xc4;
const IF: u8 = 0x04;
const ELSE: u8 = 0x05;
const END: u8 = 0x0b;
const BR: u8 = 0x0c;
const BR_IF: u8 = 0x0d;

/// Writes one function.
struct Writer<'a> {
    w: Wasm,
    at: &'a Layout,
    blocks: &'a [Block],
    /// For each block of the page, its number in this function.
    number: &'a [u32],
    /// The block that starts at each slot, plus one.
    block_at: &'a [u16],
    function: usize,
    count: u32,
    current: u32,
    /// How many `if`s and `block`s surround the code being written.
    depth: u32,
    local_of: [u32; 33],
}

impl Writer<'_> {
    fn x(&mut self, r: u8) {
        match r & 63 {
            0 => self.w.i64(0),
            r => self.w.get(self.local_of[r as usize]),
        }
    }
    fn set_x(&mut self, r: u8) {
        match r & 63 {
            32 => self.w.op(0x1a),
            r => self.w.set(self.local_of[r as usize]),
        }
    }
    fn begin(&mut self, op: u8, kind: u8) {
        self.w.op(op);
        self.w.op(kind);
        self.depth += 1;
    }
    fn end(&mut self) {
        self.w.op(END);
        self.depth -= 1;
    }
    fn branch(&mut self, op: u8, label: u32) {
        self.w.op(op);
        self.w.unsigned(label);
    }
    fn exit_label(&self) -> u32 {
        self.depth + self.count - self.current
    }
    fn set_pc(&mut self, slot: i64) {
        self.w.get(BASE);
        self.w.i64(slot * 2);
        self.w.op(ADD);
        self.w.set(PC);
    }
    fn exit(&mut self, slot: i64) {
        self.set_pc(slot);
        let label = self.exit_label();
        self.branch(BR, label);
    }
    /// Exits with something for the interpreter to deal with.
    fn leave(&mut self, slot: usize) {
        self.w.i32(1);
        self.w.set(LEAVING);
        self.exit(slot as i64);
    }
    fn bail(&mut self, slot: usize) {
        self.w.i32(0);
        self.w.i32(BAIL as i32);
        self.w.memory(I32_STORE, self.at.status);
        self.leave(slot);
    }

    /// The block at a slot, if it belongs to this function.
    fn block_here(&self, slot: i64) -> Option<u32> {
        if !(0..PAGE as i64).contains(&slot) {
            return None;
        }
        let block = (self.block_at[slot as usize] as usize).checked_sub(1)?;
        (self.blocks[block].function == self.function).then(|| self.number[block])
    }

    /// Goes to a slot. With `op` BR_IF, only if the value on the stack is set.
    fn jump(&mut self, op: u8, slot: i64) {
        let target = self.block_here(slot);
        if let Some(n) = target.filter(|&n| n > self.current) {
            let label = self.depth + n - self.current - 1;
            return self.branch(op, label);
        }
        if op == BR_IF {
            self.begin(IF, NOTHING);
        }
        if let Some(n) = target {
            // Every loop passes through here, so check the budget.
            self.w.i32(n as i32);
            self.w.set(BLOCK);
            self.w.get(BUDGET);
            self.w.i32(0);
            self.w.op(0x4a);
            let label = self.depth + self.count - 1 - self.current;
            self.branch(BR_IF, label);
        }
        self.exit(slot);
        if op == BR_IF {
            self.end();
        }
    }

    /// Leaves the address in VA and, if the TLB has its page, true on the stack.
    fn look_up(&mut self, d: &Insn, tlb: u32, size: u32) {
        self.x(d.rs1);
        if d.imm != 0 {
            self.w.i64(d.imm as i64);
            self.w.op(ADD);
        }
        self.w.tee(VA);
        self.w.i64(8);
        self.w.op(SHR);
        self.w.op(WRAP);
        self.w.i32(0xff0);
        self.w.op(I32_AND);
        self.w.get(SET);
        self.w.op(I32_ADD);
        self.w.tee(WORD);
        self.w.memory(I64_LOAD, tlb);
        self.w.get(VA);
        self.w.i64(!0xfff | (size as i64 - 1));
        self.w.op(AND);
        self.w.op(EQ);
    }
    fn ram_address(&mut self, tlb: u32) {
        self.w.get(VA);
        self.w.op(WRAP);
        self.w.get(WORD);
        self.w.memory(I32_LOAD, tlb + 8);
        self.w.op(I32_ADD);
    }

    /// Leaves a value on the stack, extended as `op` says.
    fn load(&mut self, d: &Insn, slot: usize, size: u32, op: u8, extend: &[u8]) {
        let tlb = self.at.read_tlb;
        self.look_up(d, tlb, size);
        self.begin(IF, I64);
        self.ram_address(tlb);
        let ram = self.at.ram;
        self.w.memory(op, ram);
        self.w.op(ELSE);
        self.w.get(VA);
        self.w.i32(size as i32);
        self.w.call(LOAD);
        self.w.out.extend(extend);
        self.w.i32(0);
        self.w.memory(I32_LOAD, self.at.status);
        self.begin(IF, NOTHING);
        self.leave(slot);
        self.end();
        self.end();
    }

    /// Stores the value in VALUE.
    fn store(&mut self, d: &Insn, slot: usize, next: usize, size: u32, op: u8) {
        let tlb = self.at.write_tlb;
        self.look_up(d, tlb, size);
        self.begin(IF, NOTHING);
        self.ram_address(tlb);
        self.w.get(VALUE);
        let ram = self.at.ram;
        self.w.memory(op, ram);
        self.w.op(ELSE);
        self.w.get(VA);
        self.w.i32(size as i32);
        self.w.get(VALUE);
        self.w.call(STORE);
        self.leave_if_told(slot, next);
        self.end();
    }

    /// Acts on the status a helper returned: a trap here, or stop after this.
    fn leave_if_told(&mut self, slot: usize, next: usize) {
        self.w.tee(WORD);
        self.begin(IF, NOTHING);
        self.w.get(WORD);
        self.w.i32(TRAP as i32);
        self.w.op(I32_EQ);
        self.begin(IF, NOTHING);
        self.leave(slot);
        self.end();
        self.leave(next);
        self.end();
    }

    fn spill(&mut self, r: u8) {
        if r & 31 != 0 {
            self.w.i32(0);
            self.x(r & 31);
            self.w.memory(I64_STORE, self.at.x + 8 * (r & 31) as u32);
        }
    }
    fn reload(&mut self, r: u8) {
        if r & 63 != 32 {
            self.w.i32(0);
            self.w.memory(I64_LOAD, self.at.x + 8 * (r & 63) as u32);
            self.set_x(r);
        }
    }

    fn two(&mut self, d: &Insn, op: u8) {
        self.x(d.rs1);
        self.x(d.rs2 & 31);
        self.w.op(op);
        self.set_x(d.rd);
    }
    /// The second operand is a constant.
    fn constant(&mut self, d: &Insn, op: u8) {
        self.x(d.rs1);
        self.w.i64(d.imm as i64);
        self.w.op(op);
        self.set_x(d.rd);
    }
    fn compare(&mut self, d: &Insn, op: u8) {
        self.x(d.rs1);
        self.x(d.rs2 & 31);
        self.w.op(op);
    }
    /// A 32-bit operation, whose result is sign-extended.
    fn word(&mut self, d: &Insn, op: u8, constant: bool) {
        self.x(d.rs1);
        self.w.op(WRAP);
        if constant {
            self.w.i32(d.imm);
        } else {
            self.x(d.rs2 & 31);
            self.w.op(WRAP);
        }
        self.w.op(op);
        self.w.op(EXTEND_S);
        self.set_x(d.rd);
    }

    /// WebAssembly traps where RISC-V gives a result: when dividing by zero,
    /// and when the result does not fit.
    fn divide(&mut self, d: &Insn, op: u8, wide: bool, signed: bool, remainder: bool) {
        let extend = if signed { EXTEND_S } else { EXTEND_U };
        for (r, local) in [(d.rs1, VA), (d.rs2 & 31, VALUE)] {
            self.x(r);
            if !wide {
                self.w.op(WRAP);
                self.w.op(extend);
            }
            self.w.set(local);
        }
        self.w.get(VALUE);
        self.w.op(EQZ);
        self.begin(IF, I64);
        if remainder {
            self.w.get(VA);
        } else {
            self.w.i64(-1);
        }
        self.w.op(ELSE);
        if signed && wide {
            self.w.get(VALUE);
            self.w.i64(-1);
            self.w.op(EQ);
            self.begin(IF, I64);
            self.w.i64(0);
            if !remainder {
                self.w.get(VA);
                self.w.op(0x7d);
            }
            self.w.op(ELSE);
        }
        self.w.get(VA);
        self.w.get(VALUE);
        self.w.op(op);
        if signed && wide {
            self.end();
        }
        self.end();
        if !wide {
            self.w.op(EXTEND32);
        }
        self.set_x(d.rd);
    }

    fn multiply_high(&mut self, d: &Insn, kind: i32) {
        self.w.i32(kind);
        self.x(d.rs1);
        self.x(d.rs2 & 31);
        self.w.call(MULTIPLY);
        self.set_x(d.rd);
    }

    /// Floating-point registers may only be used while the kernel allows it.
    /// The interpreter also has to be the first to mark them as changed.
    fn floats_on(&mut self, slot: usize) {
        self.w.get(FLOATS_ON);
        self.w.op(I32_EQZ);
        self.begin(IF, NOTHING);
        self.bail(slot);
        self.end();
    }
    fn f_address(&self, r: u32) -> u32 {
        self.at.f + 8 * (r & 31)
    }
    fn get_f(&mut self, op: u8, r: u32) {
        self.w.i32(0);
        let at = self.f_address(r);
        self.w.memory(op, at);
    }
    /// Stores the 64 bits in VALUE.
    fn put_f(&mut self, r: u32) {
        self.w.i32(0);
        self.w.get(VALUE);
        let at = self.f_address(r);
        self.w.memory(I64_STORE, at);
    }

    fn float(&mut self, d: &Insn, slot: usize) {
        self.floats_on(slot);
        self.begin(0x02, NOTHING);
        self.begin(0x02, NOTHING);
        if self.quick_float(d) {
            self.branch(BR, 1);
        }
        self.end();
        // The helper covers everything, exactly as the interpreter does.
        let raw = d.imm as u32;
        let kind = raw >> 27;
        let from_x = raw & 0x7f == 0x53 && (kind == 26 || kind == 30);
        let to_x = raw & 0x7f == 0x53 && (kind == 20 || kind == 24 || kind == 28);
        if from_x {
            self.spill(d.rs1);
        }
        self.w.i32(d.imm);
        self.w.call(FLOAT);
        self.w.op(I32_EQZ);
        self.begin(IF, NOTHING);
        self.bail(slot);
        self.end();
        if to_x {
            self.reload(d.rd);
        }
        self.end();
    }
    /// Gives up on the quick way unless the value on the stack is true.
    fn require(&mut self) {
        self.w.op(I32_EQZ);
        self.branch(BR_IF, 0);
    }

    /// Requires that rounding is to nearest and that the inexact flag is up
    /// already, so a finite result has no further side effects.
    fn require_plain(&mut self, rounding: u32) {
        self.w.i32(0);
        self.w.memory(I32_LOAD, self.at.fcsr);
        self.w.i32(if rounding == 7 { 0xe1 } else { 1 });
        self.w.op(I32_AND);
        self.w.i32(1);
        self.w.op(I32_EQ);
        self.require();
    }
    fn require_boxed(&mut self, r: u32) {
        self.w.i32(0);
        let at = self.f_address(r) + 4;
        self.w.memory(I32_LOAD, at);
        self.w.i32(-1);
        self.w.op(I32_EQ);
        self.require();
    }

    /// Writes the common case of an instruction without a call. Returns false
    /// if there is none, having written nothing.
    fn quick_float(&mut self, d: &Insn) -> bool {
        let raw = d.imm as u32;
        if raw & 0x7f != 0x53 {
            return false;
        }
        let (rd, rs1, rs2) = (raw >> 7 & 31, raw >> 15 & 31, raw >> 20 & 31);
        let (f3, kind) = (raw >> 12 & 7, raw >> 27);
        let double = match raw >> 25 & 3 {
            0 => false,
            1 => true,
            _ => return false,
        };
        let nearest = f3 == 0 || f3 == 7;
        let (load, local) = if double { (F64_LOAD, DOUBLE) } else { (F32_LOAD, SINGLE) };
        match kind {
            // Add, subtract, multiply, divide and square root.
            0..=3 | 11 if nearest => {
                self.require_plain(f3);
                if !double {
                    self.require_boxed(rs1);
                    if kind != 11 {
                        self.require_boxed(rs2);
                    }
                }
                self.get_f(load, rs1);
                if kind != 11 {
                    self.get_f(load, rs2);
                }
                let op = match kind {
                    0 => 0xa0,
                    1 => 0xa1,
                    2 => 0xa2,
                    3 => 0xa3,
                    _ => 0x9f,
                };
                self.w.op(if double { op } else { op - 14 });
                self.w.set(local);
                self.finish_float(rd, double);
            }
            // Copy or change the sign.
            4 if f3 < 3 => {
                if !double {
                    self.require_boxed(rs1);
                    self.require_boxed(rs2);
                }
                let sign = if double { i64::MIN } else { 1 << 31 };
                self.get_f(I64_LOAD, rs1);
                if rs1 != rs2 || f3 != 0 {
                    if f3 != 2 {
                        self.w.i64(!sign);
                        self.w.op(AND);
                    }
                    self.get_f(I64_LOAD, rs2);
                    if f3 == 1 {
                        self.w.i64(-1);
                        self.w.op(XOR);
                    }
                    self.w.i64(sign);
                    self.w.op(AND);
                    self.w.op(if f3 == 2 { XOR } else { OR });
                }
                self.w.set(VALUE);
                self.put_f(rd);
            }
            // Compare. Anything unordered goes to the helper for its flags.
            20 if f3 < 3 => {
                if !double {
                    self.require_boxed(rs1);
                    self.require_boxed(rs2);
                }
                let equal = if double { 0x61 } else { 0x5b };
                for r in [rs1, rs2] {
                    self.get_f(load, r);
                    self.w.tee(local);
                    self.w.get(local);
                    self.w.op(equal);
                    self.require();
                }
                self.get_f(load, rs1);
                self.get_f(load, rs2);
                self.w.op(equal + [4, 2, 0][f3 as usize]);
                self.w.op(EXTEND_U);
                self.set_x(d.rd);
            }
            // From an integer.
            26 if rs2 < 4 && nearest => {
                if !(double && rs2 < 2) {
                    self.require_plain(f3);
                }
                self.x(d.rs1);
                if rs2 < 2 {
                    self.w.op(WRAP);
                }
                self.w.op(if double { 0xb7 } else { 0xb2 } + rs2 as u8);
                self.w.set(local);
                self.finish_float(rd, double);
            }
            // To a signed integer, rounding towards zero, as C does.
            24 if (rs2 == 0 || rs2 == 2) && f3 == 1 => {
                self.w.i32(0);
                self.w.memory(I32_LOAD, self.at.fcsr);
                self.w.i32(1);
                self.w.op(I32_AND);
                self.require();
                if !double {
                    self.require_boxed(rs1);
                }
                self.get_f(load, rs1);
                self.w.tee(local);
                self.w.op(if double { 0x99 } else { 0x8b });
                // Below 2^31 or 2^63 in size; false for what is not a number.
                let limit = if rs2 == 0 { 31 } else { 63 };
                if double {
                    self.w.op(0x44);
                    self.w.out.extend(((1u64 << limit) as f64).to_le_bytes());
                    self.w.op(0x63);
                } else {
                    self.w.op(0x43);
                    self.w.out.extend(((1u64 << limit) as f32).to_le_bytes());
                    self.w.op(0x5d);
                }
                self.require();
                self.w.get(local);
                self.w.op(if double { 0xb0 } else { 0xae });
                self.set_x(d.rd);
            }
            // Move the bits to or from an integer register.
            28 if f3 == 0 => {
                self.get_f(I64_LOAD, rs1);
                if !double {
                    self.w.op(EXTEND32);
                }
                self.set_x(d.rd);
            }
            30 if f3 == 0 => {
                self.x(d.rs1);
                if !double {
                    self.w.i64(!0xffff_ffff);
                    self.w.op(OR);
                }
                self.w.set(VALUE);
                self.put_f(rd);
            }
            // Between single and double.
            8 if double && rs2 == 0 => {
                self.require_boxed(rs1);
                self.get_f(F32_LOAD, rs1);
                self.w.op(0xbb);
                self.w.set(DOUBLE);
                self.finish_float(rd, true);
            }
            8 if !double && rs2 == 1 && nearest => {
                self.require_plain(f3);
                self.get_f(F64_LOAD, rs1);
                self.w.op(0xb6);
                self.w.tee(SINGLE);
                // Results too small to be normal need the underflow flag.
                self.w.op(0x8b);
                self.w.op(0x43);
                self.w.out.extend(f32::MIN_POSITIVE.to_le_bytes());
                self.w.op(0x60);
                self.require();
                self.finish_float(rd, false);
            }
            _ => return false,
        }
        true
    }

    /// Stores a result, unless it is infinite or not a number.
    fn finish_float(&mut self, rd: u32, double: bool) {
        if double {
            self.w.get(DOUBLE);
            self.w.op(0xbd);
            self.w.tee(VALUE);
            self.w.i64(0x7ff << 52);
            self.w.op(AND);
            self.w.i64(0x7ff << 52);
        } else {
            self.w.get(SINGLE);
            self.w.op(0xbc);
            self.w.op(EXTEND_U);
            self.w.i64(!0xffff_ffff);
            self.w.op(OR);
            self.w.tee(VALUE);
            self.w.i64(0xff << 23);
            self.w.op(AND);
            self.w.i64(0xff << 23);
        }
        self.w.op(NE);
        self.require();
        self.put_f(rd);
    }

    /// Writes one instruction. Returns true if nothing can follow it.
    fn instruction(&mut self, d: &Insn, slot: usize) -> bool {
        let next = slot + (d.rs2 >> 5) as usize;
        // Results nobody can see need no work, except for loads and jumps.
        let unseen = d.rd & 63 == 32;
        match d.op {
            Op::Undecoded | Op::Jit | Op::PageEnd | Op::Illegal | Op::System => {
                self.bail(slot);
                return true;
            }
            Op::Jal | Op::Jalr => {
                if d.op == Op::Jalr {
                    self.x(d.rs1);
                    if d.imm != 0 {
                        self.w.i64(d.imm as i64);
                        self.w.op(ADD);
                    }
                    self.w.i64(!1);
                    self.w.op(AND);
                    self.w.set(PC);
                }
                if !unseen {
                    self.w.get(BASE);
                    self.w.i64(next as i64 * 2);
                    self.w.op(ADD);
                    self.set_x(d.rd);
                }
                if d.op == Op::Jal {
                    self.jump(BR, slot as i64 + d.imm as i64);
                } else {
                    let label = self.exit_label();
                    self.branch(BR, label);
                }
                return true;
            }
            Op::Beq | Op::Bne | Op::Blt | Op::Bge | Op::Bltu | Op::Bgeu => {
                let op = match d.op {
                    Op::Beq => EQ,
                    Op::Bne => NE,
                    Op::Blt => 0x53,
                    Op::Bge => 0x59,
                    Op::Bltu => 0x54,
                    _ => 0x5a,
                };
                self.compare(d, op);
                self.jump(BR_IF, slot as i64 + d.imm as i64);
            }

            Op::Lb | Op::Lh | Op::Lw | Op::Ld | Op::Lbu | Op::Lhu | Op::Lwu => {
                let (size, op, extend): (u32, u8, &[u8]) = match d.op {
                    Op::Lb => (1, 0x30, &[0xc2]),
                    Op::Lbu => (1, 0x31, &[]),
                    Op::Lh => (2, 0x32, &[0xc3]),
                    Op::Lhu => (2, 0x33, &[]),
                    Op::Lw => (4, 0x34, &[EXTEND32]),
                    Op::Lwu => (4, 0x35, &[]),
                    _ => (8, I64_LOAD, &[]),
                };
                self.load(d, slot, size, op, extend);
                self.set_x(d.rd);
            }
            Op::Sb | Op::Sh | Op::Sw | Op::Sd => {
                let (size, op) = match d.op {
                    Op::Sb => (1, 0x3c),
                    Op::Sh => (2, 0x3d),
                    Op::Sw => (4, 0x3e),
                    _ => (8, I64_STORE),
                };
                self.x(d.rs2 & 31);
                self.w.set(VALUE);
                self.store(d, slot, next, size, op);
            }
            Op::Flw | Op::Fld => {
                self.floats_on(slot);
                if d.op == Op::Fld {
                    self.load(d, slot, 8, I64_LOAD, &[]);
                } else {
                    self.load(d, slot, 4, 0x35, &[]);
                    self.w.i64(!0xffff_ffff);
                    self.w.op(OR);
                }
                self.w.set(VALUE);
                self.put_f(d.rd as u32);
            }
            Op::Fsw | Op::Fsd => {
                self.floats_on(slot);
                self.get_f(I64_LOAD, d.rs2 as u32);
                self.w.set(VALUE);
                let (size, op) = if d.op == Op::Fsd { (8, I64_STORE) } else { (4, 0x3e) };
                self.store(d, slot, next, size, op);
            }
            Op::Fp => self.float(d, slot),
            Op::Amo => {
                self.spill(d.rs1);
                self.spill(d.rs2);
                self.w.i32(d.imm);
                self.w.i32(d.rd as i32 & 63);
                self.w.call(ATOMIC);
                self.w.tee(WORD);
                self.w.i32(TRAP as i32);
                self.w.op(I32_EQ);
                self.begin(IF, NOTHING);
                self.leave(slot);
                self.end();
                self.reload(d.rd);
                self.w.get(WORD);
                self.begin(IF, NOTHING);
                self.leave(next);
                self.end();
            }

            Op::Fence | Op::FenceI => {}
            _ if unseen => {}
            Op::Lui | Op::Li => {
                self.w.i64(d.imm as i64);
                self.set_x(d.rd);
            }
            Op::Auipc => {
                self.w.get(BASE);
                self.w.i64(slot as i64 * 2 + d.imm as i64);
                self.w.op(ADD);
                self.set_x(d.rd);
            }
            Op::Mv => {
                self.x(d.rs1);
                self.set_x(d.rd);
            }
            Op::Addi => self.constant(d, ADD),
            Op::Xori => self.constant(d, XOR),
            Op::Ori => self.constant(d, OR),
            Op::Andi => self.constant(d, AND),
            Op::Slli => self.constant(d, SHL),
            Op::Srli => self.constant(d, SHR),
            Op::Srai => self.constant(d, 0x87),
            Op::Slti | Op::Sltiu => {
                self.x(d.rs1);
                self.w.i64(d.imm as i64);
                self.w.op(if d.op == Op::Slti { 0x53 } else { 0x54 });
                self.w.op(EXTEND_U);
                self.set_x(d.rd);
            }
            Op::Addiw => {
                self.x(d.rs1);
                if d.imm != 0 {
                    self.w.i64(d.imm as i64);
                    self.w.op(ADD);
                }
                self.w.op(EXTEND32);
                self.set_x(d.rd);
            }
            Op::Slliw => self.word(d, 0x74, true),
            Op::Srliw => self.word(d, 0x76, true),
            Op::Sraiw => self.word(d, 0x75, true),

            Op::Add => self.two(d, ADD),
            Op::Sub => self.two(d, 0x7d),
            Op::Sll => self.two(d, SHL),
            Op::Srl => self.two(d, SHR),
            Op::Sra => self.two(d, 0x87),
            Op::Xor => self.two(d, XOR),
            Op::Or => self.two(d, OR),
            Op::And => self.two(d, AND),
            Op::Mul => self.two(d, 0x7e),
            Op::Slt | Op::Sltu => {
                self.compare(d, if d.op == Op::Slt { 0x53 } else { 0x54 });
                self.w.op(EXTEND_U);
                self.set_x(d.rd);
            }
            Op::Addw => self.word(d, I32_ADD, false),
            Op::Subw => self.word(d, I32_SUB, false),
            Op::Mulw => self.word(d, 0x6c, false),
            Op::Sllw => self.word(d, 0x74, false),
            Op::Srlw => self.word(d, 0x76, false),
            Op::Sraw => self.word(d, 0x75, false),

            Op::Mulh => self.multiply_high(d, 0),
            Op::Mulhsu => self.multiply_high(d, 1),
            Op::Mulhu => self.multiply_high(d, 2),
            Op::Div => self.divide(d, 0x7f, true, true, false),
            Op::Divu => self.divide(d, 0x80, true, false, false),
            Op::Rem => self.divide(d, 0x81, true, true, true),
            Op::Remu => self.divide(d, 0x82, true, false, true),
            Op::Divw => self.divide(d, 0x7f, false, true, false),
            Op::Divuw => self.divide(d, 0x80, false, false, false),
            Op::Remw => self.divide(d, 0x81, false, true, true),
            Op::Remuw => self.divide(d, 0x82, false, false, true),
        }
        false
    }
}

/// Which registers an instruction reads or writes, as bits.
fn registers(d: &Insn) -> (u64, u64) {
    let one = |r: u8| 1u64 << (r & 31) & !1;
    let rd = if d.rd & 63 == 32 { 0 } else { one(d.rd) };
    match d.op {
        Op::Undecoded | Op::Jit | Op::PageEnd | Op::Illegal | Op::System => (0, 0),
        Op::Fence | Op::FenceI => (0, 0),
        Op::Flw | Op::Fld | Op::Fsw | Op::Fsd => (one(d.rs1), 0),
        Op::Fp => match d.imm as u32 >> 27 {
            _ if d.imm & 0x7f != 0x53 => (0, 0),
            20 | 24 | 28 => (0, rd),
            26 | 30 => (one(d.rs1), 0),
            _ => (0, 0),
        },
        Op::Beq | Op::Bne | Op::Blt | Op::Bge | Op::Bltu | Op::Bgeu => {
            (one(d.rs1) | one(d.rs2), 0)
        }
        Op::Sb | Op::Sh | Op::Sw | Op::Sd => (one(d.rs1) | one(d.rs2), 0),
        Op::Lui | Op::Auipc | Op::Li | Op::Jal => (0, rd),
        Op::Add | Op::Sub | Op::Sll | Op::Slt | Op::Sltu | Op::Xor | Op::Srl | Op::Sra | Op::Or
        | Op::And | Op::Addw | Op::Subw | Op::Sllw | Op::Srlw | Op::Sraw | Op::Mul | Op::Mulh
        | Op::Mulhsu | Op::Mulhu | Op::Div | Op::Divu | Op::Rem | Op::Remu | Op::Mulw
        | Op::Divw | Op::Divuw | Op::Remw | Op::Remuw | Op::Amo => {
            (one(d.rs1) | one(d.rs2), rd)
        }
        _ => (one(d.rs1), rd),
    }
}

fn is_float(d: &Insn) -> bool {
    matches!(d.op, Op::Fp | Op::Flw | Op::Fld | Op::Fsw | Op::Fsd)
}

fn is_branch(op: Op) -> bool {
    matches!(op, Op::Beq | Op::Bne | Op::Blt | Op::Bge | Op::Bltu | Op::Bgeu)
}

/// Nothing follows these in a straight line.
fn is_last(op: Op) -> bool {
    matches!(op, Op::Jal | Op::Jalr | Op::System | Op::Illegal)
}

fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

pub struct Translation {
    pub module: Vec<u8>,
    /// The slot, function and block number of each way in.
    pub entries: Vec<(usize, u32, u32)>,
    pub functions: u32,
}

/// Translates what has been decoded of a page. `table_slots(n)` gives the place
/// in the function table for each of `n` functions.
pub fn translate(
    slots: &[Insn], code: &[u8], at: &Layout, table_slots: impl FnOnce(u32) -> Vec<u32>,
) -> Option<Translation> {
    // Slots that begin translated code no longer hold their instruction.
    let mut insns = vec![None; PAGE];
    let mut starts = vec![false; PAGE + 2];
    for i in 0..PAGE {
        insns[i] = match slots[i].op {
            Op::Undecoded => None,
            Op::Jit => {
                starts[i] = true;
                let byte = |n: usize| *code.get(i * 2 + n).unwrap_or(&0) as u32;
                Some(decode(byte(0) | byte(1) << 8 | byte(2) << 16 | byte(3) << 24))
            }
            _ => {
                starts[i] = slots[i].rd & ENTRY != 0;
                Some(slots[i])
            }
        };
    }
    let mut follows = vec![false; PAGE + 2];
    for i in 0..PAGE {
        let Some(d) = insns[i] else { continue };
        let next = i + (d.rs2 >> 5) as usize;
        if d.op == Op::Jal || is_branch(d.op) {
            let target = i as i64 + d.imm as i64;
            if (0..PAGE as i64).contains(&target) {
                starts[target as usize] = true;
            }
        }
        if is_last(d.op) || is_branch(d.op) {
            starts[next] = true;
        } else {
            follows[next] = true;
        }
    }
    let mut blocks = Vec::new();
    let mut block_at = vec![0u16; PAGE];
    for start in 0..PAGE {
        let Some(first) = insns[start] else { continue };
        if (!starts[start] && follows[start]) || matches!(first.op, Op::System | Op::Illegal) {
            continue;
        }
        let mut end = start;
        while let Some(d) = insns.get(end).copied().flatten() {
            end += (d.rs2 >> 5) as usize;
            if is_last(d.op) || is_branch(d.op) || (end < PAGE && starts[end]) {
                break;
            }
        }
        blocks.push(Block { start, end, function: 0 });
        block_at[start] = blocks.len() as u16;
    }
    if blocks.is_empty() {
        return None;
    }

    // Join blocks into functions.
    let mut parent: Vec<usize> = (0..blocks.len()).collect();
    for (i, b) in blocks.iter().enumerate() {
        let mut at = b.start;
        let mut last = (0, insns[b.start].unwrap());
        while at < b.end {
            let Some(d) = insns[at] else { break };
            last = (at, d);
            at += (d.rs2 >> 5) as usize;
        }
        let (slot, d) = last;
        let calls = d.rd & 63 != 32;
        let jumps = is_branch(d.op) || (d.op == Op::Jal && !calls);
        let target = jumps.then_some(slot as i64 + d.imm as i64);
        // A call normally returns, so what follows it is part of the function.
        let goes_on = !is_last(d.op) || (matches!(d.op, Op::Jal | Op::Jalr) && calls)
            || d.op == Op::System;
        for to in [target, goes_on.then_some(b.end as i64)].into_iter().flatten() {
            if (0..PAGE as i64).contains(&to) && block_at[to as usize] != 0 {
                let (a, b) = (root(&mut parent, i), root(&mut parent, block_at[to as usize] as usize - 1));
                parent[a.max(b)] = a.min(b);
            }
        }
    }
    let mut functions: Vec<usize> = Vec::new();
    let mut number = vec![0; blocks.len()];
    let mut counts: Vec<u32> = Vec::new();
    for i in 0..blocks.len() {
        let r = root(&mut parent, i);
        if r == i {
            functions.push(i);
            counts.push(0);
        }
        let f = functions.iter().position(|&f| f == r).unwrap();
        blocks[i].function = f;
        number[i] = counts[f];
        counts[f] += 1;
    }

    let mut bodies = Vec::new();
    for f in 0..functions.len() {
        bodies.push(function(f, counts[f], &blocks, &number, &block_at, &insns, at));
    }
    let count = functions.len() as u32;
    let places = table_slots(count);
    let entries = blocks
        .iter()
        .zip(&number)
        .map(|(b, &n)| (b.start, places[b.function], n))
        .collect();
    Some(Translation { module: module(bodies, &places), entries, functions: count })
}

fn function(
    f: usize, count: u32, blocks: &[Block], number: &[u32], block_at: &[u16],
    insns: &[Option<Insn>], at: &Layout,
) -> Wasm {
    let (mut used, mut written, mut floats) = (0, 0, false);
    let mine = || blocks.iter().filter(|b| b.function == f);
    for b in mine() {
        let mut slot = b.start;
        while slot < b.end {
            let d = insns[slot].unwrap();
            let (r, w) = registers(&d);
            used |= r | w;
            written |= w;
            floats |= is_float(&d);
            slot += (d.rs2 >> 5) as usize;
        }
    }
    let mut local_of = [0; 33];
    let mut locals = 0;
    for r in 1..32 {
        if used >> r & 1 != 0 {
            local_of[r] = FIRST_REGISTER + locals;
            locals += 1;
        }
    }

    let mut w = Wasm::default();
    w.unsigned(6);
    for (n, kind) in [(3, I64), (2, I32), (1, F64), (1, F32), (1, I32), (locals, I64)] {
        w.unsigned(n);
        w.op(kind);
    }
    for r in 1..32 {
        if used >> r & 1 != 0 {
            w.i32(0);
            w.memory(I64_LOAD, at.x + 8 * r);
            w.set(local_of[r as usize]);
        }
    }
    if floats {
        w.i32(0);
        w.memory(I64_LOAD, at.sstatus);
        w.i64(3 << 13);
        w.op(AND);
        w.i64(3 << 13);
        w.op(EQ);
        w.set(FLOATS_ON);
    }
    w.op(0x02);
    w.op(NOTHING);
    w.op(0x03);
    w.op(NOTHING);
    for _ in 0..count {
        w.op(0x02);
        w.op(NOTHING);
    }
    w.get(BLOCK);
    w.op(0x0e);
    w.unsigned(count - 1);
    for n in 0..count {
        w.unsigned(n);
    }

    let mut writer = Writer {
        w, at, blocks, number, block_at, function: f, count, current: 0, depth: 0, local_of,
    };
    for b in mine() {
        writer.w.op(END);
        writer.w.get(BUDGET);
        writer.w.i32((b.end - b.start) as i32);
        writer.w.op(I32_SUB);
        writer.w.set(BUDGET);
        let mut slot = b.start;
        let mut ended = false;
        while slot < b.end {
            let d = insns[slot].unwrap();
            ended = writer.instruction(&d, slot);
            slot += (d.rs2 >> 5) as usize;
        }
        if !ended && writer.block_here(slot as i64) != Some(writer.current + 1) {
            writer.jump(BR, slot as i64);
        }
        writer.current += 1;
    }
    let mut w = writer.w;
    w.op(0x00);
    w.op(END);
    w.op(END);
    w.i32(0);
    w.get(PC);
    w.memory(I64_STORE, at.pc);
    for r in 1..32 {
        if written >> r & 1 != 0 {
            w.i32(0);
            w.get(local_of[r as usize]);
            w.memory(I64_STORE, at.x + 8 * r);
        }
    }
    if at.tail_calls {
        chain(&mut w, at);
    }
    w.get(BUDGET);
    w.op(END);
    w
}

/// Goes straight on to the function for PC if `Cpu::jumps` knows it.
fn chain(w: &mut Wasm, at: &Layout) {
    w.op(0x02);
    w.op(NOTHING);
    w.get(LEAVING);
    w.op(BR_IF);
    w.unsigned(0);
    w.get(BUDGET);
    w.i32(0);
    w.op(0x4c);
    w.op(BR_IF);
    w.unsigned(0);
    w.get(PC);
    w.op(WRAP);
    w.i32(3);
    w.op(0x74);
    w.i32((JUMPS as i32 - 1) << 4);
    w.op(I32_AND);
    w.tee(WORD);
    w.memory(I64_LOAD, at.jumps);
    w.get(PC);
    w.get(SET);
    w.op(I32_EQZ);
    w.op(EXTEND_U);
    w.op(OR);
    w.op(NE);
    w.op(BR_IF);
    w.unsigned(0);
    w.get(WORD);
    w.memory(0x2f, at.jumps + 14);
    w.i32(0);
    w.memory(I32_LOAD, at.epoch);
    w.op(0x47);
    w.op(BR_IF);
    w.unsigned(0);
    w.get(WORD);
    w.memory(0x2f, at.jumps + 12);
    w.get(PC);
    w.i64(!0xfff);
    w.op(AND);
    w.get(BUDGET);
    w.get(SET);
    w.get(WORD);
    w.memory(I32_LOAD, at.jumps + 8);
    w.op(0x13);
    w.unsigned(5);
    w.unsigned(0);
    w.op(END);
}

fn module(bodies: Vec<Wasm>, places: &[u32]) -> Vec<u8> {
    let mut m = Wasm { out: b"\0asm\x01\0\0\0".to_vec() };
    let mut types = Wasm::default();
    let signatures: [(&[u8], &[u8]); 6] = [
        (&[I64, I32], &[I64]),
        (&[I64, I32, I64], &[I32]),
        (&[I32, I32], &[I32]),
        (&[I32], &[I32]),
        (&[I32, I64, I64], &[I64]),
        (&[I32, I64, I32, I32], &[I32]),
    ];
    types.unsigned(signatures.len() as u32);
    for (from, to) in signatures {
        types.op(0x60);
        for list in [from, to] {
            types.unsigned(list.len() as u32);
            types.out.extend(list);
        }
    }
    m.section(1, types);

    let mut imports = Wasm::default();
    imports.unsigned(IMPORTS + 2);
    let names = ["jit_load", "jit_store", "jit_atomic", "jit_float", "jit_multiply"];
    for (i, name) in names.into_iter().enumerate() {
        imports.name("e");
        imports.name(name);
        imports.op(0);
        imports.unsigned(i as u32);
    }
    imports.name("e");
    imports.name("memory");
    imports.out.extend([2, 0, 1]);
    imports.name("e");
    imports.name("__indirect_function_table");
    imports.out.extend([1, 0x70, 0, 1]);
    m.section(2, imports);

    let mut functions = Wasm::default();
    functions.unsigned(bodies.len() as u32);
    for _ in &bodies {
        functions.unsigned(5);
    }
    m.section(3, functions);

    // Starting the module puts its functions in the emulator's own table.
    let mut elements = Wasm::default();
    elements.unsigned(places.len() as u32);
    for (i, &place) in places.iter().enumerate() {
        elements.unsigned(0);
        elements.i32(place as i32);
        elements.op(END);
        elements.unsigned(1);
        elements.unsigned(IMPORTS + i as u32);
    }
    m.section(9, elements);

    let mut code = Wasm::default();
    code.unsigned(bodies.len() as u32);
    for body in bodies {
        code.unsigned(body.out.len() as u32);
        code.out.extend(body.out);
    }
    m.section(10, code);
    m.out
}

/// What the helpers work on, set each time translated code is entered.
#[cfg(target_arch = "wasm32")]
pub mod helpers {
    use super::*;
    use crate::cpu::Cpu;
    use crate::devices::Devices;

    pub static mut CPU: *mut Cpu = core::ptr::null_mut();
    pub static mut RAM: (*mut u8, usize) = (core::ptr::null_mut(), 0);
    pub static mut DEVICES: *mut Devices = core::ptr::null_mut();

    /// The interpreter that entered translated code uses none of these until
    /// it returns.
    fn all() -> (&'static mut Cpu, &'static mut [u8], &'static mut Devices) {
        unsafe { (&mut *CPU, core::slice::from_raw_parts_mut(RAM.0, RAM.1), &mut *DEVICES) }
    }

    #[no_mangle]
    pub extern "C" fn jit_load(va: u64, size: u32) -> u64 {
        let (cpu, ram, dev) = all();
        match cpu.load_slow(ram, dev, va, size as usize) {
            Ok(v) => v,
            Err(trap) => {
                cpu.set_jit_trap(trap);
                0
            }
        }
    }

    #[no_mangle]
    pub extern "C" fn jit_store(va: u64, size: u32, value: u64) -> u32 {
        let (cpu, ram, dev) = all();
        let result = cpu.store_slow(ram, dev, va, size as usize, value);
        cpu.jit_result(result)
    }

    #[no_mangle]
    pub extern "C" fn jit_atomic(raw: u32, rd: u32) -> u32 {
        let (cpu, ram, dev) = all();
        let (rs1, rs2) = ((raw >> 15 & 31) as u8, (raw >> 20 & 31) as u8);
        let d = Insn { op: Op::Amo, rd: rd as u8, rs1, rs2, imm: raw as i32 };
        let result = cpu.atomic(ram, dev, d);
        cpu.jit_result(result)
    }

    #[no_mangle]
    pub extern "C" fn jit_float(raw: u32) -> u32 {
        all().0.float(raw) as u32
    }

    /// The high half of a product.
    #[no_mangle]
    pub extern "C" fn jit_multiply(kind: u32, a: u64, b: u64) -> u64 {
        let product = match kind {
            0 => (a as i64 as i128 * b as i64 as i128) as u128,
            1 => (a as i64 as i128 * b as i128) as u128,
            _ => a as u128 * b as u128,
        };
        (product >> 64) as u64
    }
}
