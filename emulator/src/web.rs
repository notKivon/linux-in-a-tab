//! The functions that the web worker calls.

use crate::disk::{BLOCK, CHUNK};
use crate::cpu::PIECE;
use crate::machine::Machine;
use crate::virtio::POINTER_MAX;

struct Web {
    machine: Machine,
    /// The last picture shown, as RGBA.
    picture: Vec<u8>,
    dirty: (u32, u32),
    /// Holds whatever is being passed to or from JavaScript.
    buffer: Vec<u8>,
    blocks: Vec<u32>,
    pieces: Vec<u32>,
}

static mut WEB: Option<Web> = None;

/// The worker has one thread and never calls in while a call is running.
#[allow(static_mut_refs)]
fn web() -> &'static mut Web {
    unsafe { WEB.as_mut().unwrap() }
}

#[no_mangle]
pub extern "C" fn create(ram_mb: usize, width: u32, height: u32, disk_size: usize) {
    let machine = Machine::new(ram_mb << 20, width, height, disk_size);
    let picture = vec![0; (width * height * 4) as usize];
    unsafe {
        WEB = Some(Web {
            machine,
            picture,
            dirty: (0, 0),
            buffer: Vec::new(),
            blocks: Vec::new(),
            pieces: Vec::new(),
        });
    }
}

/// Makes room for `len` bytes and returns where JavaScript should put them.
#[no_mangle]
pub extern "C" fn buffer(len: usize) -> *mut u8 {
    web().buffer.clear();
    web().buffer.resize(len, 0);
    web().buffer.as_mut_ptr()
}

/// The buffer holds the kernel, then its command line, then random bytes.
#[no_mangle]
pub extern "C" fn load_kernel(kernel_len: usize, command_line_len: usize) {
    let w = web();
    let (kernel, rest) = w.buffer.split_at(kernel_len);
    let (line, seed) = rest.split_at(command_line_len);
    w.machine.load_kernel(kernel, core::str::from_utf8(line).unwrap_or(""), seed);
}

/// Turns translation on. Pages are translated once the interpreter has run
/// `threshold` halfwords in them, and functions go in the table from `first`.
#[no_mangle]
pub extern "C" fn set_translation(threshold: u32, first: u32, tail_calls: bool) {
    web().machine.cpu.tail_calls = tail_calls;
    let code = &mut web().machine.code;
    code.threshold = threshold as i64;
    code.table.next = first;
}

/// The next place in the function table that is no longer used, or -1.
#[no_mangle]
pub extern "C" fn dropped_function() -> i32 {
    web().machine.code.table.release().map_or(-1, |f| f as i32)
}

#[no_mangle]
pub extern "C" fn ram() -> *mut u8 {
    web().machine.ram.as_mut_ptr()
}

/// Copies the state of the machine, apart from RAM, to the buffer.
#[no_mangle]
pub extern "C" fn save_state() -> usize {
    let w = web();
    w.buffer = w.machine.save();
    w.buffer.len()
}

/// Takes a state from the buffer. RAM must be filled in first.
#[no_mangle]
pub extern "C" fn load_state() -> bool {
    let w = web();
    let data = core::mem::take(&mut w.buffer);
    w.machine.load(data)
}

/// Returns how many pieces of RAM may have changed since the last call.
#[no_mangle]
pub extern "C" fn take_dirty() -> usize {
    let w = web();
    w.pieces = w.machine.cpu.take_dirty();
    w.pieces.len()
}

/// The number of a changed piece, or -1 - number if it is all zeros.
#[no_mangle]
pub extern "C" fn dirty_piece(i: usize) -> i32 {
    let w = web();
    let index = w.pieces[i] as usize;
    let end = ((index + 1) * PIECE).min(w.machine.ram.len());
    let zero = w.machine.ram[index * PIECE..end].chunks(8).all(|c| c == [0; 8]);
    if zero { -1 - index as i32 } else { index as i32 }
}

/// Returns the uptime to wake at if the guest is idle, 0 if it is busy, -1 if
/// it has shut down, or -2 if it wants to restart.
#[no_mangle]
pub extern "C" fn run(uptime: f64, wall_clock: f64, budget: i32) -> f64 {
    let m = &mut web().machine;
    m.run(uptime, wall_clock, budget as i64);
    if m.dev.power_off {
        -1.0
    } else if m.dev.reboot {
        -2.0
    } else {
        m.idle_until().unwrap_or(0.0)
    }
}

/// How much code has run, in halfwords.
#[no_mangle]
pub extern "C" fn executed() -> f64 {
    web().machine.cpu.executed as f64
}

/// How much of that was translated code.
#[no_mangle]
pub extern "C" fn translated() -> f64 {
    web().machine.cpu.translated_total as f64
}

/// The next chunk of disk to download, or -1.
#[no_mangle]
pub extern "C" fn wanted_chunk() -> i32 {
    web().machine.dev.disk.wanted.pop().map_or(-1, |c| c as i32)
}

/// Takes a chunk of disk from the buffer.
#[no_mangle]
pub extern "C" fn provide_chunk(index: usize) {
    let w = web();
    if w.buffer.len() == CHUNK {
        w.machine.dev.disk.provide(index, w.buffer.as_slice().into());
        w.machine.dev.block.retry = true;
    }
}

/// Starts saving: returns how many blocks have changed since the last call.
#[no_mangle]
pub extern "C" fn take_changed() -> usize {
    let w = web();
    w.blocks = w.machine.dev.disk.take_changed();
    w.blocks.len()
}

#[no_mangle]
pub extern "C" fn changed_block(i: usize) -> u32 {
    web().blocks[i]
}

/// Copies a changed block to the buffer.
#[no_mangle]
pub extern "C" fn read_block(index: usize) -> *const u8 {
    let w = web();
    w.buffer.clear();
    w.buffer.resize(BLOCK, 0);
    w.machine.dev.disk.read(index * BLOCK, &mut w.buffer);
    w.buffer.as_ptr()
}

/// Updates the picture. Returns how many rows changed, from `first_row`.
#[no_mangle]
pub extern "C" fn draw() -> u32 {
    let w = web();
    let stride = w.machine.screen.width as usize * 4;
    let mut first = None;
    let mut last = 0;
    let rows = w.machine.pixels().chunks_exact(stride).zip(w.picture.chunks_exact_mut(stride));
    for (y, (from, to)) in rows.enumerate() {
        let mut difference = 0;
        for (f, t) in from.chunks_exact(4).zip(to.chunks_exact_mut(4)) {
            let p = u32::from_le_bytes([f[0], f[1], f[2], f[3]]);
            let rgba = 0xff00_0000 | (p & 0xff) << 16 | (p & 0xff00) | (p >> 16 & 0xff);
            difference |= rgba ^ u32::from_le_bytes([t[0], t[1], t[2], t[3]]);
            t.copy_from_slice(&rgba.to_le_bytes());
        }
        if difference != 0 {
            first.get_or_insert(y as u32);
            last = y as u32;
        }
    }
    w.dirty = first.map_or((0, 0), |f| (f, last - f + 1));
    w.dirty.1
}

#[no_mangle]
pub extern "C" fn first_row() -> u32 {
    web().dirty.0
}

#[no_mangle]
pub extern "C" fn picture() -> *const u8 {
    web().picture.as_ptr()
}

#[no_mangle]
pub extern "C" fn key(code: u32, down: bool) {
    web().machine.dev.keyboard.key(code as u16, down);
}

/// Takes a position from 0 to 1 across and down the screen.
#[no_mangle]
pub extern "C" fn move_to(x: f64, y: f64) {
    let scale = |v: f64| (v.clamp(0.0, 1.0) * POINTER_MAX as f64) as u32;
    web().machine.dev.mouse.move_to(scale(x), scale(y));
}

#[no_mangle]
pub extern "C" fn button(index: u32, down: bool) {
    web().machine.dev.mouse.button(index as u16, down);
}

#[no_mangle]
pub extern "C" fn wheel(steps: i32) {
    web().machine.dev.mouse.wheel(steps);
}

/// Moves serial output to the buffer and returns its length.
#[no_mangle]
pub extern "C" fn serial_output() -> usize {
    let w = web();
    w.buffer = core::mem::take(&mut w.machine.dev.uart.output);
    w.buffer.len()
}

#[no_mangle]
pub extern "C" fn buffer_at() -> *const u8 {
    web().buffer.as_ptr()
}

/// Sends the buffer to the serial port.
#[no_mangle]
pub extern "C" fn serial_input() {
    let w = web();
    w.machine.dev.uart.input.extend(&w.buffer);
}

/// Moves a network frame from the guest to the buffer. Returns its length, or
/// 0 if there is none.
#[no_mangle]
pub extern "C" fn frame_sent() -> usize {
    let w = web();
    let Some(frame) = w.machine.dev.net.sent.pop_front() else { return 0 };
    w.buffer = frame;
    w.buffer.len()
}

/// Sends the buffer to the guest as a network frame.
#[no_mangle]
pub extern "C" fn frame_arrived() {
    let w = web();
    w.machine.dev.net.arrived.push_back(core::mem::take(&mut w.buffer));
}

/// Moves a message from the guest to the buffer. Returns its length, or 0.
#[no_mangle]
pub extern "C" fn bridge_output() -> usize {
    let w = web();
    let Some(message) = w.machine.dev.bridge.message() else { return 0 };
    w.buffer = message;
    w.buffer.len()
}

/// Sends the buffer to the guest's end of the bridge.
#[no_mangle]
pub extern "C" fn bridge_input() {
    let w = web();
    w.machine.dev.bridge.input.extend(&w.buffer);
}

/// How many bytes the guest has yet to take from the bridge.
#[no_mangle]
pub extern "C" fn bridge_waiting() -> usize {
    web().machine.dev.bridge.input.len()
}

/// Moves sound to the buffer, as 16-bit stereo. Returns its length in bytes.
#[no_mangle]
pub extern "C" fn sound_output() -> usize {
    let w = web();
    if w.machine.dev.sound.output.is_empty() {
        return 0;
    }
    w.buffer = core::mem::take(&mut w.machine.dev.sound.output);
    w.buffer.len()
}

#[no_mangle]
pub extern "C" fn sound_rate() -> u32 {
    web().machine.dev.sound.rate
}

/// Runs an instruction test: loads the buffer at the start of RAM.
#[no_mangle]
pub extern "C" fn load_test() {
    let w = web();
    w.machine.ram[..w.buffer.len()].copy_from_slice(&w.buffer);
    w.machine.cpu.pc = crate::cpu::RAM_BASE;
    w.machine.dev.power_off = false;
}

/// What a test that has ended reported: 0 if it passed.
#[no_mangle]
pub extern "C" fn test_result() -> u32 {
    web().machine.cpu.x[9] as u32
}
