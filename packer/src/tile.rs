//! Karo ikili bicimi. Okuyucusu: core/src/tile.rs
//! Sayilar varint, koordinatlar zigzag fark. Karo 8192 birim.
use crate::geom::{Pt, WORLD_BITS};

pub const EXTENT_BITS: u32 = 13;
pub const LEVELS: [u32; 5] = [6, 8, 10, 12, 14];

pub fn local(p: Pt, z: u32, x: u32, y: u32) -> (i32, i32) {
    let s = WORLD_BITS - z;
    let q = s - EXTENT_BITS;
    (((p.0 as i64 - ((x as i64) << s)) >> q) as i32, ((p.1 as i64 - ((y as i64) << s)) >> q) as i32)
}
pub fn varint(o: &mut Vec<u8>, mut v: u32) {
    while v >= 128 { o.push(v as u8 | 128); v >>= 7; }
    o.push(v as u8);
}
pub fn zig(o: &mut Vec<u8>, v: i32) { varint(o, ((v << 1) ^ (v >> 31)) as u32); }
fn points(o: &mut Vec<u8>, p: &[(i32, i32)]) {
    let (mut x, mut y) = (0, 0);
    for &(a, b) in p { zig(o, a - x); zig(o, b - y); x = a; y = b; }
}

/// 1: ucgenlenmis alan parcasi (en fazla 65535 kose)
pub fn fill(o: &mut Vec<u8>, class: u8, v: &[(i32, i32)], idx: &[u32]) {
    o.extend([1, class]);
    varint(o, v.len() as u32);
    varint(o, idx.len() as u32);
    points(o, v);
    let mut prev = 0i32;
    for &i in idx { zig(o, i as i32 - prev); prev = i as i32; }
}
/// 2: ayni siniftan cizgiler; flags: 1 kopru, 2 tunel
pub fn lines(o: &mut Vec<u8>, class: u8, flags: u8, l: &[Vec<(i32, i32)>]) {
    o.extend([2, class, flags]);
    varint(o, l.len() as u32);
    for p in l { varint(o, p.len() as u32); points(o, p); }
}
/// 3: nokta etiketi
pub fn label(o: &mut Vec<u8>, class: u8, rank: u8, p: (i32, i32), name: &str) {
    o.extend([3, class, rank]);
    points(o, &[p]);
    text(o, name);
}
/// 4: cizgi boyunca etiket (sokak adi) veya yol numarasi
pub fn line_label(o: &mut Vec<u8>, class: u8, rank: u8, p: &[(i32, i32)], name: &str) {
    o.extend([4, class, rank]);
    varint(o, p.len() as u32);
    points(o, p);
    text(o, name);
}
fn text(o: &mut Vec<u8>, s: &str) { varint(o, s.len() as u32); o.extend(s.as_bytes()); }
