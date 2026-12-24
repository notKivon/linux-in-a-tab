//! Runs the emulator without a browser, for testing.
//!
//! native test <file.bin>...          run instruction tests
//! native boot <Image> <disk.img> <seconds> [script]
//!
//! Each line of a script is `<seconds> <command>`, where the command is one of
//! `shot <file.ppm>`, `click <x> <y> [button]`, `move <x> <y>`, `type <text>`,
//! `key <code>` and `serial <text>`.

use emulator::cpu::RAM_BASE;
use emulator::disk::CHUNK;
use emulator::machine::Machine;
use emulator::virtio::POINTER_MAX;
use std::io::Write;
use std::time::{Duration, Instant, SystemTime};

const WIDTH: u32 = 1024;
const HEIGHT: u32 = 768;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("test") => test(&args[2..]),
        Some("boot") => boot(&args[2..]),
        _ => eprintln!("usage: native test <file.bin>... | native boot <Image> <disk> <seconds>"),
    }
}

/// A test ends by asking the firmware to power off, with its result in a1.
fn test(files: &[String]) {
    let mut failed = 0;
    for file in files {
        let mut m = Machine::new(32 << 20, 64, 64, CHUNK);
        let image = std::fs::read(file).unwrap();
        m.ram[..image.len()].copy_from_slice(&image);
        m.cpu.pc = RAM_BASE;
        for ms in 0..200 {
            if m.dev.power_off {
                break;
            }
            m.run(ms as f64, 0.0, 200_000);
        }
        let result = m.cpu.x[9];
        if !m.dev.power_off || result != 0 {
            failed += 1;
            let why = if m.dev.power_off { "failed test" } else { "hung after test" };
            println!("{file}: {why} {result} at {:x}", m.cpu.pc);
        }
    }
    println!("{} passed, {failed} failed", files.len() - failed);
    std::process::exit((failed > 0) as i32);
}

fn key_for(c: char) -> Option<(u16, bool)> {
    let rows = [
        (2, "1234567890-=", "!@#$%^&*()_+"),
        (16, "qwertyuiop[]", "QWERTYUIOP{}"),
        (30, "asdfghjkl;'`", "ASDFGHJKL:\"~"),
        (43, "\\zxcvbnm,./", "|ZXCVBNM<>?"),
    ];
    for (first, plain, shifted) in rows {
        if let Some(i) = plain.find(c) {
            return Some((first + i as u16, false));
        }
        if let Some(i) = shifted.find(c) {
            return Some((first + i as u16, true));
        }
    }
    match c {
        ' ' => Some((57, false)),
        '\n' => Some((28, false)),
        _ => None,
    }
}

fn act(m: &mut Machine, command: &str) {
    let (verb, rest) = command.split_once(' ').unwrap_or((command, ""));
    let numbers: Vec<u32> = rest.split(' ').filter_map(|n| n.parse().ok()).collect();
    match verb {
        "shot" => {
            let mut out = format!("P6 {WIDTH} {HEIGHT} 255\n").into_bytes();
            for p in m.pixels().chunks(4) {
                out.extend([p[2], p[1], p[0]]);
            }
            std::fs::write(rest, out).unwrap();
        }
        "move" | "click" => {
            let scale = |v: u32, size: u32| v * POINTER_MAX / (size - 1);
            m.dev.mouse.move_to(scale(numbers[0], WIDTH), scale(numbers[1], HEIGHT));
            if verb == "click" {
                let button = numbers.get(2).copied().unwrap_or(0) as u16;
                m.dev.mouse.button(button, true);
                m.dev.mouse.button(button, false);
            }
        }
        "type" => {
            for c in rest.replace("\\n", "\n").chars() {
                let Some((code, shift)) = key_for(c) else { continue };
                if shift {
                    m.dev.keyboard.key(42, true);
                }
                m.dev.keyboard.key(code, true);
                m.dev.keyboard.key(code, false);
                if shift {
                    m.dev.keyboard.key(42, false);
                }
            }
        }
        "key" => {
            m.dev.keyboard.key(numbers[0] as u16, true);
            m.dev.keyboard.key(numbers[0] as u16, false);
        }
        "serial" => m.dev.uart.input.extend(rest.replace("\\n", "\n").bytes()),
        _ => eprintln!("unknown command: {command}"),
    }
}

fn boot(args: &[String]) {
    let kernel = std::fs::read(&args[0]).unwrap();
    let mut image = std::fs::read(&args[1]).unwrap();
    image.resize(image.len().next_multiple_of(CHUNK), 0);
    let limit: f64 = args[2].parse().unwrap();
    let script = args.get(3).map(|f| std::fs::read_to_string(f).unwrap()).unwrap_or_default();
    let mut script = script
        .lines()
        .filter_map(|l| l.split_once(' '))
        .map(|(t, c)| (t.parse::<f64>().unwrap(), c))
        .peekable();

    let mut m = Machine::new(256 << 20, WIDTH, HEIGHT, image.len());
    let options = std::env::var("CMDLINE")
        .unwrap_or("console=ttyS0 root=/dev/vda rootfstype=ext4 rootflags=commit=1,nodelalloc,dioread_lock rw quiet".into());
    m.load_kernel(&kernel, &options, &[7; 32]);
    let start = Instant::now();
    let mut idle = Duration::ZERO;
    // With PROFILE set, prints where the guest spent its time.
    let profile = std::env::var("PROFILE").is_ok();
    let mut samples = std::collections::HashMap::<u64, u32>::new();
    loop {
        let uptime = start.elapsed().as_secs_f64();
        while script.peek().is_some_and(|(t, _)| *t <= uptime) {
            let (_, command) = script.next().unwrap();
            act(&mut m, command);
        }
        if uptime > limit || m.dev.power_off || m.dev.reboot {
            break;
        }
        let wall = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap();
        m.run(uptime * 1e3, wall.as_secs_f64() * 1e3, if profile { 20_000 } else { 500_000 });
        if profile && !m.cpu.waiting {
            *samples.entry(m.cpu.pc).or_insert(0) += 1;
        }
        for index in std::mem::take(&mut m.dev.disk.wanted) {
            let at = index as usize * CHUNK;
            m.dev.disk.provide(index as usize, image[at..at + CHUNK].into());
            m.dev.block.retry = true;
        }
        if !m.dev.uart.output.is_empty() {
            std::io::stdout().write_all(&m.dev.uart.output).unwrap();
            std::io::stdout().flush().unwrap();
            m.dev.uart.output.clear();
        }
        if m.idle_until().is_some() && !m.dev.block.retry {
            let nap = Duration::from_micros(500);
            std::thread::sleep(nap);
            idle += nap;
        }
    }
    for (pc, count) in &samples {
        println!("sample {pc:x} {count}");
    }
    let busy = (start.elapsed() - idle).as_secs_f64();
    eprintln!(
        "\n[{:.1}s, busy {:.1}s, {:.0}M halfwords/s, pc {:x}, blocks changed: {}]",
        start.elapsed().as_secs_f64(),
        busy,
        m.cpu.executed as f64 / busy / 1e6,
        m.cpu.pc,
        m.dev.disk.take_changed().len(),
    );
}
