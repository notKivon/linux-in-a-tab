//! The functions that the web worker calls.

use crate::disk::{BLOCK, CHUNK};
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

/// The next chunk of disk to download, or -1.
#[no_mangle]
pub extern "C" fn wanted_chunk() -> i32 {
    web().machine.dev.disk.wanted.pop().map_or(-1, |c| c as i32)
}

#[no_mangle]
pub extern "C" fn chunk_failed(index: usize) {
    web().machine.dev.disk.retry(index);
    web().machine.dev.block.retry = true;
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
