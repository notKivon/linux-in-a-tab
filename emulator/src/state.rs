//! Saves and loads the state of the machine. Each part has one function that
//! lists its fields, which does either job.

use std::collections::VecDeque;

pub struct State {
    pub data: Vec<u8>,
    at: usize,
    loading: bool,
    /// Set if the data ran out, which means it was not saved by this version.
    pub failed: bool,
}

impl State {
    pub fn save() -> Self {
        State { data: Vec::new(), at: 0, loading: false, failed: false }
    }
    pub fn load(data: Vec<u8>) -> Self {
        State { data, at: 0, loading: true, failed: false }
    }
    pub fn loading(&self) -> bool {
        self.loading
    }
    pub fn finished(&self) -> bool {
        !self.failed && self.at == self.data.len()
    }

    fn raw(&mut self, bytes: &mut [u8]) {
        if !self.loading {
            self.data.extend_from_slice(bytes);
            return;
        }
        match self.data.get(self.at..self.at + bytes.len()) {
            Some(from) => bytes.copy_from_slice(from),
            None => self.failed = true,
        }
        self.at += bytes.len();
    }
    pub fn u64(&mut self, v: &mut u64) {
        let mut bytes = v.to_le_bytes();
        self.raw(&mut bytes);
        *v = u64::from_le_bytes(bytes);
    }
    pub fn u32(&mut self, v: &mut u32) {
        let mut wide = *v as u64;
        self.u64(&mut wide);
        *v = wide as u32;
    }
    pub fn u16(&mut self, v: &mut u16) {
        let mut wide = *v as u64;
        self.u64(&mut wide);
        *v = wide as u16;
    }
    pub fn u8(&mut self, v: &mut u8) {
        let mut wide = *v as u64;
        self.u64(&mut wide);
        *v = wide as u8;
    }
    pub fn bool(&mut self, v: &mut bool) {
        let mut wide = *v as u64;
        self.u64(&mut wide);
        *v = wide != 0;
    }
    pub fn usize(&mut self, v: &mut usize) {
        let mut wide = *v as u64;
        self.u64(&mut wide);
        *v = wide as usize;
    }
    /// The length of a list, limited to what could be left in the data.
    fn length(&mut self, len: usize) -> usize {
        let mut len = len;
        self.usize(&mut len);
        if self.loading && len > self.data.len() {
            self.failed = true;
            return 0;
        }
        len
    }
    pub fn bytes(&mut self, v: &mut Vec<u8>) {
        let len = self.length(v.len());
        v.resize(len, 0);
        self.raw(v);
    }
    pub fn byte_queue(&mut self, v: &mut VecDeque<u8>) {
        let mut list: Vec<u8> = v.iter().copied().collect();
        self.bytes(&mut list);
        *v = list.into();
    }
    pub fn queue<T: Default>(&mut self, v: &mut VecDeque<T>, mut one: impl FnMut(&mut Self, &mut T)) {
        let len = self.length(v.len());
        v.resize_with(len, T::default);
        for item in v {
            one(self, item);
        }
    }
}
