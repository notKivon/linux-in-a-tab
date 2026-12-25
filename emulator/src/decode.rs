//! Turns RISC-V machine code into a compact form that is quick to execute.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Op {
    /// Not decoded yet.
    Undecoded,
    /// Translated code starts here. See `jit.rs`.
    Jit,
    /// Sits after the last slot of a page, so running off the end is noticed.
    PageEnd,
    Illegal,
    Lui, Auipc, Jal, Jalr,
    Beq, Bne, Blt, Bge, Bltu, Bgeu,
    Lb, Lh, Lw, Ld, Lbu, Lhu, Lwu,
    Sb, Sh, Sw, Sd,
    Li, Mv, Addi, Slti, Sltiu, Xori, Ori, Andi, Slli, Srli, Srai,
    Addiw, Slliw, Srliw, Sraiw,
    Add, Sub, Sll, Slt, Sltu, Xor, Srl, Sra, Or, And,
    Addw, Subw, Sllw, Srlw, Sraw,
    Mul, Mulh, Mulhsu, Mulhu, Div, Divu, Rem, Remu,
    Mulw, Divw, Divuw, Remw, Remuw,
    Fence, FenceI,
    Flw, Fld, Fsw, Fsd,
    /// These keep the raw instruction in `imm`.
    Amo, System, Fp,
}

/// `rd` is 32 (a register nothing reads) when the instruction targets x0.
/// The top bits of `rs2` hold the instruction length in halfwords.
#[derive(Clone, Copy, Debug)]
pub struct Insn {
    pub op: Op,
    pub rd: u8,
    pub rs1: u8,
    pub rs2: u8,
    pub imm: i32,
}

pub const UNDECODED: Insn = Insn { op: Op::Undecoded, rd: 32, rs1: 0, rs2: 0, imm: 0 };
pub const PAGE_END: Insn = Insn { op: Op::PageEnd, rd: 32, rs1: 0, rs2: 0, imm: 0 };

/// Decodes one instruction. Only the low 16 bits matter if it is compressed.
pub fn decode(raw: u32) -> Insn {
    if raw & 3 == 3 {
        let mut i = decode32(raw);
        i.rs2 |= 2 << 5;
        i
    } else {
        let mut i = match expand(raw & 0xffff) {
            Some(w) => decode32(w),
            None => illegal(raw & 0xffff),
        };
        i.rs2 |= 1 << 5;
        i
    }
}

fn illegal(raw: u32) -> Insn {
    Insn { op: Op::Illegal, rd: 32, rs1: 0, rs2: 0, imm: raw as i32 }
}

fn decode32(w: u32) -> Insn {
    let rd = ((w >> 7) & 31) as u8;
    let rs1 = ((w >> 15) & 31) as u8;
    let rs2 = ((w >> 20) & 31) as u8;
    let f3 = (w >> 12) & 7;
    let f7 = w >> 25;
    let sink = if rd == 0 { 32 } else { rd };
    let i_imm = (w as i32) >> 20;
    let s_imm = ((w as i32) >> 25 << 5) | ((w >> 7) & 31) as i32;
    let make = |op: Op, imm: i32| Insn { op, rd: sink, rs1, rs2, imm };
    let bad = illegal(w);
    match w & 0x7f {
        0x37 => make(Op::Lui, (w & 0xffff_f000) as i32),
        0x17 => make(Op::Auipc, (w & 0xffff_f000) as i32),
        0x6f => {
            let imm = ((w as i32) >> 31 << 20)
                | (w & 0xff000) as i32
                | ((w >> 20) & 1) as i32 * 0x800
                | ((w >> 20) & 0x7fe) as i32;
            make(Op::Jal, imm >> 1)
        }
        0x67 if f3 == 0 => make(Op::Jalr, i_imm),
        0x63 => {
            let imm = ((w as i32) >> 31 << 12)
                | ((w >> 7) & 1) as i32 * 0x800
                | ((w >> 20) & 0x7e0) as i32
                | ((w >> 7) & 0x1e) as i32;
            let op = match f3 {
                0 => Op::Beq,
                1 => Op::Bne,
                4 => Op::Blt,
                5 => Op::Bge,
                6 => Op::Bltu,
                7 => Op::Bgeu,
                _ => return bad,
            };
            make(op, imm >> 1)
        }
        0x03 => {
            let op = match f3 {
                0 => Op::Lb,
                1 => Op::Lh,
                2 => Op::Lw,
                3 => Op::Ld,
                4 => Op::Lbu,
                5 => Op::Lhu,
                6 => Op::Lwu,
                _ => return bad,
            };
            make(op, i_imm)
        }
        0x23 => {
            let op = match f3 {
                0 => Op::Sb,
                1 => Op::Sh,
                2 => Op::Sw,
                3 => Op::Sd,
                _ => return bad,
            };
            make(op, s_imm)
        }
        0x13 => {
            let shift = i_imm & 63;
            match f3 {
                0 if rs1 == 0 => make(Op::Li, i_imm),
                0 if i_imm == 0 => make(Op::Mv, 0),
                0 => make(Op::Addi, i_imm),
                1 if w >> 26 == 0 => make(Op::Slli, shift),
                2 => make(Op::Slti, i_imm),
                3 => make(Op::Sltiu, i_imm),
                4 => make(Op::Xori, i_imm),
                5 if w >> 26 == 0 => make(Op::Srli, shift),
                5 if w >> 26 == 0x10 => make(Op::Srai, shift),
                6 => make(Op::Ori, i_imm),
                7 => make(Op::Andi, i_imm),
                _ => bad,
            }
        }
        0x1b => match (f3, f7) {
            (0, _) => make(Op::Addiw, i_imm),
            (1, 0) => make(Op::Slliw, i_imm & 31),
            (5, 0) => make(Op::Srliw, i_imm & 31),
            (5, 0x20) => make(Op::Sraiw, i_imm & 31),
            _ => bad,
        },
        0x33 => {
            let op = match (f7, f3) {
                (0, 0) => Op::Add,
                (0x20, 0) => Op::Sub,
                (0, 1) => Op::Sll,
                (0, 2) => Op::Slt,
                (0, 3) => Op::Sltu,
                (0, 4) => Op::Xor,
                (0, 5) => Op::Srl,
                (0x20, 5) => Op::Sra,
                (0, 6) => Op::Or,
                (0, 7) => Op::And,
                (1, 0) => Op::Mul,
                (1, 1) => Op::Mulh,
                (1, 2) => Op::Mulhsu,
                (1, 3) => Op::Mulhu,
                (1, 4) => Op::Div,
                (1, 5) => Op::Divu,
                (1, 6) => Op::Rem,
                (1, 7) => Op::Remu,
                _ => return bad,
            };
            make(op, 0)
        }
        0x3b => {
            let op = match (f7, f3) {
                (0, 0) => Op::Addw,
                (0x20, 0) => Op::Subw,
                (0, 1) => Op::Sllw,
                (0, 5) => Op::Srlw,
                (0x20, 5) => Op::Sraw,
                (1, 0) => Op::Mulw,
                (1, 4) => Op::Divw,
                (1, 5) => Op::Divuw,
                (1, 6) => Op::Remw,
                (1, 7) => Op::Remuw,
                _ => return bad,
            };
            make(op, 0)
        }
        0x0f => match f3 {
            0 => make(Op::Fence, 0),
            1 => make(Op::FenceI, 0),
            _ => bad,
        },
        // Floating-point registers have no x0, so these keep `rd` as it is.
        0x07 if f3 == 2 => Insn { op: Op::Flw, rd, rs1, rs2, imm: i_imm },
        0x07 if f3 == 3 => Insn { op: Op::Fld, rd, rs1, rs2, imm: i_imm },
        0x27 if f3 == 2 => make(Op::Fsw, s_imm),
        0x27 if f3 == 3 => make(Op::Fsd, s_imm),
        0x43 | 0x47 | 0x4b | 0x4f | 0x53 => make(Op::Fp, w as i32),
        0x2f if f3 == 2 || f3 == 3 => make(Op::Amo, w as i32),
        0x73 => make(Op::System, w as i32),
        _ => bad,
    }
}

fn r_type(op: u32, f3: u32, f7: u32, rd: u32, rs1: u32, rs2: u32) -> u32 {
    f7 << 25 | rs2 << 20 | rs1 << 15 | f3 << 12 | rd << 7 | op
}
fn i_type(op: u32, f3: u32, rd: u32, rs1: u32, imm: u32) -> u32 {
    (imm & 0xfff) << 20 | rs1 << 15 | f3 << 12 | rd << 7 | op
}
fn s_type(op: u32, f3: u32, rs1: u32, rs2: u32, imm: u32) -> u32 {
    ((imm >> 5) & 0x7f) << 25 | rs2 << 20 | rs1 << 15 | f3 << 12 | (imm & 31) << 7 | op
}
fn b_type(f3: u32, rs1: u32, imm: u32) -> u32 {
    ((imm >> 12) & 1) << 31 | ((imm >> 5) & 0x3f) << 25 | rs1 << 15 | f3 << 12
        | ((imm >> 1) & 15) << 8 | ((imm >> 11) & 1) << 7 | 0x63
}
fn jal(rd: u32, imm: u32) -> u32 {
    ((imm >> 20) & 1) << 31 | ((imm >> 1) & 0x3ff) << 21 | ((imm >> 11) & 1) << 20
        | ((imm >> 12) & 0xff) << 12 | rd << 7 | 0x6f
}

/// Rewrites a 16-bit instruction as its 32-bit equivalent.
fn expand(c: u32) -> Option<u32> {
    let bit = |n: u32| (c >> n) & 1;
    let bits = |hi: u32, lo: u32| (c >> lo) & ((1 << (hi - lo + 1)) - 1);
    let rd = bits(11, 7);
    let rs2 = bits(6, 2);
    let rdp = bits(4, 2) + 8;
    let rs1p = bits(9, 7) + 8;
    let sext = |v: u32, width: u32| (((v << (32 - width)) as i32) >> (32 - width)) as u32;
    let imm6 = sext(bit(12) << 5 | bits(6, 2), 6);
    let shamt = bit(12) << 5 | bits(6, 2);
    let off_d = bits(12, 10) << 3 | bits(6, 5) << 6;
    let off_w = bits(12, 10) << 3 | bit(6) << 2 | bit(5) << 6;
    Some(match (c & 3, c >> 13) {
        (0, 0) => {
            let imm = bits(12, 11) << 4 | bits(10, 7) << 6 | bit(6) << 2 | bit(5) << 3;
            if imm == 0 {
                return None;
            }
            i_type(0x13, 0, rdp, 2, imm)
        }
        (0, 1) => i_type(0x07, 3, rdp, rs1p, off_d),
        (0, 2) => i_type(0x03, 2, rdp, rs1p, off_w),
        (0, 3) => i_type(0x03, 3, rdp, rs1p, off_d),
        (0, 5) => s_type(0x27, 3, rs1p, rdp, off_d),
        (0, 6) => s_type(0x23, 2, rs1p, rdp, off_w),
        (0, 7) => s_type(0x23, 3, rs1p, rdp, off_d),
        (1, 0) => i_type(0x13, 0, rd, rd, imm6),
        (1, 1) if rd != 0 => i_type(0x1b, 0, rd, rd, imm6),
        (1, 2) => i_type(0x13, 0, rd, 0, imm6),
        (1, 3) if rd == 2 => {
            let imm = bit(12) << 9 | bit(6) << 4 | bit(5) << 6 | bits(4, 3) << 7 | bit(2) << 5;
            if imm == 0 {
                return None;
            }
            i_type(0x13, 0, 2, 2, sext(imm, 10))
        }
        (1, 3) if imm6 != 0 => imm6 << 12 | rd << 7 | 0x37,
        (1, 4) => match bits(11, 10) {
            0 => i_type(0x13, 5, rs1p, rs1p, shamt),
            1 => i_type(0x13, 5, rs1p, rs1p, shamt | 0x400),
            2 => i_type(0x13, 7, rs1p, rs1p, imm6),
            _ => match (bit(12), bits(6, 5)) {
                (0, 0) => r_type(0x33, 0, 0x20, rs1p, rs1p, rdp),
                (0, 1) => r_type(0x33, 4, 0, rs1p, rs1p, rdp),
                (0, 2) => r_type(0x33, 6, 0, rs1p, rs1p, rdp),
                (0, 3) => r_type(0x33, 7, 0, rs1p, rs1p, rdp),
                (1, 0) => r_type(0x3b, 0, 0x20, rs1p, rs1p, rdp),
                (1, 1) => r_type(0x3b, 0, 0, rs1p, rs1p, rdp),
                _ => return None,
            },
        },
        (1, 5) => {
            let imm = bit(12) << 11 | bit(11) << 4 | bits(10, 9) << 8 | bit(8) << 10
                | bit(7) << 6 | bit(6) << 7 | bits(5, 3) << 1 | bit(2) << 5;
            jal(0, sext(imm, 12))
        }
        (1, 6) | (1, 7) => {
            let imm = bit(12) << 8 | bits(11, 10) << 3 | bits(6, 5) << 6 | bits(4, 3) << 1
                | bit(2) << 5;
            b_type(bit(13), rs1p, sext(imm, 9))
        }
        (2, 0) => i_type(0x13, 1, rd, rd, shamt),
        (2, 1) => i_type(0x07, 3, rd, 2, bit(12) << 5 | bits(6, 5) << 3 | bits(4, 2) << 6),
        (2, 2) if rd != 0 => {
            i_type(0x03, 2, rd, 2, bit(12) << 5 | bits(6, 4) << 2 | bits(3, 2) << 6)
        }
        (2, 3) if rd != 0 => {
            i_type(0x03, 3, rd, 2, bit(12) << 5 | bits(6, 5) << 3 | bits(4, 2) << 6)
        }
        (2, 4) => match (bit(12), rd, rs2) {
            (0, 0, 0) => return None,
            (0, _, 0) => i_type(0x67, 0, 0, rd, 0),
            (0, _, _) => r_type(0x33, 0, 0, rd, 0, rs2),
            (_, 0, 0) => 0x0010_0073,
            (_, _, 0) => i_type(0x67, 0, 1, rd, 0),
            _ => r_type(0x33, 0, 0, rd, rd, rs2),
        },
        (2, 5) => s_type(0x27, 3, 2, rs2, bits(12, 10) << 3 | bits(9, 7) << 6),
        (2, 6) => s_type(0x23, 2, 2, rs2, bits(12, 9) << 2 | bits(8, 7) << 6),
        (2, 7) => s_type(0x23, 3, 2, rs2, bits(12, 10) << 3 | bits(9, 7) << 6),
        _ => return None,
    })
}
