//! Cevrimdisi rota: CH sorgusu, alternatifler ve yol tarifi.
use crate::data::{distance, meters_per_unit, Data};
use std::{cmp::Reverse, collections::{BinaryHeap, HashMap, HashSet}};

pub type Pt = (i32, i32);
const FWD: u8 = 1; const BWD: u8 = 2; const TOLL: u8 = 4; const TUNNEL: u8 = 8; const ROUND: u8 = 16; const LINK: u8 = 32; const FERRY: u8 = 64;

/// Noktalar boyunca ~20 m ilerideki yon; 256 = tam tur, 0 kuzey, saat yonu.
pub fn bearing_at(p: impl Iterator<Item = Pt>) -> u8 {
    let mut p = p.peekable();
    let Some(s) = p.next() else { return 0 };
    let mut last = s;
    for q in p { last = q; if distance(s, q) > 20.0 { break; } }
    ((((last.0 - s.0) as f64).atan2((s.1 - last.1) as f64) / std::f64::consts::TAU * 256.0).round() as i32 & 255) as u8
}
/// Yon farki, derece: sag +, sol -
fn turn(from: u8, to: u8) -> f64 { (to.wrapping_sub(from) as i8) as f64 * 360.0 / 256.0 }

struct Arm { bearing: u8, info: u8 }
impl Arm { fn out(&self) -> bool { self.info & 16 != 0 } fn round(&self) -> bool { self.info & 32 != 0 } fn link(&self) -> bool { self.info & 64 != 0 } fn class(&self) -> u8 { self.info & 15 } }
struct Edge { flags: u8, class: u8, limit: u8, speed: u8, name: u32, num: u32, len: f64, heads: [u32; 2], tails: [Vec<u32>; 2], arms: [Vec<Arm>; 2], pts: Vec<Pt> }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Right, Left, SlightRight, SlightLeft, SharpRight, SharpLeft, UTurn, KeepRight, KeepLeft, Exit, ExitLeft, Merge, Motorway, Ferry, Round(u8), Arrive, ArriveRight, ArriveLeft }
impl Kind {
    /// Ses dosyasi adi (m_, s_, a_ onekleriyle)
    pub fn clip(self) -> String {
        match self {
            Kind::Right => "sag", Kind::Left => "sol", Kind::SlightRight => "hafif_sag", Kind::SlightLeft => "hafif_sol", Kind::SharpRight => "keskin_sag", Kind::SharpLeft => "keskin_sol",
            Kind::UTurn => "u", Kind::KeepRight => "sagda_kal", Kind::KeepLeft => "solda_kal", Kind::Exit => "cikis", Kind::ExitLeft => "cikis_sol", Kind::Merge => "katil", Kind::Motorway => "otoyol",
            Kind::Ferry => "feribot", Kind::Round(n) => return format!("donel_{}", n.clamp(1, 8)), Kind::Arrive | Kind::ArriveRight | Kind::ArriveLeft => "hedef",
        }.into()
    }
}
#[derive(Clone, Debug)]
pub struct Step { pub at: f64, pub kind: Kind, pub road: String }
#[derive(Clone)]
pub struct Span { pub at: f64, pub limit: u8, pub speed: u8, pub flags: u8, pub name: String }
#[derive(Clone, Default)]
pub struct Route { pub pts: Vec<Pt>, pub dist: Vec<f64>, pub meters: f64, pub seconds: f64, pub steps: Vec<Step>, pub spans: Vec<Span>, pub cams: Vec<(f64, u32)>, pub toll: bool, pub ferry: bool, pub(crate) arcs: Vec<u32> }

#[derive(Clone, Copy)]
struct Snap { edge: u32, along: f64, off: f64, pos: Pt, bearing: u8 }
/// Uc ayri esleme: 32-bit cihazda tek parca 650 MB adres alani bulunmayabilir.
pub struct Router { d: Data, m: [Data; 2], n: u32, nc: usize, ncam: usize, at: [usize; 12] }

type Seen = HashMap<u32, (u32, u32, u32, bool)>; // dugum -> (maliyet, onceki, veri, kestirme)
const NONE: u32 = u32::MAX;

impl Router {
    pub fn open(path: &str) -> std::io::Result<Router> {
        let (f, at, len) = crate::data::locate(path, 1)?.ok_or(std::io::ErrorKind::InvalidData)?;
        let head = Data::map(&f, at, 64)?;
        let o: [usize; 12] = std::array::from_fn(|i| head.u32(16 + i * 4) as usize);
        let part = |a: usize, b: usize| Data::map(&f, at + a as u64, (b - a) as u64);
        let (d, m) = (part(0, o[6])?, [part(o[6], o[9])?, part(o[9], len as usize)?]);
        Ok(Router { n: d.u32(0), nc: d.u32(8) as usize, ncam: d.u32(12) as usize, at: std::array::from_fn(|i| o[i] - if i < 6 { 0 } else if i < 9 { o[6] } else { o[9] }), d, m })
    }
    fn text(&self, at: u32) -> &str { self.d.cur(self.at[2] + at as usize).text() }
    fn edge(&self, i: u32) -> Edge {
        let mut c = self.d.cur(self.at[1] + self.d.u32(self.at[0] + i as usize * 4) as usize);
        let (flags, class, limit, speed) = (c.u8(), c.u8(), c.u8(), c.u8());
        let (name, num, len) = (c.var(), c.var(), c.var() as f64 / 10.0);
        let base = c.var() as i32;
        let mut heads = [NONE; 2];
        let mut tails = [vec![], vec![]];
        for (k, f) in [FWD, BWD].into_iter().enumerate() { if flags & f != 0 { heads[k] = (base + c.zig()) as u32; tails[k] = (0..c.var().min(64)).map(|_| (base + c.zig()) as u32).collect(); } }
        let arms = std::array::from_fn(|_| (0..c.u8().min(12)).map(|_| Arm { bearing: c.u8(), info: c.u8() }).collect());
        let (mut x, mut y) = (0, 0);
        let pts = (0..c.var().min(100_000)).map(|_| { x += c.zig(); y += c.zig(); (x << 3, y << 3) }).collect();
        Edge { flags, class, limit, speed: speed.max(5), name, num, len, heads, tails, arms, pts }
    }
    fn rank(&self, m: usize, node: u32) -> u32 { self.m[m].u32(self.at[6 + m * 3] + node as usize * 4) }

    /// Konuma yakin yollar, en yakin once.
    fn snap(&self, p: Pt, radius: f64) -> Vec<Snap> {
        let r = (radius / meters_per_unit(p.1)) as i32;
        let mut seen = HashSet::new();
        let mut out = vec![];
        for x in (p.0 - r) >> 16..=(p.0 + r) >> 16 { for y in (p.1 - r) >> 16..=(p.1 + r) >> 16 {
            let k = (x << 16 | y) as u32;
            let (mut lo, mut hi) = (0, self.nc);
            while lo < hi { let m = (lo + hi) / 2; if self.d.u32(self.at[3] + m * 8) < k { lo = m + 1 } else { hi = m } }
            if lo >= self.nc || self.d.u32(self.at[3] + lo * 8) != k { continue; }
            let mut c = self.d.cur(self.at[4] + self.d.u32(self.at[3] + lo * 8 + 4) as usize);
            let mut id = 0;
            for _ in 0..c.var() {
                id += c.var();
                if !seen.insert(id) { continue; }
                let e = self.edge(id);
                if e.flags & FERRY != 0 { continue; }
                if let Some(mut s) = project(&e.pts, p, 0, e.pts.len()) { if s.off <= radius { s.edge = id; out.push(s); } }
            }
        } }
        out.sort_by(|a, b| a.off.total_cmp(&b.off));
        out
    }
    /// wide: en yakin yol aga bagli degilse (kapali site, ada) cevredeki digerleri de denenir.
    fn near(&self, p: Pt, wide: bool) -> Vec<Snap> {
        if wide {
            let r = self.near(p, false).first().map_or(0.0, |s| s.off) + 400.0;
            let mut v = self.snap(p, r);
            v.truncate(150);
            return v;
        }
        for r in [60.0, 250.0, 1000.0, 4000.0, 15000.0] {
            let mut v = self.snap(p, r);
            if let Some(best) = v.first().map(|s| s.off) { v.retain(|s| s.off <= best + 12.0); v.truncate(4); return v; }
        }
        vec![]
    }
    /// Birim 1/50 sn (paketleyiciyle ayni)
    fn cost(e: &Edge, meters: f64, m: usize) -> f64 { meters / (e.speed as f64 / 3.6) * 50.0 * if m == 1 && e.flags & TOLL != 0 { 12.0 } else { 1.0 } }

    fn search(&self, m: usize, src: &[(u32, u32, u32)], dst: &[(u32, u32, u32)], slack: f64) -> (Seen, Seen, Vec<(u32, u32)>) {
        let mut seen: [Seen; 2] = Default::default();
        let mut heap: [BinaryHeap<Reverse<(u32, u32)>>; 2] = Default::default();
        for (k, l) in [src, dst].into_iter().enumerate() { for &(v, c, i) in l {
            let e = seen[k].entry(v).or_insert((NONE, NONE, 0, false));
            if c < e.0 { *e = (c, NONE, i, false); heap[k].push(Reverse((c, v))); }
        } }
        let mut best = NONE;
        let mut meet = vec![];
        let (off, blob) = (self.at[7 + m * 3], self.at[8 + m * 3]);
        loop {
            let top = |h: &BinaryHeap<Reverse<(u32, u32)>>| h.peek().map_or(NONE, |t| t.0 .0);
            let k = (top(&heap[1]) < top(&heap[0])) as usize;
            let Some(Reverse((c, v))) = heap[k].pop() else { break };
            if c as f64 > best as f64 * slack { break; }
            if c > seen[k][&v].0 { continue; }
            if let Some(o) = seen[1 - k].get(&v) { let t = c.saturating_add(o.0); best = best.min(t); meet.push((t, v)); }
            let mut a = self.m[m].cur(blob + self.m[m].u32(off + v as usize * 4) as usize);
            for _ in 0..a.var() {
                let f = a.u8();
                let (to, w, data) = (v.wrapping_sub(a.var()), a.var(), a.var());
                if f & (1 << k) == 0 { continue; }
                let nc = c.saturating_add(w);
                let e = seen[k].entry(to).or_insert((NONE, NONE, 0, false));
                if nc < e.0 { *e = (nc, v, if f & 4 != 0 { v + data } else { data }, f & 4 != 0); heap[k].push(Reverse((nc, to))); }
            }
        }
        // Son durumdaki maliyetler: bulusma aninda diger taraf henuz iyilesmemis olabilir.
        for x in &mut meet { x.0 = seen[0][&x.1].0.saturating_add(seen[1][&x.1].0); }
        meet.sort_unstable();
        meet.dedup_by_key(|x| x.1);
        let [a, b] = seen;
        (a, b, meet)
    }
    /// Kestirmeyi gercek yol parcalarina acar.
    fn unpack(&self, m: usize, from: u32, to: u32, data: u32, short: bool, out: &mut Vec<u32>, depth: u32) -> Option<()> {
        if !short { out.push(data); return Some(()); }
        if depth > 200 || data >= self.n { return None; }
        let mut c = self.m[m].cur(self.at[8 + m * 3] + self.m[m].u32(self.at[7 + m * 3] + data as usize * 4) as usize);
        let (mut a, mut b) = (None, None);
        for _ in 0..c.var() {
            let f = c.u8();
            let (t, _, x) = (data.wrapping_sub(c.var()), c.var(), c.var());
            let x = (if f & 4 != 0 { data + x } else { x }, f & 4 != 0);
            if f & 2 != 0 && t == from { a = Some(x); }
            if f & 1 != 0 && t == to { b = Some(x); }
        }
        let (a, b) = (a?, b?);
        self.unpack(m, from, data, a.0, a.1, out, depth + 1)?;
        self.unpack(m, data, to, b.0, b.1, out, depth + 1)
    }

    /// En iyi rota basta; en cok `max` secenek. heading: derece, bilinmiyorsa negatif.
    pub fn find(&self, from: Pt, to: Pt, heading: f64, free: bool, max: usize) -> Vec<Route> {
        let r = self.query(from, to, heading, free, max, false);
        if r.is_empty() { self.query(from, to, heading, free, max, true) } else { r }
    }
    /// Yoldan sapinca: hemen geri dondurmek yerine, cok uzatmiyorsa gidilen yonden devam eden rota.
    pub fn onward(&self, from: Pt, to: Pt, heading: f64, free: bool) -> Option<Route> {
        let mut l = self.find(from, to, heading, free, 3);
        if l.is_empty() { return None; }
        let back = |r: &Route| r.steps.iter().any(|s| s.at < 300.0 && matches!(s.kind, Kind::UTurn));
        let limit = l[0].seconds + 240.0;
        let i = if back(&l[0]) { l.iter().position(|r| !back(r) && r.seconds < limit).unwrap_or(0) } else { 0 };
        Some(l.swap_remove(i))
    }
    fn query(&self, from: Pt, to: Pt, heading: f64, free: bool, max: usize, wide: bool) -> Vec<Route> {
        let m = free as usize;
        let (s, t) = (self.near(from, wide), self.near(to, wide));
        let arcs = |l: &[Snap]| -> Vec<(Snap, u32, Edge)> { l.iter().flat_map(|s| [0, 1].map(|k| (*s, k, self.edge(s.edge)))).filter(|(_, k, e)| e.flags & (1 << k) != 0).collect() };
        let (s, t) = (arcs(&s), arcs(&t));
        let left = |s: &Snap, k: u32, e: &Edge| if k == 0 { e.len - s.along } else { s.along }.max(0.0);
        let penalty = |s: &Snap, k: u32| {
            let b = s.bearing.wrapping_add(if k == 1 { 128 } else { 0 });
            s.off * if wide { 40.0 } else { 5.0 } + if heading >= 0.0 && turn(((heading / 360.0 * 256.0).round() as i32 & 255) as u8, b).abs() > 100.0 { 15000.0 } else { 0.0 }
        };
        let src: Vec<_> = s.iter().enumerate().map(|(i, (s, k, e))| (self.rank(m, e.heads[*k as usize]), (Self::cost(e, left(s, *k, e), m) + penalty(s, *k)) as u32, i as u32)).collect();
        let dst: Vec<_> = t.iter().enumerate().flat_map(|(i, (s, k, e))| { let c = (Self::cost(e, e.len - left(s, *k, e), m) + s.off * if wide { 40.0 } else { 5.0 }) as u32; e.tails[*k as usize].iter().map(move |&v| (v, c, i as u32)).collect::<Vec<_>>() }).map(|(v, c, i)| (self.rank(m, v), c, i)).collect();
        // Baslangic ve hedef ayni yol parcasinda, hedef ileride
        let direct = s.iter().flat_map(|a| t.iter().map(move |b| (a, b))).filter(|(a, b)| a.0.edge == b.0.edge && a.1 == b.1 && left(&a.0, a.1, &a.2) >= left(&b.0, b.1, &b.2))
            .map(|(a, b)| (Self::cost(&a.2, left(&a.0, a.1, &a.2) - left(&b.0, b.1, &b.2), m) + penalty(&a.0, a.1), a, b)).min_by(|a, b| a.0.total_cmp(&b.0));
        let (f, b, meet) = self.search(m, &src, &dst, if max > 1 { 1.2 } else { 1.0 });
        let mut out: Vec<Route> = vec![];
        if let Some((c, a, b)) = direct { if meet.first().map_or(true, |x| c <= x.0 as f64) { return vec![self.describe(&[a.0.edge * 2 + a.1], a.0, b.0, to)]; } }
        let mut tried = 0;
        for &(c, v) in &meet {
            if c == NONE || out.len() >= max || tried > 40 || !out.is_empty() && c as f64 > meet[0].0 as f64 * 1.2 { break; }
            tried += 1;
            let mut arcs = vec![];
            let mut hops = vec![];
            let mut x = v;
            while f[&x].1 != NONE { let h = f[&x]; hops.push((h.1, x, h.2, h.3)); x = h.1; }
            let start = &s[f[&x].2 as usize];
            arcs.push(start.0.edge * 2 + start.1);
            let ok = hops.iter().rev().try_for_each(|h| self.unpack(m, h.0, h.1, h.2, h.3, &mut arcs, 0));
            let mut x = v;
            let mut ok = ok.is_some();
            while ok && b[&x].1 != NONE { let h = b[&x]; ok = self.unpack(m, x, h.1, h.2, h.3, &mut arcs, 0).is_some(); x = h.1; }
            if !ok { continue; }
            let end = &t[b[&x].2 as usize];
            arcs.push(end.0.edge * 2 + end.1);
            if !out.is_empty() {
                // Alternatif: kendini tekrarlamasin, onceki rotalarla en cok %70 ortak olsun.
                let set: HashSet<u32> = arcs.iter().map(|a| a / 2).collect();
                if set.len() + 1 < arcs.len() { continue; }
                let len = |i: &u32| self.edge(*i).len;
                let total: f64 = set.iter().map(len).sum();
                if out.iter().any(|r| { let o: HashSet<u32> = r.arcs.iter().map(|a| a / 2).collect(); set.intersection(&o).map(len).sum::<f64>() > total * 0.7 }) { continue; }
            }
            out.push(self.describe(&arcs, start.0, end.0, to));
        }
        out
    }

    fn describe(&self, arcs: &[u32], start: Snap, end: Snap, goal: Pt) -> Route {
        let mut r = Route { arcs: arcs.to_vec(), ..Default::default() };
        let es: Vec<(Edge, usize)> = arcs.iter().map(|a| (self.edge(a / 2), (a & 1) as usize)).collect();
        let n = es.len();
        let mut joints = vec![]; // her parcanin basladigi uzaklik
        for (i, (e, k)) in es.iter().enumerate() {
            let mut p = e.pts.clone();
            if *k == 1 { p.reverse(); }
            let along = |s: &Snap| if *k == 0 { s.along } else { e.len - s.along };
            let (a, b) = (if i == 0 { along(&start) } else { 0.0 }, if i + 1 == n { along(&end) } else { e.len });
            if i == 0 || i + 1 == n { p = cut(&p, a, b.max(a)); }
            joints.push(r.meters);
            for q in p { match r.pts.last() {
                Some(&l) if l == q => {}
                Some(&l) => { r.meters += distance(l, q); r.pts.push(q); r.dist.push(r.meters); }
                None => { r.pts.push(q); r.dist.push(0.0); }
            } }
            let part = r.meters - joints[i];
            r.seconds += part / (e.speed as f64 / 3.6) + if e.flags & FERRY != 0 { 900.0 } else { 0.0 } + if e.class < 14 && e.arms[*k].len() > 1 { 1.2 } else { 0.0 };
            r.toll |= e.flags & TOLL != 0;
            r.ferry |= e.flags & FERRY != 0;
            let name = self.road(e);
            if !r.spans.last().is_some_and(|s| s.limit == e.limit && s.speed == e.speed && s.flags == e.flags && s.name == name) { r.spans.push(Span { at: joints[i], limit: e.limit, speed: e.speed, flags: e.flags, name }); }
        }
        let mut i = 0;
        while i + 1 < n {
            let (a, ka) = (&es[i].0, es[i].1);
            let (b, kb) = (&es[i + 1].0, es[i + 1].1);
            let at = joints[i + 1];
            if b.flags & ROUND != 0 && a.flags & ROUND == 0 {
                // Cikislari say: gobekten ayrilan, girilebilir kollar
                let mut j = i + 1;
                let mut exits = 0u8;
                while j < n && es[j].0.flags & ROUND != 0 {
                    exits += es[j].0.arms[es[j].1].iter().filter(|x| x.out() && !x.round()).count().min(1) as u8;
                    j += 1;
                }
                let road = es.get(j).map(|e| self.road(&e.0)).unwrap_or_default();
                if j < n { r.steps.push(Step { at, kind: Kind::Round(exits.max(1)), road }); }
                i = j;
                continue;
            }
            if let Some(kind) = self.maneuver(a, ka, b, kb) { r.steps.push(Step { at, kind, road: self.road(b) }); }
            i += 1;
        }
        // Hedef yolun hangi yaninda?
        let kind = match (r.pts.len(), distance(end.pos, goal)) {
            (l, d) if l > 1 && d > 6.0 && d < 150.0 => {
                let (p, q) = (r.pts[l - 2], r.pts[l - 1]);
                let c = (q.0 as f64 - p.0 as f64) * (goal.1 as f64 - q.1 as f64) - (q.1 as f64 - p.1 as f64) * (goal.0 as f64 - q.0 as f64);
                if c > 0.0 { Kind::ArriveRight } else { Kind::ArriveLeft }
            }
            _ => Kind::Arrive,
        };
        r.steps.push(Step { at: r.meters, kind, road: String::new() });
        r.cams = self.cameras(&r);
        r
    }
    fn road(&self, e: &Edge) -> String {
        match (self.text(e.num), self.text(e.name)) { ("", n) => n.into(), (r, "") => r.into(), (r, n) if n.contains(r) => n.into(), (r, n) => format!("{r} · {n}") }
    }
    fn maneuver(&self, a: &Edge, ka: usize, b: &Edge, kb: usize) -> Option<Kind> {
        // Gelen yon: kavsaktan geriye bakip ters cevirilir.
        let into = if ka == 0 { bearing_at(a.pts.iter().rev().copied()) } else { bearing_at(a.pts.iter().copied()) }.wrapping_add(128);
        let out = if kb == 0 { bearing_at(b.pts.iter().copied()) } else { bearing_at(b.pts.iter().rev().copied()) };
        let d = turn(into, out);
        let (fast, link) = (|e: &Edge| e.class >= 14 && e.flags & LINK == 0, |e: &Edge| e.flags & LINK != 0);
        if b.flags & FERRY != 0 && a.flags & FERRY == 0 { return Some(Kind::Ferry); }
        if d.abs() > 160.0 { return Some(Kind::UTurn); }
        // Secenek olarak girilebilecek diger kollar (geri donus haric)
        let mut me = false;
        let others: Vec<(f64, &Arm)> = a.arms[ka].iter().filter(|x| { if !me && x.out() && turn(x.bearing, out).abs() < 2.0 && x.class() == b.class && x.link() == link(b) { me = true; false } else { x.out() } })
            .map(|x| (turn(into, x.bearing), x)).filter(|x| x.0.abs() < 150.0).collect();
        if link(a) && fast(b) && d.abs() < 50.0 { return Some(if b.class == 15 { Kind::Motorway } else { Kind::Merge }); }
        if others.is_empty() { return None; }
        let main = others.iter().min_by(|x, y| (x.0 - d).abs().total_cmp(&(y.0 - d).abs())).unwrap();
        if fast(a) && link(b) && d.abs() < 60.0 { return Some(if d >= main.0 { Kind::Exit } else { Kind::ExitLeft }); }
        if d.abs() < 50.0 && (main.0 - d).abs() < 50.0 && main.0.abs() < 50.0 {
            // Catal: ana yoldan devam ediliyorsa soylemeye gerek yok.
            let same = a.name != 0 && a.name == b.name || a.num != 0 && a.num == b.num;
            let lesser = main.1.class() < b.class || main.1.link() && !link(b);
            if lesser || same && main.0.abs() > d.abs() { return None; }
            return Some(if d >= main.0 { Kind::KeepRight } else { Kind::KeepLeft });
        }
        // En duz kol bizimkiyse duz devam
        if d.abs() < 28.0 || d.abs() < 50.0 && others.iter().all(|x| x.0.abs() > d.abs() + 25.0) { return None; }
        Some(match (d > 0.0, d.abs()) {
            (true, x) if x < 48.0 => Kind::SlightRight, (false, x) if x < 48.0 => Kind::SlightLeft,
            (true, x) if x > 125.0 => Kind::SharpRight, (false, x) if x > 125.0 => Kind::SharpLeft,
            (true, _) => Kind::Right, _ => Kind::Left,
        })
    }
    fn cameras(&self, r: &Route) -> Vec<(f64, u32)> {
        let mut out = vec![];
        // Once ~900 m karelerle ele: uzun rotada her radari her noktayla karsilastirma.
        let mut cells: HashMap<(i32, i32), (usize, usize)> = HashMap::new();
        for (i, w) in r.pts.windows(2).enumerate() { for p in w { let c = cells.entry((p.0 >> 16, p.1 >> 16)).or_insert((i, i)); c.1 = i; } }
        for i in 0..self.ncam {
            let o = self.at[5] + i * 12;
            let p = (self.d.i32(o), self.d.i32(o + 4));
            let (mut a, mut b) = (usize::MAX, 0);
            for x in -1..=1 { for y in -1..=1 { if let Some(c) = cells.get(&((p.0 >> 16) + x, (p.1 >> 16) + y)) { a = a.min(c.0); b = b.max(c.1); } } }
            if a == usize::MAX { continue; }
            if let Some(s) = project(&r.pts, p, a.saturating_sub(1), b + 3) { if s.off < 25.0 { out.push((r.dist[a.saturating_sub(1)] + s.along, self.d.u32(o + 8))); } }
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    }
}

/// Cizgi uzerindeki en yakin nokta; `along` metre.
fn project(pts: &[Pt], p: Pt, from: usize, to: usize) -> Option<Snap> {
    let m = meters_per_unit(p.1);
    let (mut best, mut run): (Option<Snap>, f64) = (None, 0.0);
    for i in from..to.saturating_sub(1).min(pts.len().saturating_sub(1)) {
        let (a, b) = (pts[i], pts[i + 1]);
        let (dx, dy) = (b.0 as f64 - a.0 as f64, b.1 as f64 - a.1 as f64);
        let (px, py) = (p.0 as f64 - a.0 as f64, p.1 as f64 - a.1 as f64);
        let l2 = dx * dx + dy * dy;
        let t = if l2 > 0.0 { ((px * dx + py * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
        let off = (px - t * dx).hypot(py - t * dy) * m;
        let len = distance(a, b);
        if best.map_or(true, |b| off < b.off) {
            best = Some(Snap { edge: i as u32, along: run + t * len, off, pos: ((a.0 as f64 + t * dx) as i32, (a.1 as f64 + t * dy) as i32), bearing: bearing_at([a, b].into_iter()) });
        }
        run += len;
    }
    best
}
fn cut(p: &[Pt], a: f64, b: f64) -> Vec<Pt> {
    let at = |d: f64| {
        let mut run = 0.0;
        for (i, w) in p.windows(2).enumerate() {
            let l = distance(w[0], w[1]);
            if run + l >= d { let t = if l > 0.0 { (d - run) / l } else { 0.0 }; return (i, (w[0].0 + ((w[1].0 - w[0].0) as f64 * t) as i32, w[0].1 + ((w[1].1 - w[0].1) as f64 * t) as i32)); }
            run += l;
        }
        (p.len() - 2, p[p.len() - 1])
    };
    let ((i, s), (j, e)) = (at(a), at(b));
    let mut v = vec![s];
    v.extend(&p[i + 1..=j.max(i)]);
    v.push(e);
    v
}

impl Route {
    pub fn tunnel(flags: u8) -> bool { flags & TUNNEL != 0 }
    pub fn is_toll(flags: u8) -> bool { flags & TOLL != 0 }
    pub fn span(&self, at: f64) -> &Span { let i = self.spans.partition_point(|s| s.at <= at); &self.spans[i.saturating_sub(1)] }
    /// Rotadaki yer: (metre, sapma metre, rota ustu nokta, yon derece). Yalnizca yakin cevreye bakar.
    pub fn locate(&self, p: Pt, last: f64, window: f64) -> Option<(f64, f64, Pt, f64)> {
        let a = self.dist.partition_point(|&d| d < last - 60.0).saturating_sub(1);
        let b = (self.dist.partition_point(|&d| d < last + window) + 1).min(self.pts.len());
        project(&self.pts, p, a, b).map(|s| (self.dist[a] + s.along, s.off, s.pos, s.bearing as f64 * 360.0 / 256.0))
    }
    /// locate gibi, ama yalnizca gidis yonune uyan parcalara bakar: gidis-donusu yan yana yollar karismasin.
    pub fn locate_along(&self, p: Pt, last: f64, window: f64, heading: f64) -> Option<(f64, f64, Pt, f64)> {
        let a = self.dist.partition_point(|&d| d < last - 60.0).saturating_sub(1);
        let b = (self.dist.partition_point(|&d| d < last + window) + 1).min(self.pts.len());
        (a..b.saturating_sub(1)).filter_map(|i| project(&self.pts, p, i, i + 2).map(|s| (self.dist[i] + s.along, s.off, s.pos, s.bearing as f64 * 360.0 / 256.0)))
            .filter(|h| ((heading - h.3 + 540.0).rem_euclid(360.0) - 180.0).abs() < 60.0).min_by(|x, y| x.1.total_cmp(&y.1))
    }
    /// Kalan sure (sn)
    pub fn remaining(&self, at: f64) -> f64 { let f = if self.meters > 0.0 { 1.0 - at / self.meters } else { 0.0 }; let mut t = 0.0; let mut drive = 0.0;
        for (i, s) in self.spans.iter().enumerate() { let e = self.spans.get(i + 1).map_or(self.meters, |n| n.at); let v = s.speed as f64 / 3.6; drive += (e - s.at) / v; t += (e - s.at.max(at)).max(0.0) / v; }
        t + (self.seconds - drive).max(0.0) * f }
}
