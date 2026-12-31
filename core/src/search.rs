//! Cevrimdisi arama: onek eslesen sozcuk listelerinin kesisimi + onem/uzaklik puani.
use crate::data::{distance, Data};

/// Turkce harfleri sadelestirir, sozcuklere boler, kisaltmalari acar.
pub fn tokens(s: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    for c in s.chars().chain([' ']) {
        let c = match c {
            'ı' | 'İ' | 'I' | 'î' | 'Î' => 'i', 'ş' | 'Ş' => 's', 'ğ' | 'Ğ' => 'g', 'ü' | 'Ü' | 'û' | 'Û' => 'u', 'ö' | 'Ö' => 'o', 'ç' | 'Ç' => 'c', 'â' | 'Â' => 'a',
            '\u{307}' | '\'' | '’' => continue,
            c => c.to_ascii_lowercase(),
        };
        if c.is_alphanumeric() { cur.push(c); continue; }
        if cur.is_empty() { continue; }
        let t = std::mem::take(&mut cur);
        out.push(match t.as_str() {
            "sokagi" | "sk" | "sok" => "sokak".into(), "caddesi" | "cd" | "cad" => "cadde".into(), "bulvari" | "blv" | "bul" | "bulv" => "bulvar".into(),
            "mahallesi" | "mah" | "mh" => "mahalle".into(), "hastanesi" => "hastane".into(), "eczanesi" => "eczane".into(), "universitesi" => "universite".into(), "havalimani" | "havaalani" => "havaliman".into(),
            _ => t,
        });
    }
    out
}

pub struct Hit { pub name: String, pub place: String, pub class: u8, pub pos: (i32, i32), pub meters: f64 }
pub struct Search { d: Data, n: usize, nt: usize, at: [usize; 12] }

impl Search {
    pub fn new(d: Data) -> Search {
        let at = std::array::from_fn(|i| d.u32(12 + i * 4) as usize);
        Search { n: d.u32(0) as usize, nt: d.u32(4) as usize, at, d }
    }
    fn pos(&self, i: usize) -> (i32, i32) { (self.d.i32(self.at[0] + i * 8), self.d.i32(self.at[0] + i * 8 + 4)) }
    fn token(&self, i: usize) -> &str { let (a, b) = (self.d.u32(self.at[4] + i * 4) as usize, self.d.u32(self.at[4] + i * 4 + 4) as usize); std::str::from_utf8(self.d.bytes().get(self.at[5] + a..self.at[5] + b).unwrap_or(&[])).unwrap_or("") }
    fn name(&self, i: usize) -> (&str, &str) {
        let mut c = self.d.cur(self.at[3] + self.d.u32(self.at[2] + i * 4) as usize);
        let name = c.text();
        let place = c.var() as usize;
        (name, self.d.cur(self.at[8] + place).text())
    }
    /// Onekle baslayan tum sozcuklerin kayitlari (bit kumesi).
    fn matching(&self, prefix: &str, whole: bool) -> Vec<u64> {
        let mut set = vec![0u64; self.n / 64 + 1];
        let (mut lo, mut hi) = (0, self.nt);
        while lo < hi { let m = (lo + hi) / 2; if self.token(m) < prefix { lo = m + 1 } else { hi = m } }
        while lo < self.nt && self.token(lo).starts_with(prefix) {
            if !whole || self.token(lo) == prefix {
                let (a, b) = (self.d.u32(self.at[6] + lo * 4) as usize, self.d.u32(self.at[6] + lo * 4 + 4) as usize);
                let mut c = self.d.cur(self.at[7] + a);
                let mut id = 0usize;
                while c.i < self.at[7] + b { id += c.var() as usize; if id < self.n { set[id / 64] |= 1 << (id % 64); } }
            }
            lo += 1;
        }
        set
    }
    fn house(&self, entry: usize, number: &str) -> Option<(i32, i32)> {
        let nh = self.d.u32(8) as usize;
        let key = |i: usize| self.d.u32(self.at[9] + i * 8) as usize;
        let (mut lo, mut hi) = (0, nh);
        while lo < hi { let m = (lo + hi) / 2; if key(m) < entry { lo = m + 1 } else { hi = m } }
        if lo >= nh || key(lo) != entry { return None; }
        let p = self.pos(entry);
        let mut c = self.d.cur(self.at[10] + self.d.u32(self.at[9] + lo * 8 + 4) as usize);
        for _ in 0..c.var() { let s = c.text(); let q = (p.0 + c.zig(), p.1 + c.zig()); if s == number { return Some(q); } }
        None
    }
    pub fn find(&self, query: &str, near: (i32, i32), limit: usize) -> Vec<Hit> {
        let t = tokens(query);
        if t.iter().map(String::len).sum::<usize>() < 2 { return vec![]; }
        let mut hits = self.run(&t, near, limit, None);
        // "Ataturk Caddesi 12": numarayi ayirip sokakta kapi ara.
        if t.len() > 1 {
            if let Some(i) = (1..t.len()).rev().find(|&i| t[i].as_bytes()[0].is_ascii_digit()) {
                let mut rest = t.clone();
                let number = rest.remove(i);
                let mut h = self.run(&rest, near, limit, Some(&number));
                h.append(&mut hits);
                hits = h;
                hits.truncate(limit);
            }
        }
        hits
    }
    fn run(&self, t: &[String], near: (i32, i32), limit: usize, number: Option<&str>) -> Vec<Hit> {
        let mut set: Option<Vec<u64>> = None;
        for (i, w) in t.iter().enumerate() {
            // Son sozcuk yaziliyor olabilir; oncekiler de onekle eslesir ama tek harfliler tam aranir.
            let m = self.matching(w, w.len() < 2 && i + 1 < t.len());
            set = Some(match set { None => m, Some(s) => s.iter().zip(&m).map(|(a, b)| a & b).collect() });
        }
        let mut best: Vec<(f32, usize)> = vec![];
        for (w, bits) in set.unwrap_or_default().into_iter().enumerate() {
            let mut b = bits;
            while b != 0 {
                let id = w * 64 + b.trailing_zeros() as usize;
                b &= b - 1;
                let km = distance(near, self.pos(id)) / 1000.0;
                let score = self.d.u8(self.at[1] + id * 2) as f32 * 0.8 - 20.0 * (1.0 + km as f32).log2();
                best.push((score, id));
            }
        }
        // Metin karsilastirmasi yalnizca en iyi adaylarda yapilir.
        best.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
        best.truncate(if number.is_some() { 400 } else { 250 });
        for b in &mut best {
            let n = tokens(self.name(b.1).0);
            let exact = t.iter().filter(|q| n.contains(q)).count();
            let inside = t.iter().filter(|q| n.iter().any(|w| w.starts_with(q.as_str()))).count();
            b.0 += 25.0 * exact as f32 + 30.0 * inside as f32;
            if n.first().is_some_and(|w| w.starts_with(&t[0])) { b.0 += 20.0; }
            if n.len() == inside { b.0 += 35.0; }
        }
        best.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
        let mut out: Vec<Hit> = vec![];
        for (_, id) in best {
            if out.len() >= limit { break; }
            let (name, place) = self.name(id);
            let mut h = Hit { name: name.into(), place: place.into(), class: self.d.u8(self.at[1] + id * 2 + 1), pos: self.pos(id), meters: 0.0 };
            if let Some(n) = number { let Some(p) = self.house(id, n) else { continue }; h.pos = p; h.name = format!("{name} No: {}", n.to_uppercase()); }
            h.meters = distance(near, h.pos);
            if out.iter().any(|o| o.name == h.name && distance(o.pos, h.pos) < 300.0) { continue; }
            out.push(h);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn turkish_folding() {
        assert_eq!(tokens("İSTİKLAL Cd. No:12/A"), ["istiklal", "cadde", "no", "12", "a"]);
        assert_eq!(tokens("Şişli Işık Sokağı"), ["sisli", "isik", "sokak"]);
    }
}
