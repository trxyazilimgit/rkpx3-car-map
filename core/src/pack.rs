//! turkiye.chm okuyucusu. Dizin RAM'e alinmaz; yalnizca her 128. anahtar tutulur.
use std::{fs::File, io, os::unix::fs::FileExt};

const STEP: usize = 128;
const REC: usize = 20;

pub struct Pack { file: File, index_at: u64, count: usize, sparse: Vec<u64> }

fn bad(m: &str) -> io::Error { io::Error::new(io::ErrorKind::InvalidData, m) }
fn u64_at(b: &[u8], o: usize) -> u64 { u64::from_le_bytes(b[o..o + 8].try_into().unwrap()) }
fn u32_at(b: &[u8], o: usize) -> u32 { u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) }

pub fn key(z: u32, kind: u32, x: u32, y: u32) -> u64 { (z as u64) << 56 | (kind as u64) << 48 | (x as u64) << 24 | y as u64 }

impl Pack {
    pub fn open(path: &str) -> io::Result<Pack> {
        let file = File::open(path)?;
        let mut h = [0u8; 32];
        file.read_exact_at(&mut h, 0)?;
        if &h[..4] != b"CHM1" || u32_at(&h, 4) != 2 { return Err(bad("harita dosyasi bozuk veya eksik kopyalanmis")); }
        let (index_at, count) = (u64_at(&h, 8), u32_at(&h, 16) as usize);
        if file.metadata()?.len() < index_at + (count * REC) as u64 { return Err(bad("harita dosyasi eksik kopyalanmis")); }
        // Dizini kucuk parcalarla tara; tamami bellekte tutulmaz.
        let mut sparse = Vec::with_capacity(count / STEP + 1);
        let mut buf = vec![0u8; REC * STEP * 64];
        let mut i = 0;
        while i < count {
            let n = (count - i).min(STEP * 64);
            file.read_exact_at(&mut buf[..n * REC], index_at + (i * REC) as u64)?;
            sparse.extend((0..n).step_by(STEP).map(|k| u64_at(&buf, k * REC)));
            i += n;
        }
        Ok(Pack { file, index_at, count, sparse })
    }

    /// Karo yoksa Ok(None).
    pub fn tile(&self, key: u64) -> io::Result<Option<Vec<u8>>> {
        let s = self.sparse.partition_point(|&k| k <= key);
        if s == 0 { return Ok(None); }
        let first = (s - 1) * STEP;
        let n = (self.count - first).min(STEP);
        let mut b = [0u8; REC * STEP];
        self.file.read_exact_at(&mut b[..n * REC], self.index_at + (first * REC) as u64)?;
        let (mut lo, mut hi) = (0, n);
        while lo < hi {
            let m = (lo + hi) / 2;
            if u64_at(&b, m * REC) < key { lo = m + 1 } else { hi = m }
        }
        if lo == n || u64_at(&b, lo * REC) != key { return Ok(None); }
        let mut d = vec![0u8; u32_at(&b, lo * REC + 16) as usize];
        self.file.read_exact_at(&mut d, u64_at(&b, lo * REC + 8))?;
        miniz_oxide::inflate::decompress_to_vec_with_limit(&d, 32 << 20).map(Some).map_err(|_| bad("karo acilamadi"))
    }
}
