//! Rota cizgisi: yakinliga gore onceden sadelestirilmis katmanlar, yalnizca gorunen parca cizilir.
use crate::route::{Pt, Route};

pub struct Line { lods: Vec<(f64, Vec<(Pt, f64)>)> }
const W: f64 = 2147483648.0;

fn simplify(p: &[(Pt, f64)], tol: f64) -> Vec<(Pt, f64)> {
    if p.len() < 3 { return p.to_vec(); }
    let mut keep = vec![false; p.len()];
    (keep[0], keep[p.len() - 1]) = (true, true);
    let mut stack = vec![(0, p.len() - 1)];
    while let Some((a, b)) = stack.pop() {
        let (ax, ay) = (p[a].0 .0 as f64, p[a].0 .1 as f64);
        let (dx, dy) = (p[b].0 .0 as f64 - ax, p[b].0 .1 as f64 - ay);
        let l = dx * dx + dy * dy;
        let (mut best, mut at) = (tol * tol, 0);
        for i in a + 1..b {
            let (px, py) = (p[i].0 .0 as f64 - ax, p[i].0 .1 as f64 - ay);
            let t = if l > 0.0 { ((px * dx + py * dy) / l).clamp(0.0, 1.0) } else { 0.0 };
            let d = (px - t * dx).powi(2) + (py - t * dy).powi(2);
            if d > best { (best, at) = (d, i); }
        }
        if at > 0 { keep[at] = true; stack.extend([(a, at), (at, b)]); }
    }
    p.iter().zip(keep).filter(|x| x.1).map(|x| *x.0).collect()
}

impl Line {
    pub fn new(r: &Route) -> Line {
        let full: Vec<(Pt, f64)> = r.pts.iter().copied().zip(r.dist.iter().copied()).collect();
        // Her katman o yakinlikta ~1 piksel hata payi tasir.
        let mut lods = vec![(99.0, full)];
        for z in [14.0, 11.0, 8.0f64] { let p = simplify(&lods.last().unwrap().1, W / (512.0 * (z + 1.0).exp2())); lods.push((z, p)); }
        Line { lods }
    }
    /// Kamera merkezine gore piksel cinsinden ucgenler: x, y, nx, ny
    pub fn mesh(&self, zoom: f64, center: (f64, f64), scale: f64, radius: f64, from: f64, start: Option<Pt>, out: &mut Vec<[f32; 4]>) {
        let p = &self.lods.iter().rev().find(|l| zoom <= l.0).unwrap_or(&self.lods[0]).1;
        let to = |q: Pt| ((q.0 as f64 / W - center.0) * scale, (q.1 as f64 / W - center.1) * scale);
        let first = p.partition_point(|x| x.1 <= from);
        let mut run: Vec<(f64, f64)> = start.map(to).into_iter().collect();
        let mut prev = run.first().copied();
        for x in &p[first..] {
            let q = to(x.0);
            if let Some(a) = prev {
                let seen = a.0.min(q.0) < radius && a.0.max(q.0) > -radius && a.1.min(q.1) < radius && a.1.max(q.1) > -radius;
                if seen { if run.is_empty() { run.push(a); } run.push(q); } else if !run.is_empty() { strip(&run, out); run.clear(); }
            } else { run.push(q); }
            prev = Some(q);
        }
        strip(&run, out);
    }
}

fn strip(p: &[(f64, f64)], out: &mut Vec<[f32; 4]>) {
    let mut q: Vec<(f64, f64)> = Vec::with_capacity(p.len());
    for &a in p { if q.last().map_or(true, |b: &(f64, f64)| (a.0 - b.0).hypot(a.1 - b.1) > 0.5) { q.push(a); } }
    let dir = |a: (f64, f64), b: (f64, f64)| { let l = (b.0 - a.0).hypot(b.1 - a.1); ((b.0 - a.0) / l, (b.1 - a.1) / l) };
    let mut left: Option<[[f32; 4]; 2]> = None;
    for i in 0..q.len().saturating_sub(1) {
        let d = dir(q[i], q[i + 1]);
        let v = |at: (f64, f64), n: (f64, f64)| [[at.0 as f32, at.1 as f32, n.0 as f32, n.1 as f32], [at.0 as f32, at.1 as f32, -n.0 as f32, -n.1 as f32]];
        let cap = |s: f64| [[q[i + (s > 0.0) as usize].0 as f32, q[i + (s > 0.0) as usize].1 as f32, (-d.1 + d.0 * s) as f32, (d.0 + d.1 * s) as f32],
            [q[i + (s > 0.0) as usize].0 as f32, q[i + (s > 0.0) as usize].1 as f32, (d.1 + d.0 * s) as f32, (-d.0 + d.1 * s) as f32]];
        let a = left.take().unwrap_or_else(|| cap(-0.7));
        let mut b = cap(0.7);
        if i + 2 < q.len() {
            let e = dir(q[i + 1], q[i + 2]);
            let dot = d.0 * e.0 + d.1 * e.1;
            if dot > -0.2 { let k = 1.0 / (1.0 + dot); b = v(q[i + 1], ((-d.1 - e.1) * k, (d.0 + e.0) * k)); left = Some(b); }
        }
        out.extend([a[0], a[1], b[0], a[1], b[1], b[0]]);
    }
}
