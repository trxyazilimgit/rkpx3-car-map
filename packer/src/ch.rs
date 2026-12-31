//! Contraction hierarchies: onemsiz kavsaklari sirayla kaldirip kestirme ekler.
use std::{cmp::Reverse, collections::BinaryHeap};

#[derive(Clone, Copy)]
pub struct Arc { pub to: u32, pub w: u32, /** kestirmede orta dugum, degilse yol kimligi */ pub data: u32, pub short: bool }
pub struct Ch { /** dugum -> sira (0 = en onemli) */ pub rank: Vec<u32>, /** kaldirildigi andaki (cikan, giren) baglar */ pub up: Vec<(Vec<Arc>, Vec<Arc>)> }

struct Work { dist: Vec<u32>, touched: Vec<u32>, heap: BinaryHeap<Reverse<(u32, u32)>> }

fn put(l: &mut Vec<Arc>, a: Arc) {
    match l.iter_mut().find(|x| x.to == a.to) { Some(x) => if a.w < x.w { *x = a }, None => l.push(a) }
}

impl Work {
    /// `skip` olmadan `from` cevresindeki kisa yollar.
    fn witness(&mut self, out: &[Vec<Arc>], from: u32, skip: u32, limit: u32, cap: usize) {
        for t in self.touched.drain(..) { self.dist[t as usize] = u32::MAX; }
        self.heap.clear();
        self.dist[from as usize] = 0;
        self.touched.push(from);
        self.heap.push(Reverse((0, from)));
        let mut n = 0;
        while let Some(Reverse((d, v))) = self.heap.pop() {
            if d > self.dist[v as usize] { continue; }
            n += 1;
            if d > limit || n > cap { break; }
            for a in &out[v as usize] {
                let nd = d.saturating_add(a.w);
                let e = &mut self.dist[a.to as usize];
                if a.to != skip && nd <= limit && nd < *e {
                    if *e == u32::MAX { self.touched.push(a.to); }
                    *e = nd;
                    self.heap.push(Reverse((nd, a.to)));
                }
            }
        }
    }
    fn shortcuts(&mut self, out: &[Vec<Arc>], inn: &[Vec<Arc>], v: u32, cap: usize, add: &mut Vec<(u32, u32, u32)>) {
        add.clear();
        let far = out[v as usize].iter().map(|a| a.w).max().unwrap_or(0);
        for i in &inn[v as usize] {
            if out[v as usize].iter().all(|o| o.to == i.to) { continue; }
            self.witness(out, i.to, v, i.w.saturating_add(far), cap);
            for o in &out[v as usize] {
                let w = i.w.saturating_add(o.w);
                if o.to != i.to && self.dist[o.to as usize] > w { add.push((i.to, o.to, w)); }
            }
        }
    }
}

pub fn build(n: usize, arcs: &[(u32, u32, u32, u32)]) -> Ch {
    let (mut out, mut inn) = (vec![Vec::new(); n], vec![Vec::new(); n]);
    for &(a, b, w, id) in arcs.iter().filter(|a| a.0 != a.1) {
        put(&mut out[a as usize], Arc { to: b, w, data: id, short: false });
        put(&mut inn[b as usize], Arc { to: a, w, data: id, short: false });
    }
    let mut work = Work { dist: vec![u32::MAX; n], touched: vec![], heap: BinaryHeap::new() };
    let mut depth = vec![0u32; n];
    let mut add = vec![];
    let mut score = |work: &mut Work, out: &[Vec<Arc>], inn: &[Vec<Arc>], depth: &[u32], v: u32| {
        work.shortcuts(out, inn, v, 40, &mut add);
        let deg = out[v as usize].len() + inn[v as usize].len();
        // Az kestirme ekleyen ve duzgun dagilan dugum once.
        (add.len() as i64 * 1000 / deg.max(1) as i64) * 2 + (add.len() as i64 - deg as i64) * 60 + depth[v as usize] as i64 * 120
    };
    let mut heap: BinaryHeap<Reverse<(i64, u32)>> = (0..n as u32).map(|v| Reverse((score(&mut work, &out, &inn, &depth, v), v))).collect();
    let mut order = 0;
    let mut rank = vec![0; n];
    let mut up: Vec<(Vec<Arc>, Vec<Arc>)> = vec![Default::default(); n];
    let mut list = vec![];
    while let Some(Reverse((_, v))) = heap.pop() {
        let s = score(&mut work, &out, &inn, &depth, v);
        if heap.peek().is_some_and(|t| s > t.0 .0) { heap.push(Reverse((s, v))); continue; }
        work.shortcuts(&out, &inn, v, 400, &mut list);
        for &(a, b, w) in &list {
            put(&mut out[a as usize], Arc { to: b, w, data: v, short: true });
            put(&mut inn[b as usize], Arc { to: a, w, data: v, short: true });
        }
        let (o, i) = (std::mem::take(&mut out[v as usize]), std::mem::take(&mut inn[v as usize]));
        for a in &o { inn[a.to as usize].retain(|x| x.to != v); depth[a.to as usize] = depth[a.to as usize].max(depth[v as usize] + 1); }
        for a in &i { out[a.to as usize].retain(|x| x.to != v); depth[a.to as usize] = depth[a.to as usize].max(depth[v as usize] + 1); }
        up[v as usize] = (o, i);
        rank[v as usize] = (n - 1 - order) as u32;
        order += 1;
    }
    Ch { rank, up }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Rastgele aglarda CH sonucu duz Dijkstra ile ayni olmali; kestirmeler gercek yollara acilmali.
    #[test]
    fn matches_dijkstra() {
        let mut seed = 12345u64;
        let mut rnd = |n: u64| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed % n };
        for round in 0..30 {
            let n = 60 + rnd(200) as usize;
            let mut arcs = vec![];
            for v in 0..n as u32 { for _ in 0..1 + rnd(3) {
                // Yol agi gibi: cogunlukla yakin komsular, bazisi tek yon
                let reach = if rnd(6) == 0 { n as u64 - 1 } else { 9 };
                let to = (v as u64 + 1 + rnd(reach)) as u32 % n as u32;
                let w = 1 + rnd(100) as u32;
                arcs.push((v, to, w, arcs.len() as u32));
                if rnd(3) > 0 { arcs.push((to, v, w, arcs.len() as u32)); }
            } }
            let c = build(n, &arcs);
            let dijkstra = |s: usize, next: &dyn Fn(usize) -> Vec<(u32, u32)>| {
                let mut d = vec![u32::MAX; n]; d[s] = 0;
                let mut h = BinaryHeap::from([Reverse((0u32, s as u32))]);
                while let Some(Reverse((x, v))) = h.pop() { if x > d[v as usize] { continue; } for (t, w) in next(v as usize) { if x + w < d[t as usize] { d[t as usize] = x + w; h.push(Reverse((x + w, t))); } } }
                d
            };
            for (v, (o, i)) in c.up.iter().enumerate() { for a in o.iter().chain(i) { assert!(c.rank[a.to as usize] < c.rank[v]); } }
            for _ in 0..40 {
                let (s, t) = (rnd(n as u64) as usize, rnd(n as u64) as usize);
                let real = dijkstra(s, &|v| arcs.iter().filter(|a| a.0 as usize == v).map(|a| (a.1, a.2)).collect())[t];
                let f = dijkstra(s, &|v| c.up[v].0.iter().map(|a| (a.to, a.w)).collect());
                let b = dijkstra(t, &|v| c.up[v].1.iter().map(|a| (a.to, a.w)).collect());
                let got = f.iter().zip(&b).map(|(a, b)| a.saturating_add(*b)).min().unwrap();
                assert_eq!(real, got, "tur {round}: {s}->{t}");
            }
        }
    }
}
