//! Kamera: Mercator dunya (0..1) <-> ekran. Egim icin 3x3 homografi kullanir.
#[derive(Clone, Copy)]
pub struct Camera { pub x: f64, pub y: f64, pub zoom: f64, pub bearing: f64, pub tilt: f64, pub w: f64, pub h: f64, pub density: f64,
    /// Merkezin ekrandaki dikey kaymasi (NDC, negatif = asagi)
    pub offset: f64 }

pub fn project(lat: f64, lon: f64) -> (f64, f64) {
    let s = lat.to_radians().sin();
    ((lon + 180.0) / 360.0, 0.5 - ((1.0 + s) / (1.0 - s)).ln() / (4.0 * std::f64::consts::PI))
}
pub fn unproject(x: f64, y: f64) -> (f64, f64) {
    ((std::f64::consts::PI * (1.0 - 2.0 * y)).sinh().atan().to_degrees(), x * 360.0 - 180.0)
}

impl Camera {
    pub fn scale(&self) -> f64 { 512.0 * self.density * self.zoom.exp2() }
    /// Sol ust kosesi (ox, oy), birimi `unit` olan yerel koordinatlari kirpma uzayina tasir (sutun oncelikli).
    pub fn matrix(&self, ox: f64, oy: f64, unit: f64) -> [f64; 9] {
        let s = self.scale();
        let (dx, dy, k) = ((ox - self.x) * s, (oy - self.y) * s, unit * s);
        let (sb, cb) = self.bearing.to_radians().sin_cos();
        let (st, ct) = self.tilt.to_radians().sin_cos();
        let p = st / (1.5 * self.h);
        // satirlar: [x katsayisi, y katsayisi, sabit]
        let rx = [cb * k, sb * k, cb * dx + sb * dy];
        let up = [sb * k, -cb * k, sb * dx - cb * dy];
        let w = [up[0] * p, up[1] * p, up[2] * p + 1.0];
        let (ax, ay) = (2.0 / self.w, 2.0 * ct / self.h);
        let mut m = [0.0; 9];
        for i in 0..3 { m[i * 3] = rx[i] * ax; m[i * 3 + 1] = up[i] * ay + self.offset * w[i]; m[i * 3 + 2] = w[i]; }
        m
    }
    /// Dunya -> ekran pikseli; kameranin arkasindaysa None.
    pub fn to_screen(&self, x: f64, y: f64) -> Option<(f64, f64)> { apply(&self.matrix(x, y, 0.0), 0.0, 0.0, self.w, self.h) }
    pub fn to_world(&self, sx: f64, sy: f64) -> (f64, f64) {
        let (st, ct) = self.tilt.to_radians().sin_cos();
        let nx = sx / self.w * 2.0 - 1.0;
        let ny = 1.0 - sy / self.h * 2.0 - self.offset;
        let p = st / (1.5 * self.h);
        let up = ny / (2.0 * ct / self.h - ny * p).max(1e-9);
        let rx = nx * (1.0 + up * p) * self.w / 2.0;
        let (sb, cb) = self.bearing.to_radians().sin_cos();
        let s = self.scale();
        (self.x + (rx * cb + up * sb) / s, self.y + (rx * sb - up * cb) / s)
    }
    /// Ekrani kaplayan karolar, merkeze yakin olan once.
    pub fn tiles(&self, level: u32) -> Vec<(u32, u32)> {
        let n = (1u64 << level) as f64;
        let q: Vec<(f64, f64)> = [(0.0, 0.0), (self.w, 0.0), (self.w, self.h), (0.0, self.h)].iter().map(|c| { let p = self.to_world(c.0, c.1); (p.0 * n, p.1 * n) }).collect();
        let (mut a, mut b) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
        for p in &q { a = (a.0.min(p.0), a.1.min(p.1)); b = (b.0.max(p.0), b.1.max(p.1)); }
        let m = n - 1.0;
        let (x0, x1, y0, y1) = (a.0.clamp(0.0, m) as u32, b.0.clamp(0.0, m) as u32, a.1.clamp(0.0, m) as u32, b.1.clamp(0.0, m) as u32);
        let mut v = Vec::new();
        for y in y0..=y1.min(y0 + 40) { for x in x0..=x1.min(x0 + 40) {
            // Ayirici eksen: karo, dortgenin bir kenarinin tamamen disinda mi?
            let out = (0..4).any(|i| {
                let (p, r) = (q[i], q[(i + 1) % 4]);
                [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].iter().all(|c| (r.0 - p.0) * (y as f64 + c.1 - p.1) - (r.1 - p.1) * (x as f64 + c.0 - p.0) < 0.0)
            });
            if !out { v.push((x, y)); }
        } }
        let c = (self.x * n - 0.5, self.y * n - 0.5);
        let d = |t: &(u32, u32)| (t.0 as f64 - c.0).powi(2) + (t.1 as f64 - c.1).powi(2);
        v.sort_by(|a, b| d(a).total_cmp(&d(b)));
        v.truncate(48);
        v
    }
}
pub fn apply(m: &[f64; 9], x: f64, y: f64, w: f64, h: f64) -> Option<(f64, f64)> {
    let k = m[2] * x + m[5] * y + m[8];
    if k < 0.05 { return None; }
    Some((((m[0] * x + m[3] * y + m[6]) / k + 1.0) * w / 2.0, (1.0 - (m[1] * x + m[4] * y + m[7]) / k) * h / 2.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cam() -> Camera { let (x, y) = project(39.93, 32.86); Camera { x, y, zoom: 15.0, bearing: 37.0, tilt: 45.0, w: 1024.0, h: 600.0, density: 1.0, offset: -0.4 } }
    #[test]
    fn screen_world_roundtrip() {
        for p in [(0.0, 0.0), (512.0, 420.0), (1024.0, 600.0), (900.0, 10.0)] {
            let w = cam().to_world(p.0, p.1);
            let s = cam().to_screen(w.0, w.1).unwrap();
            assert!((s.0 - p.0).abs() < 0.01 && (s.1 - p.1).abs() < 0.01, "{p:?} {s:?}");
        }
    }
    #[test]
    fn heading_points_up() {
        let c = Camera { bearing: 90.0, tilt: 0.0, offset: 0.0, ..cam() };
        let s = c.to_screen(c.x + 1e-6, c.y).unwrap(); // dogudaki nokta yukarida olmali
        assert!(s.1 < 300.0 && (s.0 - 512.0).abs() < 0.01);
    }
    #[test]
    fn center_tile_is_visible() {
        let c = cam();
        let t = c.tiles(14);
        let n = (1u64 << 14) as f64;
        assert!(t.contains(&((c.x * n) as u32, (c.y * n) as u32)) && t.len() < 48, "{}", t.len());
    }
    #[test]
    fn latlon_roundtrip() { let p = project(41.0, 29.0); let q = unproject(p.0, p.1); assert!((q.0 - 41.0).abs() < 1e-9 && (q.1 - 29.0).abs() < 1e-9); }
}
