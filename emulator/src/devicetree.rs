//! Builds the device tree, which tells Linux what hardware it has.

use crate::cpu::RAM_BASE;
use crate::devices::{PLIC, RTC, UART, UART_IRQ, VIRTIO, VIRTIO_COUNT, VIRTIO_IRQ};

#[derive(Default)]
struct Tree {
    body: Vec<u8>,
    strings: Vec<u8>,
}

impl Tree {
    fn word(&mut self, v: u32) {
        self.body.extend(v.to_be_bytes());
    }
    fn pad(&mut self) {
        while self.body.len() % 4 != 0 {
            self.body.push(0);
        }
    }
    fn node(&mut self, name: &str, inside: impl FnOnce(&mut Self)) {
        self.word(1);
        self.body.extend(name.as_bytes());
        self.body.push(0);
        self.pad();
        inside(self);
        self.word(2);
    }
    fn bytes(&mut self, name: &str, value: &[u8]) {
        self.word(3);
        self.word(value.len() as u32);
        self.word(self.strings.len() as u32);
        self.strings.extend(name.as_bytes());
        self.strings.push(0);
        self.body.extend(value);
        self.pad();
    }
    /// Separate several strings with a zero character.
    fn text(&mut self, name: &str, value: &str) {
        self.bytes(name, &[value.as_bytes(), &[0]].concat());
    }
    fn cells(&mut self, name: &str, values: &[u32]) {
        self.bytes(name, &values.iter().flat_map(|v| v.to_be_bytes()).collect::<Vec<_>>());
    }
    fn range(&mut self, start: u64, len: u64) {
        self.cells("reg", &[(start >> 32) as u32, start as u32, (len >> 32) as u32, len as u32]);
    }
}

pub struct Screen {
    pub width: u32,
    pub height: u32,
    /// Offset of the pixels in RAM.
    pub offset: usize,
}

pub fn build(ram_size: usize, screen: &Screen, command_line: &str, seed: &[u8]) -> Vec<u8> {
    const CPU_INTC: u32 = 1;
    const PLIC_ID: u32 = 2;
    let mut t = Tree::default();
    t.node("", |t| {
        t.cells("#address-cells", &[2]);
        t.cells("#size-cells", &[2]);
        t.text("compatible", "linux-emulator");
        t.text("model", "RISC-V emulator");
        t.node("chosen", |t| {
            t.text("bootargs", command_line);
            t.text("stdout-path", "/soc/serial@10000000");
            t.bytes("rng-seed", seed);
            t.cells("#address-cells", &[2]);
            t.cells("#size-cells", &[2]);
            t.bytes("ranges", &[]);
            let start = RAM_BASE + screen.offset as u64;
            t.node(&format!("framebuffer@{start:x}"), |t| {
                t.text("compatible", "simple-framebuffer");
                t.range(start, screen.width as u64 * screen.height as u64 * 4);
                t.cells("width", &[screen.width]);
                t.cells("height", &[screen.height]);
                t.cells("stride", &[screen.width * 4]);
                t.text("format", "x8r8g8b8");
            });
        });
        t.node("reserved-memory", |t| {
            t.cells("#address-cells", &[2]);
            t.cells("#size-cells", &[2]);
            t.bytes("ranges", &[]);
            let start = RAM_BASE + screen.offset as u64;
            t.node(&format!("screen@{start:x}"), |t| {
                t.range(start, (ram_size - screen.offset) as u64);
                t.bytes("no-map", &[]);
            });
        });
        t.node("memory@80000000", |t| {
            t.text("device_type", "memory");
            t.range(RAM_BASE, ram_size as u64);
        });
        t.node("cpus", |t| {
            t.cells("#address-cells", &[1]);
            t.cells("#size-cells", &[0]);
            t.cells("timebase-frequency", &[10_000_000]);
            t.node("cpu@0", |t| {
                t.text("device_type", "cpu");
                t.cells("reg", &[0]);
                t.text("status", "okay");
                t.text("compatible", "riscv");
                t.text("riscv,isa", "rv64imafdc_zicntr_zicsr_zifencei_sstc");
                t.text("riscv,isa-base", "rv64i");
                t.text(
                    "riscv,isa-extensions",
                    "i\0m\0a\0f\0d\0c\0zicntr\0zicsr\0zifencei\0sstc",
                );
                t.text("mmu-type", "riscv,sv39");
                t.node("interrupt-controller", |t| {
                    t.cells("#interrupt-cells", &[1]);
                    t.bytes("interrupt-controller", &[]);
                    t.text("compatible", "riscv,cpu-intc");
                    t.cells("phandle", &[CPU_INTC]);
                });
            });
        });
        t.node("soc", |t| {
            t.cells("#address-cells", &[2]);
            t.cells("#size-cells", &[2]);
            t.text("compatible", "simple-bus");
            t.bytes("ranges", &[]);
            t.node("interrupt-controller@c000000", |t| {
                t.text("compatible", "sifive,plic-1.0.0\0riscv,plic0");
                t.range(PLIC, 0x40_0000);
                t.cells("#interrupt-cells", &[1]);
                t.cells("#address-cells", &[0]);
                t.bytes("interrupt-controller", &[]);
                t.cells("interrupts-extended", &[CPU_INTC, 9]);
                t.cells("riscv,ndev", &[31]);
                t.cells("phandle", &[PLIC_ID]);
            });
            t.node("rtc@101000", |t| {
                t.text("compatible", "google,goldfish-rtc");
                t.range(RTC, 0x1000);
                t.cells("interrupt-parent", &[PLIC_ID]);
                t.cells("interrupts", &[11]);
            });
            t.node("serial@10000000", |t| {
                t.text("compatible", "ns16550a");
                t.range(UART, 0x100);
                t.cells("clock-frequency", &[3_686_400]);
                t.cells("interrupt-parent", &[PLIC_ID]);
                t.cells("interrupts", &[UART_IRQ]);
            });
            for i in 0..VIRTIO_COUNT {
                let start = VIRTIO + i as u64 * 0x1000;
                t.node(&format!("virtio_mmio@{start:x}"), |t| {
                    t.text("compatible", "virtio,mmio");
                    t.range(start, 0x1000);
                    t.cells("interrupt-parent", &[PLIC_ID]);
                    t.cells("interrupts", &[VIRTIO_IRQ + i]);
                });
            }
        });
    });
    t.word(9);

    let body_at = 40 + 16;
    let strings_at = body_at + t.body.len();
    let total = strings_at + t.strings.len();
    let header = [
        0xd00d_feed, total, body_at, strings_at, 40, 17, 16, 0, t.strings.len(), t.body.len(),
    ];
    let mut out: Vec<u8> = header.iter().flat_map(|&v| (v as u32).to_be_bytes()).collect();
    out.extend([0; 16]);
    out.extend(t.body);
    out.extend(t.strings);
    out
}
