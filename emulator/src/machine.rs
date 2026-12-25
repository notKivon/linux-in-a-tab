//! The whole computer: CPU, memory, devices and screen.

use crate::cpu::{CodeCache, Cpu, RAM_BASE};
use crate::devices::Devices;
use crate::devicetree::{self, Screen};
use crate::disk::Disk;
use crate::state::State;

const KERNEL_AT: usize = 0x20_0000;
const TICKS_PER_MS: f64 = 10_000.0;

pub struct Machine {
    pub cpu: Cpu,
    pub code: CodeCache,
    pub ram: Vec<u8>,
    pub dev: Devices,
    pub screen: Screen,
}

impl Machine {
    pub fn new(ram_size: usize, width: u32, height: u32, disk_size: usize) -> Self {
        let pixels = (width * height * 4) as usize;
        let offset = (ram_size - pixels) & !0x1f_ffff;
        Machine {
            cpu: Cpu::new(ram_size),
            code: CodeCache::new(ram_size),
            ram: vec![0; ram_size],
            dev: Devices::new(Disk::new(disk_size)),
            screen: Screen { width, height, offset },
        }
    }

    pub fn load_kernel(&mut self, kernel: &[u8], command_line: &str, seed: &[u8]) {
        let tree = devicetree::build(self.ram.len(), &self.screen, command_line, seed);
        let tree_at = (self.screen.offset - tree.len()) & !0xffff;
        self.ram[KERNEL_AT..KERNEL_AT + kernel.len()].copy_from_slice(kernel);
        self.ram[tree_at..tree_at + tree.len()].copy_from_slice(&tree);
        self.cpu.ram_written(KERNEL_AT, kernel.len());
        self.cpu.ram_written(tree_at, tree.len());
        self.cpu.pc = RAM_BASE + KERNEL_AT as u64;
        self.cpu.x[10] = 0;
        self.cpu.x[11] = RAM_BASE + tree_at as u64;
    }

    /// `uptime` is in milliseconds, `wall_clock` in milliseconds since 1970.
    pub fn run(&mut self, uptime: f64, wall_clock: f64, budget: i64) {
        self.cpu.set_time((uptime * TICKS_PER_MS) as u64);
        self.dev.wall_clock = (wall_clock * 1e6) as u64;
        self.cpu.run(&mut self.code, &mut self.ram, &mut self.dev, budget);
    }

    /// When the guest is idle, the uptime at which it next wants to run.
    pub fn idle_until(&self) -> Option<f64> {
        let input = [self.dev.keyboard.due(), self.dev.mouse.due(), self.dev.sound.due()];
        let next = input.into_iter().flatten().fold(self.cpu.next_timer(), u64::min);
        self.cpu.waiting.then(|| next as f64 / TICKS_PER_MS)
    }

    /// Everything but the contents of RAM and the disk.
    pub fn save(&mut self) -> Vec<u8> {
        let mut s = State::save();
        self.cpu.state(&mut s);
        self.dev.state(&mut s);
        s.data
    }

    /// Goes back to a saved state, once RAM is as it was. Returns whether the
    /// state could be read; if not, the machine is of no use.
    pub fn load(&mut self, data: Vec<u8>) -> bool {
        let mut s = State::load(data);
        self.cpu.state(&mut s);
        self.dev.state(&mut s);
        self.code.reset();
        s.finished()
    }

    pub fn pixels(&self) -> &[u8] {
        let len = (self.screen.width * self.screen.height * 4) as usize;
        &self.ram[self.screen.offset..self.screen.offset + len]
    }
}
