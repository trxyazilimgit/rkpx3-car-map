//! Glif atlasi ve etiket/ikon dortgenleri. Atlas: L = dolgu, A = dolgu + hale.
use crate::gl;
use fontdue::{Font, FontSettings};
use std::{collections::HashMap, ffi::c_void};

const SIZE: usize = 1024;
/// Ozel sekil: dolu daire
pub const DISC: char = '\u{1}';

#[derive(Clone, Copy)]
pub struct Glyph { pub u: f32, pub v: f32, pub uw: f32, pub vh: f32, pub x: f32, pub y: f32, pub w: f32, pub h: f32, pub adv: f32 }

#[repr(C)]
#[derive(Clone, Copy)]
pub struct TextVertex { pub x: f32, pub y: f32, pub u: f32, pub v: f32, pub color: [u8; 4], pub halo: [u8; 4] }

pub struct Text {
    font: Font, icons: Font, tex: u32,
    glyphs: HashMap<(char, u16), Glyph>,
    x: usize, y: usize, row: usize, halo: usize,
    pub out: Vec<TextVertex>,
}

pub fn rgba(c: u32, a: f32) -> [u8; 4] { [(c >> 16) as u8, (c >> 8) as u8, c as u8, (a.clamp(0.0, 1.0) * 255.0) as u8] }

impl Text {
    pub fn new() -> Text {
        let f = |b: &[u8]| Font::from_bytes(b, FontSettings::default()).expect("gomulu font");
        Text { font: f(include_bytes!("../assets/Roboto-Medium.ttf")), icons: f(include_bytes!("../assets/icons.ttf")),
            tex: 0, glyphs: HashMap::new(), x: 0, y: 0, row: 0, halo: 2, out: Vec::new() }
    }
    /// Yeni GL baglaminda cagrilir.
    pub unsafe fn reset(&mut self, density: f32) {
        self.halo = (1.6 * density).round().clamp(1.0, 5.0) as usize;
        gl::glGenTextures(1, &mut self.tex);
        gl::glBindTexture(gl::TEXTURE_2D, self.tex);
        for (k, v) in [(gl::TEXTURE_MIN_FILTER, gl::LINEAR), (gl::TEXTURE_MAG_FILTER, gl::LINEAR), (gl::TEXTURE_WRAP_S, gl::CLAMP_TO_EDGE), (gl::TEXTURE_WRAP_T, gl::CLAMP_TO_EDGE)] {
            gl::glTexParameteri(gl::TEXTURE_2D, k, v);
        }
        gl::glPixelStorei(gl::UNPACK_ALIGNMENT, 1);
        self.clear();
    }
    unsafe fn clear(&mut self) {
        self.glyphs.clear();
        (self.x, self.y, self.row) = (0, 0, 0);
        let zero = vec![0u8; SIZE * SIZE * 2];
        gl::glTexImage2D(gl::TEXTURE_2D, 0, gl::LUMINANCE_ALPHA as i32, SIZE as i32, SIZE as i32, 0, gl::LUMINANCE_ALPHA, gl::UNSIGNED_BYTE, zero.as_ptr().cast());
    }
    /// Kare basinda: atlas dolmak uzereyse bosalt (kare ortasinda bosaltmak UV'leri bozar).
    pub unsafe fn begin(&mut self) {
        self.out.clear();
        gl::glBindTexture(gl::TEXTURE_2D, self.tex);
        if self.y > SIZE * 3 / 4 { self.clear(); }
    }
    pub fn glyph(&mut self, c: char, px: u16) -> Glyph {
        if let Some(g) = self.glyphs.get(&(c, px)) { return *g; }
        let (w, h, bmp, ox, oy, adv) = if c == DISC {
            let n = px as usize;
            let r = n as f32 / 2.0;
            let b = (0..n * n).map(|i| {
                let (dx, dy) = ((i % n) as f32 + 0.5 - r, (i / n) as f32 + 0.5 - r);
                ((r - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0) * 255.0) as u8
            }).collect();
            (n, n, b, -r, -r, px as f32)
        } else {
            let icon = ('\u{e000}'..='\u{f8ff}').contains(&c);
            let f = if icon { &self.icons } else { &self.font };
            let (m, b) = f.rasterize(c, px as f32);
            // Ikonlar merkezden, harfler taban cizgisinden yerlesir.
            if icon { (m.width, m.height, b, -(m.width as f32) / 2.0, -(m.height as f32) / 2.0, m.advance_width) }
            else { (m.width, m.height, b, m.xmin as f32, -(m.height as f32) - m.ymin as f32, m.advance_width) }
        };
        let r = self.halo;
        let (tw, th) = (w + 2 * r + 2, h + 2 * r + 2);
        if self.x + tw > SIZE { self.x = 0; self.y += self.row; self.row = 0; }
        if w == 0 || self.y + th > SIZE {
            let g = Glyph { u: 0.0, v: 0.0, uw: 0.0, vh: 0.0, x: 0.0, y: 0.0, w: 0.0, h: 0.0, adv };
            if w == 0 { self.glyphs.insert((c, px), g); }
            return g;
        }
        let mut t = vec![0u8; tw * th * 2];
        let o = r + 1;
        let at = |x: i32, y: i32| if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 { 0 } else { bmp[y as usize * w + x as usize] };
        let ri = r as i32;
        for y in 0..th { for x in 0..tw {
            let (gx, gy) = (x as i32 - o as i32, y as i32 - o as i32);
            let l = at(gx, gy);
            let mut a = l as u32;
            if c != DISC {
                for dy in -ri..=ri { for dx in -ri..=ri {
                    let d = ((dx * dx + dy * dy) as f32).sqrt();
                    let k = (r as f32 + 0.5 - d).clamp(0.0, 1.0);
                    if k > 0.0 { a = a.max((at(gx + dx, gy + dy) as f32 * k) as u32); }
                } }
            }
            t[(y * tw + x) * 2] = if c == DISC { 255 } else { l };
            t[(y * tw + x) * 2 + 1] = a as u8;
        } }
        unsafe { gl::glTexSubImage2D(gl::TEXTURE_2D, 0, self.x as i32, self.y as i32, tw as i32, th as i32, gl::LUMINANCE_ALPHA, gl::UNSIGNED_BYTE, t.as_ptr().cast::<c_void>()); }
        let s = SIZE as f32;
        let g = Glyph { u: self.x as f32 / s, v: self.y as f32 / s, uw: tw as f32 / s, vh: th as f32 / s,
            x: ox - o as f32, y: oy - o as f32, w: tw as f32, h: th as f32, adv };
        self.x += tw;
        self.row = self.row.max(th);
        self.glyphs.insert((c, px), g);
        g
    }
    pub fn measure(&mut self, s: &str, px: u16) -> f32 { s.chars().map(|c| self.glyph(c, px).adv).sum() }
    fn quad(&mut self, g: Glyph, p: [(f32, f32); 4], color: [u8; 4], halo: [u8; 4]) {
        if g.w == 0.0 { return; }
        let uv = [(g.u, g.v), (g.u + g.uw, g.v), (g.u + g.uw, g.v + g.vh), (g.u, g.v + g.vh)];
        for i in [0, 1, 2, 0, 2, 3] { self.out.push(TextVertex { x: p[i].0, y: p[i].1, u: uv[i].0, v: uv[i].1, color, halo }); }
    }
    /// Taban cizgisi (x, y) olan duz yazi.
    pub fn put(&mut self, s: &str, px: u16, x: f32, y: f32, color: [u8; 4], halo: [u8; 4]) {
        let (mut x, y) = (x.round(), y.round());
        for c in s.chars() {
            let g = self.glyph(c, px);
            let (l, t) = (x + g.x, y + g.y);
            self.quad(g, [(l, t), (l + g.w, t), (l + g.w, t + g.h), (l, t + g.h)], color, halo);
            x += g.adv;
        }
    }
    /// Tek glif; merkezi (x, y), `dir` yonunde dondurulmus. `mid`: harfi satir ortasina hizala.
    pub fn put_rotated(&mut self, c: char, px: u16, x: f32, y: f32, dir: (f32, f32), mid: f32, color: [u8; 4], halo: [u8; 4]) {
        let g = self.glyph(c, px);
        let f = |a: f32, b: f32| (x + a * dir.0 - b * dir.1, y + a * dir.1 + b * dir.0);
        let (l, t) = (g.x - if mid > 0.0 { g.adv / 2.0 } else { 0.0 }, g.y + mid);
        self.quad(g, [f(l, t), f(l + g.w, t), f(l + g.w, t + g.h), f(l, t + g.h)], color, halo);
    }
    /// Kose noktalari verilmis glif (haritaya yatik sekiller icin).
    pub fn put_quad(&mut self, c: char, px: u16, p: [(f32, f32); 4], color: [u8; 4], halo: [u8; 4]) { let g = self.glyph(c, px); self.quad(g, p, color, halo); }
    pub fn pill(&mut self, x: f32, y: f32, w: f32, h: f32, color: [u8; 4]) {
        let px = h.round().max(4.0) as u16;
        let g = self.glyph(DISC, px);
        let (t, b, r) = (y - g.h / 2.0, y + g.h / 2.0, g.w / 2.0);
        let (l, e) = (x - w / 2.0, x + w / 2.0);
        let half = |u: f32| Glyph { u: g.u + u * g.uw, uw: g.uw / 2.0, ..g };
        let mid = Glyph { u: g.u + g.uw * 0.5, uw: 0.0, ..g };
        let c = h / 2.0;
        self.quad(half(0.0), [(l + c - r, t), (l + c, t), (l + c, b), (l + c - r, b)], color, color);
        self.quad(mid, [(l + c, t), (e - c, t), (e - c, b), (l + c, b)], color, color);
        self.quad(half(0.5), [(e - c, t), (e - c + r, t), (e - c + r, b), (e - c, b)], color, color);
    }
}
