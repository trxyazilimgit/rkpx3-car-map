//! Sabit noktali Mercator dunyasi (0..2^31) ve kirpma/sadelestirme.
pub type Pt = (i32, i32);
pub const WORLD_BITS: u32 = 31;

pub fn project(lon: f64, lat: f64) -> Pt {
    let w = (1u64 << WORLD_BITS) as f64;
    let s = lat.clamp(-85.0, 85.0).to_radians().sin();
    let y = 0.5 - ((1.0 + s) / (1.0 - s)).ln() / (4.0 * std::f64::consts::PI);
    (((lon + 180.0) / 360.0 * w) as i32, (y * w) as i32)
}

#[derive(Clone, Copy, Debug)]
pub struct Rect { pub x0: i64, pub y0: i64, pub x1: i64, pub y1: i64 }

impl Rect {
    pub fn of(p: &[Pt]) -> Rect {
        let mut r = Rect { x0: i64::MAX, y0: i64::MAX, x1: i64::MIN, y1: i64::MIN };
        for &(x, y) in p {
            r.x0 = r.x0.min(x as i64); r.x1 = r.x1.max(x as i64);
            r.y0 = r.y0.min(y as i64); r.y1 = r.y1.max(y as i64);
        }
        r
    }
    pub fn hits(&self, o: &Rect) -> bool { self.x0 <= o.x1 && o.x0 <= self.x1 && self.y0 <= o.y1 && o.y0 <= self.y1 }
    pub fn inside(&self, o: &Rect) -> bool { self.x0 >= o.x0 && self.x1 <= o.x1 && self.y0 >= o.y0 && self.y1 <= o.y1 }
}

/// Karo siniri; `buf` 1/32 karo tamponu ekler.
pub fn tile_rect(z: u32, x: u32, y: u32) -> Rect {
    let s = 1i64 << (WORLD_BITS - z);
    let b = s / 32;
    Rect { x0: x as i64 * s - b, y0: y as i64 * s - b, x1: (x as i64 + 1) * s + b, y1: (y as i64 + 1) * s + b }
}

fn lerp_at(a: Pt, b: Pt, vertical: bool, v: i64) -> Pt {
    let (ax, ay, bx, by) = (a.0 as i64, a.1 as i64, b.0 as i64, b.1 as i64);
    if vertical { (v as i32, (ay + ((by - ay) as i128 * (v - ax) as i128 / (bx - ax) as i128) as i64) as i32) }
    else { ((ax + ((bx - ax) as i128 * (v - ay) as i128 / (by - ay) as i128) as i64) as i32, v as i32) }
}

const SIDES: [(bool, bool); 4] = [(true, true), (true, false), (false, true), (false, false)];
fn side(r: &Rect, s: (bool, bool)) -> i64 {
    match s { (true, true) => r.x0, (true, false) => r.x1, (false, true) => r.y0, _ => r.y1 }
}
fn within(p: Pt, s: (bool, bool), v: i64) -> bool {
    let c = if s.0 { p.0 as i64 } else { p.1 as i64 };
    if s.1 { c >= v } else { c <= v }
}

/// Sutherland-Hodgman; halka kapali nokta tekrari icermez.
pub fn clip_ring(ring: &[Pt], r: &Rect) -> Vec<Pt> {
    let mut cur = ring.to_vec();
    for s in SIDES {
        if cur.len() < 3 { return Vec::new(); }
        let v = side(r, s);
        let mut out = Vec::with_capacity(cur.len() + 4);
        let mut a = cur[cur.len() - 1];
        for &b in &cur {
            let (ia, ib) = (within(a, s, v), within(b, s, v));
            if ia != ib { out.push(lerp_at(a, b, s.0, v)); }
            if ib { out.push(b); }
            a = b;
        }
        out.dedup();
        cur = out;
    }
    if cur.len() < 3 { Vec::new() } else { cur }
}

pub fn clip_line(line: &[Pt], r: &Rect) -> Vec<Vec<Pt>> {
    let mut parts = vec![line.to_vec()];
    for s in SIDES {
        let v = side(r, s);
        let mut next = Vec::new();
        for p in parts {
            let mut cur: Vec<Pt> = Vec::new();
            for i in 0..p.len() {
                let b = p[i];
                let ib = within(b, s, v);
                if i > 0 {
                    let a = p[i - 1];
                    if within(a, s, v) != ib { cur.push(lerp_at(a, b, s.0, v)); }
                }
                if ib { cur.push(b); }
                else if !cur.is_empty() { next.push(std::mem::take(&mut cur)); }
            }
            if !cur.is_empty() { next.push(cur); }
        }
        parts = next;
    }
    parts.retain_mut(|p| { p.dedup(); p.len() >= 2 });
    parts
}

/// Douglas-Peucker (yigin tabanli).
pub fn simplify(p: &[Pt], tol: f64) -> Vec<Pt> {
    if p.len() <= 2 || tol <= 0.0 { return p.to_vec(); }
    let mut keep = vec![false; p.len()];
    keep[0] = true;
    keep[p.len() - 1] = true;
    let mut stack = vec![(0usize, p.len() - 1)];
    while let Some((a, b)) = stack.pop() {
        if b <= a + 1 { continue; }
        let (ax, ay) = (p[a].0 as f64, p[a].1 as f64);
        let (dx, dy) = (p[b].0 as f64 - ax, p[b].1 as f64 - ay);
        let len2 = dx * dx + dy * dy;
        let (mut best, mut at) = (tol * tol, 0);
        for i in a + 1..b {
            let (px, py) = (p[i].0 as f64 - ax, p[i].1 as f64 - ay);
            let t = if len2 > 0.0 { ((px * dx + py * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
            let (ex, ey) = (px - t * dx, py - t * dy);
            let d = ex * ex + ey * ey;
            if d > best { best = d; at = i; }
        }
        if at > 0 { keep[at] = true; stack.push((a, at)); stack.push((at, b)); }
    }
    p.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| *p).collect()
}

/// Kapali halkayi, uzak iki noktadan bolerek sadelestirir.
pub fn simplify_ring(p: &[Pt], tol: f64) -> Vec<Pt> {
    if p.len() < 5 { return p.to_vec(); }
    let d = |a: Pt| (a.0 as i64 - p[0].0 as i64).pow(2) as i128 + (a.1 as i64 - p[0].1 as i64).pow(2) as i128;
    let far = (1..p.len()).max_by_key(|&i| d(p[i])).unwrap();
    let mut a = simplify(&p[..=far], tol);
    let mut tail = p[far..].to_vec();
    tail.push(p[0]);
    let b = simplify(&tail, tol);
    a.extend_from_slice(&b[1..b.len() - 1]);
    a
}

pub fn area(p: &[Pt]) -> f64 {
    let Some(&(ox, oy)) = p.first() else { return 0.0 };
    let mut s = 0.0;
    let mut a = p[p.len() - 1];
    for &b in p {
        s += (a.0 as f64 - ox as f64) * (b.1 as f64 - oy as f64) - (b.0 as f64 - ox as f64) * (a.1 as f64 - oy as f64);
        a = b;
    }
    s / 2.0
}

pub fn contains(ring: &[Pt], p: Pt) -> bool {
    let (px, py) = (p.0 as f64, p.1 as f64);
    let mut c = false;
    let mut a = ring[ring.len() - 1];
    for &b in ring {
        let (ax, ay, bx, by) = (a.0 as f64, a.1 as f64, b.0 as f64, b.1 as f64);
        if (ay > py) != (by > py) && px < (bx - ax) * (py - ay) / (by - ay) + ax { c = !c; }
        a = b;
    }
    c
}
