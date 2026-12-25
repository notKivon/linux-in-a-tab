//! Everything the CPU can reach that is not RAM.

use crate::cpu::Cpu;
use crate::disk::Disk;
use crate::media::{Bridge, Net, Sound};
use crate::state::State;
use crate::virtio::{Block, Input};

pub const PLIC: u64 = 0x0c00_0000;
pub const RTC: u64 = 0x0010_1000;
pub const UART: u64 = 0x1000_0000;
pub const VIRTIO: u64 = 0x1000_1000;

pub const UART_IRQ: u32 = 10;
/// The virtio devices use interrupts from this one up, in the order of `load`.
pub const VIRTIO_IRQ: u32 = 1;
pub const VIRTIO_COUNT: u32 = 6;
const VIRTIO_END: u64 = VIRTIO + VIRTIO_COUNT as u64 * 0x1000;

pub struct Devices {
    pub plic: Plic,
    pub uart: Uart,
    pub block: Block,
    pub keyboard: Input,
    pub mouse: Input,
    pub net: Net,
    pub bridge: Bridge,
    pub sound: Sound,
    pub disk: Disk,
    /// Nanoseconds since 1970, for the real-time clock.
    pub wall_clock: u64,
    rtc_high: u32,
    pub power_off: bool,
    pub reboot: bool,
}

impl Devices {
    pub fn new(disk: Disk) -> Self {
        Devices {
            plic: Plic::default(),
            uart: Uart::default(),
            block: Block::new(disk.size()),
            keyboard: Input::keyboard(),
            mouse: Input::mouse(),
            net: Net::new(),
            bridge: Bridge::new(),
            sound: Sound::new(),
            disk,
            wall_clock: 0,
            rtc_high: 0,
            power_off: false,
            reboot: false,
        }
    }

    pub fn interrupt_pending(&self) -> bool {
        self.plic.best() != 0
    }

    /// Moves data between the devices and RAM, then updates interrupt lines.
    pub fn service(&mut self, ram: &mut [u8], cpu: &mut Cpu) {
        self.block.service(ram, cpu, &mut self.disk);
        self.keyboard.service(ram, cpu);
        self.mouse.service(ram, cpu);
        self.net.service(ram, cpu);
        self.bridge.service(ram, cpu);
        self.sound.service(ram, cpu);
        self.update_lines();
    }

    fn update_lines(&mut self) {
        let lines = [
            &self.block.queue, &self.keyboard.events, &self.mouse.events, &self.net.line,
            &self.bridge.line, &self.sound.line,
        ];
        for (i, line) in lines.into_iter().enumerate() {
            self.plic.line(VIRTIO_IRQ + i as u32, line.interrupt != 0);
        }
        self.plic.line(UART_IRQ, self.uart.interrupt() != 1);
    }

    pub fn load(&mut self, pa: u64, size: usize) -> Option<u64> {
        let v = match pa {
            _ if pa >= PLIC && pa < PLIC + 0x40_0000 => self.plic.load(pa - PLIC) as u64,
            _ if pa >= UART && pa < UART + 0x100 => self.uart.load(pa - UART) as u64,
            _ if pa >= RTC && pa < RTC + 0x100 => match pa - RTC {
                // Reading the low half also latches the high half.
                0 => {
                    self.rtc_high = (self.wall_clock >> 32) as u32;
                    self.wall_clock & 0xffff_ffff
                }
                4 => self.rtc_high as u64,
                _ => 0,
            },
            _ if pa >= VIRTIO && pa < VIRTIO_END => {
                let offset = pa & 0xfff;
                match (pa - VIRTIO) >> 12 {
                    0 => self.block.load(offset, size),
                    1 => self.keyboard.load(offset, size),
                    2 => self.mouse.load(offset, size),
                    3 => self.net.load(offset, size),
                    4 => self.bridge.load(offset, size),
                    _ => self.sound.load(offset, size),
                }
            }
            _ => return None,
        };
        self.update_lines();
        Some(v)
    }

    pub fn store(&mut self, pa: u64, _size: usize, value: u64) -> bool {
        match pa {
            _ if pa >= PLIC && pa < PLIC + 0x40_0000 => self.plic.store(pa - PLIC, value as u32),
            _ if pa >= UART && pa < UART + 0x100 => self.uart.store(pa - UART, value as u8),
            _ if pa >= RTC && pa < RTC + 0x100 => {}
            _ if pa >= VIRTIO && pa < VIRTIO_END => {
                let offset = pa & 0xfff;
                match (pa - VIRTIO) >> 12 {
                    0 => self.block.store(offset, value as u32),
                    1 => self.keyboard.store(offset, value as u32),
                    2 => self.mouse.store(offset, value as u32),
                    3 => self.net.line.store(offset, value as u32),
                    4 => self.bridge.line.store(offset, value as u32),
                    _ => {
                        self.sound.line.store(offset, value as u32);
                        if offset == 0x070 && value == 0 {
                            self.sound.reset();
                        }
                    }
                }
            }
            _ => return false,
        }
        self.update_lines();
        true
    }

    pub fn state(&mut self, s: &mut State) {
        self.plic.state(s);
        self.uart.state(s);
        self.block.state(s);
        self.keyboard.state(s);
        self.mouse.state(s);
        self.net.state(s);
        self.bridge.state(s);
        self.sound.state(s);
        s.u32(&mut self.rtc_high);
    }
}

/// The interrupt controller, with one context (supervisor mode on hart 0).
#[derive(Default)]
pub struct Plic {
    priority: [u32; 32],
    enabled: u32,
    threshold: u32,
    level: u32,
    claimed: u32,
}

impl Plic {
    fn line(&mut self, irq: u32, on: bool) {
        self.level = self.level & !(1 << irq) | (on as u32) << irq;
    }

    fn best(&self) -> u32 {
        let ready = self.level & self.enabled & !self.claimed;
        let mut best = 0;
        let mut top = self.threshold;
        for irq in 1..32 {
            if ready >> irq & 1 != 0 && self.priority[irq] > top {
                top = self.priority[irq];
                best = irq as u32;
            }
        }
        best
    }

    fn load(&mut self, at: u64) -> u32 {
        match at {
            0..=0x7f => self.priority[at as usize / 4],
            0x1000 => self.level & !self.claimed,
            0x2000 => self.enabled,
            0x20_0000 => self.threshold,
            0x20_0004 => {
                let irq = self.best();
                self.claimed |= 1 << irq & !1;
                irq
            }
            _ => 0,
        }
    }

    fn store(&mut self, at: u64, v: u32) {
        match at {
            0..=0x7f => self.priority[at as usize / 4] = v & 7,
            0x2000 => self.enabled = v & !1,
            0x20_0000 => self.threshold = v & 7,
            0x20_0004 if v < 32 => self.claimed &= !(1 << v),
            _ => {}
        }
    }

    fn state(&mut self, s: &mut State) {
        for priority in &mut self.priority {
            s.u32(priority);
        }
        s.u32(&mut self.enabled);
        s.u32(&mut self.threshold);
        s.u32(&mut self.level);
        s.u32(&mut self.claimed);
    }
}

/// A 16550 serial port.
#[derive(Default)]
pub struct Uart {
    pub input: std::collections::VecDeque<u8>,
    pub output: Vec<u8>,
    enable: u8,
    line_control: u8,
    modem_control: u8,
    scratch: u8,
    divisor: [u8; 2],
    transmit_empty: bool,
}

impl Uart {
    /// The interrupt identification register: 1 means nothing is pending.
    fn interrupt(&self) -> u8 {
        if self.enable & 1 != 0 && !self.input.is_empty() {
            4
        } else if self.enable & 2 != 0 && self.transmit_empty {
            2
        } else {
            1
        }
    }

    fn load(&mut self, at: u64) -> u8 {
        let latch = self.line_control & 0x80 != 0;
        match at {
            0 | 1 if latch => self.divisor[at as usize],
            0 => self.input.pop_front().unwrap_or(0),
            1 => self.enable,
            2 => {
                let id = self.interrupt();
                if id == 2 {
                    self.transmit_empty = false;
                }
                id | 0xc0
            }
            3 => self.line_control,
            4 => self.modem_control,
            5 => 0x60 | !self.input.is_empty() as u8,
            6 => 0xb0,
            7 => self.scratch,
            _ => 0,
        }
    }

    fn store(&mut self, at: u64, v: u8) {
        let latch = self.line_control & 0x80 != 0;
        match at {
            0 | 1 if latch => self.divisor[at as usize] = v,
            0 => {
                self.output.push(v);
                self.transmit_empty = true;
            }
            1 => {
                if v & 2 != 0 && self.enable & 2 == 0 {
                    self.transmit_empty = true;
                }
                self.enable = v;
            }
            3 => self.line_control = v,
            4 => self.modem_control = v,
            7 => self.scratch = v,
            _ => {}
        }
    }

    fn state(&mut self, s: &mut State) {
        s.byte_queue(&mut self.input);
        for v in [
            &mut self.enable, &mut self.line_control, &mut self.modem_control, &mut self.scratch,
        ] {
            s.u8(v);
        }
        for v in &mut self.divisor {
            s.u8(v);
        }
        s.bool(&mut self.transmit_empty);
    }
}
