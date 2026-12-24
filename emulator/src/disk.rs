//! A disk that is downloaded piece by piece, as the guest reads it.

pub const CHUNK: usize = 256 * 1024;
/// Changes are saved in blocks of this size.
pub const BLOCK: usize = 4096;

pub struct Disk {
    size: usize,
    chunks: Vec<Option<Box<[u8]>>>,
    /// Chunks the guest is waiting for and the host has not been asked for.
    pub wanted: Vec<u32>,
    asked: Vec<bool>,
    /// Blocks changed since the host last collected them.
    changed: Vec<u32>,
    is_changed: Vec<bool>,
}

impl Disk {
    pub fn new(size: usize) -> Self {
        let count = size.div_ceil(CHUNK);
        Disk {
            size,
            chunks: vec![None; count],
            wanted: Vec::new(),
            asked: vec![false; count],
            changed: Vec::new(),
            is_changed: vec![false; size.div_ceil(BLOCK)],
        }
    }

    pub fn size(&self) -> usize {
        self.size
    }

    pub fn provide(&mut self, index: usize, data: Box<[u8]>) {
        if index < self.chunks.len() && data.len() == CHUNK {
            self.chunks[index] = Some(data);
        }
    }

    /// Lets the host ask again after a failed download.
    pub fn retry(&mut self, index: usize) {
        if index < self.asked.len() {
            self.asked[index] = false;
        }
    }

    /// Checks that a range is present, and asks for it if it is not.
    pub fn ready(&mut self, at: usize, len: usize) -> bool {
        let mut ready = true;
        if len == 0 {
            return true;
        }
        for index in at / CHUNK..=(at + len - 1) / CHUNK {
            if self.chunks[index].is_none() {
                ready = false;
                if !self.asked[index] {
                    self.asked[index] = true;
                    self.wanted.push(index as u32);
                }
            }
        }
        ready
    }

    pub fn read(&self, mut at: usize, mut out: &mut [u8]) {
        while !out.is_empty() {
            let start = at % CHUNK;
            let n = out.len().min(CHUNK - start);
            let (head, rest) = out.split_at_mut(n);
            match &self.chunks[at / CHUNK] {
                Some(chunk) => head.copy_from_slice(&chunk[start..start + n]),
                None => head.fill(0),
            }
            out = rest;
            at += n;
        }
    }

    pub fn write(&mut self, mut at: usize, mut data: &[u8]) {
        if data.is_empty() {
            return;
        }
        for block in at / BLOCK..=(at + data.len() - 1) / BLOCK {
            if !self.is_changed[block] {
                self.is_changed[block] = true;
                self.changed.push(block as u32);
            }
        }
        while !data.is_empty() {
            let start = at % CHUNK;
            let n = data.len().min(CHUNK - start);
            if let Some(chunk) = &mut self.chunks[at / CHUNK] {
                chunk[start..start + n].copy_from_slice(&data[..n]);
            }
            data = &data[n..];
            at += n;
        }
    }

    pub fn take_changed(&mut self) -> Vec<u32> {
        for &block in &self.changed {
            self.is_changed[block as usize] = false;
        }
        core::mem::take(&mut self.changed)
    }
}
