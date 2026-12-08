use super::disk::Partition;
use std::hash::{Hash, Hasher};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Compression { None, Fast, High }

impl Compression {
    pub fn percent(self) -> u32 {
        match self { Self::None => 100, Self::Fast => 65, Self::High => 48 }
    }

    pub fn label(self) -> &'static str {
        match self { Self::None => "No", Self::Fast => "Fast", Self::High => "High" }
    }
}

#[derive(Debug, Hash)]
pub struct Image {
    pub disk: bool,
    pub parts: Vec<Partition>,
    pub compression: Compression,
    pub spans: Vec<(String, u32)>,
    pub checksum: Option<u64>,
}

impl Image {
    pub fn checksum(&self) -> u64 {
        let mut hash = Crc32(u32::MAX);
        (self.disk, &self.parts, self.compression, &self.spans).hash(&mut hash);
        hash.finish()
    }
}

struct Crc32(u32);

impl Hasher for Crc32 {
    fn finish(&self) -> u64 { u64::from(!self.0) }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 ^= u32::from(byte);
            for _ in 0..8 {
                let polynomial = if self.0 & 1 == 1 { 0xedb88320 } else { 0 };
                self.0 = (self.0 >> 1) ^ polynomial;
            }
        }
    }
}
