//! Harita dosyasinin arama/rota bolumleri. Android'de mmap: RAM'e yalnizca dokunulan sayfalar gelir.
use std::{fs::File, io};

pub struct Data { ptr: *const u8, len: usize, #[cfg(not(target_os = "android"))] _own: Vec<u8> }
unsafe impl Send for Data {}
unsafe impl Sync for Data {}

impl Data {
    #[cfg(target_os = "android")]
    pub fn map(f: &File, at: u64, len: u64) -> io::Result<Data> {
        use std::{ffi::c_void, os::fd::AsRawFd};
        extern "C" { fn mmap(a: *mut c_void, l: usize, p: i32, f: i32, fd: i32, o: std::ffi::c_long) -> *mut c_void; }
        if at > i32::MAX as u64 || f.metadata()?.len() < at + len { return Err(io::ErrorKind::InvalidData.into()); }
        let p = unsafe { mmap(std::ptr::null_mut(), len as usize, 1, 1, f.as_raw_fd(), at as std::ffi::c_long) };
        if p as isize == -1 { return Err(io::Error::last_os_error()); }
        Ok(Data { ptr: p.cast(), len: len as usize })
    }
    #[cfg(not(target_os = "android"))]
    pub fn map(f: &File, at: u64, len: u64) -> io::Result<Data> {
        use std::io::{Read, Seek};
        let mut f = f.try_clone()?;
        f.seek(io::SeekFrom::Start(at))?;
        let mut v = vec![0; len as usize];
        f.read_exact(&mut v)?;
        Ok(Data { ptr: v.as_ptr(), len: v.len(), _own: v })
    }
    pub fn bytes(&self) -> &[u8] { unsafe { std::slice::from_raw_parts(self.ptr, self.len) } }
    pub fn u32(&self, at: usize) -> u32 { self.bytes().get(at..at + 4).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap())) }
    pub fn i32(&self, at: usize) -> i32 { self.u32(at) as i32 }
    pub fn u8(&self, at: usize) -> u8 { self.bytes().get(at).copied().unwrap_or(0) }
    pub fn cur(&self, at: usize) -> Cur { Cur { b: self.bytes(), i: at } }
}
#[cfg(target_os = "android")]
impl Drop for Data {
    fn drop(&mut self) {
        extern "C" { fn munmap(a: *mut std::ffi::c_void, l: usize) -> i32; }
        unsafe { munmap(self.ptr as *mut _, self.len); }
    }
}

/// Varint okuyucu; sinir disinda 0 dondurur, cokmez.
pub struct Cur<'a> { pub b: &'a [u8], pub i: usize }
impl<'a> Cur<'a> {
    pub fn u8(&mut self) -> u8 { let v = self.b.get(self.i).copied().unwrap_or(0); self.i += 1; v }
    pub fn var(&mut self) -> u32 {
        let (mut v, mut s) = (0u32, 0);
        loop { let b = self.u8(); v |= ((b & 127) as u32) << s; if b < 128 || s >= 28 { return v; } s += 7; }
    }
    pub fn zig(&mut self) -> i32 { let v = self.var(); (v >> 1) as i32 ^ -((v & 1) as i32) }
    pub fn text(&mut self) -> &'a str {
        let n = self.var() as usize;
        let s = self.b.get(self.i..self.i + n).unwrap_or(&[]);
        self.i += n;
        std::str::from_utf8(s).unwrap_or("")
    }
}

/// Bolumler: 0 arama, 1 rota. Yoksa None.
pub fn section(path: &str, n: usize) -> io::Result<Option<Data>> { locate(path, n)?.map(|(f, at, len)| Data::map(&f, at, len)).transpose() }
pub fn locate(path: &str, n: usize) -> io::Result<Option<(File, u64, u64)>> {
    use std::io::Read;
    let mut f = File::open(path)?;
    let mut h = [0u8; 64];
    f.read_exact(&mut h)?;
    let g = |o: usize| u64::from_le_bytes(h[o..o + 8].try_into().unwrap());
    let (at, len) = (g(24 + n * 16), g(32 + n * 16));
    if &h[..4] != b"CHM1" || len == 0 { return Ok(None); }
    Ok(Some((f, at, len)))
}

/// Dunya tam sayisi (0..2^31) icin metre/birim
pub fn meters_per_unit(y: i32) -> f64 {
    let t = std::f64::consts::PI * (1.0 - 2.0 * (y as f64 / 2f64.powi(31)));
    40_075_016.7 / 2f64.powi(31) / t.cosh()
}
pub fn distance(a: (i32, i32), b: (i32, i32)) -> f64 { (a.0 as f64 - b.0 as f64).hypot(a.1 as f64 - b.1 as f64) * meters_per_unit(a.1) }
