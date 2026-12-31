//! Karo cozumu ve cizgilerin ucgenlenmesi (yukleyici is parcaciginda calisir).
pub const EXTENT: f64 = 8192.0;

/// Kose: konum i16x2 + (cizgilerde) normal i8x2 + 2 bos bayt.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Vertex { pub x: i16, pub y: i16, pub nx: i8, pub ny: i8, pub pad: [u8; 2] }
/// i8 normal olcegi: gonye payi icin 1.0 = 63.
pub const NORMAL: f64 = 63.0;

pub struct Draw { pub line: bool, pub class: u8, pub flags: u8, pub first: u32, pub count: u32 }
#[derive(Default)]
pub struct Chunk { pub verts: Vec<Vertex>, pub idx: Vec<u16>, pub draws: Vec<Draw> }
pub struct Label { pub class: u8, pub rank: u8, pub path: Vec<(i16, i16)>, pub text: String }
#[derive(Default)]
pub struct Tile { pub chunks: Vec<Chunk>, pub labels: Vec<Label> }

struct Reader<'a> { b: &'a [u8], i: usize }
impl Reader<'_> {
    fn u8(&mut self) -> Option<u8> { let v = *self.b.get(self.i)?; self.i += 1; Some(v) }
    fn var(&mut self) -> Option<u32> {
        let (mut v, mut s) = (0u32, 0);
        loop {
            let b = self.u8()?;
            v |= ((b & 127) as u32) << s;
            if b < 128 { return Some(v); }
            s += 7;
            if s > 28 { return None; }
        }
    }
    fn zig(&mut self) -> Option<i32> { let v = self.var()?; Some((v >> 1) as i32 ^ -((v & 1) as i32)) }
    fn points(&mut self, n: usize, out: &mut Vec<(i16, i16)>) -> Option<()> {
        out.clear();
        let (mut x, mut y) = (0i32, 0i32);
        for _ in 0..n { x += self.zig()?; y += self.zig()?; out.push((x as i16, y as i16)); }
        Some(())
    }
    fn text(&mut self) -> Option<String> {
        let n = self.var()? as usize;
        let s = self.b.get(self.i..self.i + n)?;
        self.i += n;
        Some(String::from_utf8_lossy(s).into_owned())
    }
}

/// Bozuk veri None dondurur, cokme olmaz.
pub fn decode(b: &[u8]) -> Option<Tile> {
    let mut r = Reader { b, i: 0 };
    let mut t = Tile::default();
    let mut p = Vec::new();
    while r.i < b.len() {
        match r.u8()? {
            1 => {
                let class = r.u8()?;
                let (nv, ni) = (r.var()? as usize, r.var()? as usize);
                r.points(nv, &mut p)?;
                let c = room(&mut t.chunks, nv);
                let base = c.verts.len();
                c.verts.extend(p.iter().map(|&(x, y)| Vertex { x, y, nx: 0, ny: 0, pad: [0; 2] }));
                let first = c.idx.len() as u32;
                let mut k = 0i32;
                for _ in 0..ni {
                    k += r.zig()?;
                    if k < 0 || k as usize >= nv { return None; }
                    c.idx.push((base + k as usize) as u16);
                }
                c.draws.push(Draw { line: false, class, flags: 0, first, count: ni as u32 });
            }
            2 => {
                let (class, flags, n) = (r.u8()?, r.u8()?, r.var()?);
                for _ in 0..n {
                    let np = r.var()? as usize;
                    r.points(np, &mut p)?;
                    for part in p.chunks(8000) { line(room(&mut t.chunks, part.len() * 4), class, flags, part); }
                }
            }
            3 => {
                let (class, rank) = (r.u8()?, r.u8()?);
                r.points(1, &mut p)?;
                t.labels.push(Label { class, rank, path: p.clone(), text: r.text()? });
            }
            4 => {
                let (class, rank, n) = (r.u8()? | 128, r.u8()?, r.var()? as usize);
                r.points(n, &mut p)?;
                t.labels.push(Label { class, rank, path: p.clone(), text: r.text()? });
            }
            _ => return None,
        }
    }
    Some(t)
}

fn room(c: &mut Vec<Chunk>, need: usize) -> &mut Chunk {
    if c.last().map_or(true, |l| l.verts.len() + need > 65535) { c.push(Chunk::default()); }
    c.last_mut().unwrap()
}

fn line(c: &mut Chunk, class: u8, flags: u8, p: &[(i16, i16)]) {
    if p.len() < 2 { return; }
    let first = c.idx.len() as u32;
    let dir = |a: (i16, i16), b: (i16, i16)| {
        let (x, y) = (b.0 as f32 - a.0 as f32, b.1 as f32 - a.1 as f32);
        let l = (x * x + y * y).sqrt().max(1e-6);
        (x / l, y / l)
    };
    let mut put = |at: (i16, i16), l: (f32, f32), r: (f32, f32)| {
        let k = NORMAL as f32;
        for n in [l, r] { c.verts.push(Vertex { x: at.0, y: at.1, nx: (n.0 * k) as i8, ny: (n.1 * k) as i8, pad: [0; 2] }); }
        (c.verts.len() - 2) as u16
    };
    let mut quads: Vec<(u16, u16)> = Vec::with_capacity(p.len());
    let mut d = dir(p[0], p[1]);
    // Uclar yarim genislik uzatilir; kavsaklarda bosluk kalmaz.
    let mut prev = put(p[0], (-d.1 - d.0, d.0 - d.1), (d.1 - d.0, -d.0 - d.1));
    for i in 1..p.len() {
        let end = put_join(&mut put, p, i, &mut d, &dir);
        quads.push((prev, end.0));
        prev = end.1;
    }
    for (a, b) in quads { c.idx.extend([a, a + 1, b, a + 1, b + 1, b]); }
    let count = c.idx.len() as u32 - first;
    match c.draws.last_mut() {
        Some(l) if l.line && l.class == class && l.flags == flags && l.first + l.count == first => l.count += count,
        _ => c.draws.push(Draw { line: true, class, flags, first, count }),
    }
}

/// (gelen parcanin bitisi, giden parcanin baslangici)
fn put_join(put: &mut impl FnMut((i16, i16), (f32, f32), (f32, f32)) -> u16, p: &[(i16, i16)], i: usize, d: &mut (f32, f32), dir: &impl Fn((i16, i16), (i16, i16)) -> (f32, f32)) -> (u16, u16) {
    let a = *d;
    let cap = |put: &mut dyn FnMut((i16, i16), (f32, f32), (f32, f32)) -> u16| put(p[i], (-a.1 + a.0, a.0 + a.1), (a.1 + a.0, -a.0 + a.1));
    if i + 1 == p.len() { let e = cap(put); return (e, e); }
    let b = dir(p[i], p[i + 1]);
    *d = b;
    let dot = a.0 * b.0 + a.1 * b.1;
    if dot > -0.1 {
        // gonye = (na + nb) / (1 + dot)
        let k = 1.0 / (1.0 + dot);
        let m = ((-a.1 - b.1) * k, (a.0 + b.0) * k);
        let e = put(p[i], m, (-m.0, -m.1));
        return (e, e);
    }
    let e = cap(put);
    let s = put(p[i], (-b.1 - b.0, b.0 - b.1), (b.1 - b.0, -b.0 - b.1));
    (e, s)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn corrupt_data_is_rejected() {
        assert!(decode(&[9]).is_none());
        assert!(decode(&[1, 0, 3, 3, 0]).is_none());
        for n in 0..200u8 { let _ = decode(&[2, n, 0, n, n, n, 200, n, 1]); }
    }
    #[test]
    fn line_makes_two_triangles_per_segment() {
        // 2 noktali tek cizgi: (0,0)->(10,0)
        let t = decode(&[2, 9, 0, 1, 2, 0, 0, 20, 0]).unwrap();
        assert_eq!(t.chunks[0].idx.len(), 6);
        assert_eq!(t.chunks[0].verts.len(), 4);
        assert_eq!(t.chunks[0].verts[2].x, 10);
    }
}
