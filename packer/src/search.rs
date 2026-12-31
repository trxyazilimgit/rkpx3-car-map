//! Arama bolumu. Kayitlar onem sirasinda; okuyucusu core/src/search.rs
use crate::{geom::*, osm::*, tile::{varint, zig}};
use carharita::search::tokens;
use rayon::prelude::*;
use std::collections::{BTreeMap, HashMap};

pub struct Entry { pub name: String, pub class: u8, pub rank: u8, pub pos: Pt }

/// Il / ilce / mahalle sinirlari, hizli arama icin izgarali.
pub struct Admin { areas: Vec<(u8, String, Vec<Vec<Pt>>)>, grid: HashMap<(i32, i32), Vec<u32>> }
const CELL: u32 = WORLD_BITS - 11;
impl Admin {
    pub fn new(osm: &Osm) -> Admin {
        let areas: Vec<(u8, String, Vec<Vec<Pt>>)> = osm.rels.par_iter().filter(|r| tag(&r.tags, "boundary") == Some("administrative")).filter_map(|r| {
            let l = match tag(&r.tags, "admin_level")? { "4" => 4, "6" => 6, "8" => 8, _ => return None };
            let rings = osm.rings(r).0;
            (!rings.is_empty()).then_some((l, tag(&r.tags, "name")?.to_string(), rings))
        }).collect();
        let mut grid: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for (i, a) in areas.iter().enumerate() { for r in &a.2 {
            let b = Rect::of(r);
            for x in b.x0 >> CELL..=b.x1 >> CELL { for y in b.y0 >> CELL..=b.y1 >> CELL { grid.entry((x as i32, y as i32)).or_default().push(i as u32); } }
        } }
        for v in grid.values_mut() { v.dedup(); }
        Admin { areas, grid }
    }
    /// [mahalle, ilce, il] alan numaralari
    pub fn at(&self, p: Pt) -> [Option<u32>; 3] {
        let mut o = [None; 3];
        for &i in self.grid.get(&(p.0 >> CELL, p.1 >> CELL)).into_iter().flatten() {
            let a = &self.areas[i as usize];
            let k = match a.0 { 8 => 0, 6 => 1, _ => 2 };
            if o[k].is_none() && a.2.iter().any(|r| contains(r, p)) { o[k] = Some(i); }
        }
        o
    }
    pub fn name(&self, i: u32) -> &str { &self.areas[i as usize].1 }
}

fn category(c: u8) -> &'static str {
    match c { 2 | 4 | 5 => "mahalle", 3 => "mahalle koy", 16 => "havaliman", 17 => "benzinlik akaryakit petrol istasyon", 18 => "hastane", 19 => "eczane", 20 => "otopark", 21 => "cami ibadet", 22 => "okul", 23 => "restoran lokanta yemek",
        24 => "kafe kahve", 25 => "banka atm", 26 => "polis karakol", 27 => "otogar terminal", 28 => "sarj istasyon elektrik", 29 => "dag tepe", 30 => "otel konaklama", 31 => "muze gezi", 32 => "market alisveris avm", 33 => "magaza dukkan", 34 => "resmi kurum daire", 35 => "park bahce", _ => "" }
}

pub fn build(osm: &Osm, mut entries: Vec<Entry>, streets: Vec<Entry>) -> Vec<u8> {
    let admin = Admin::new(osm);
    // Ayni mahalledeki ayni adli yol parcalari tek kayit; en onemli/uzun parca temsil eder (once gelir).
    let keys: Vec<(String, Option<u32>)> = streets.par_iter().map(|s| { let a = admin.at(s.pos); (s.name.clone(), a[0].or(a[1])) }).collect();
    let mut seen: HashMap<(String, Option<u32>), ()> = HashMap::new();
    for (s, k) in streets.into_iter().zip(keys) { if seen.insert(k, ()).is_none() { entries.push(s); } }
    entries.par_sort_by(|a, b| b.rank.cmp(&a.rank).then_with(|| a.name.cmp(&b.name)).then(a.pos.cmp(&b.pos)));

    let info: Vec<(String, Vec<String>)> = entries.par_iter().map(|e| {
        let a = admin.at(e.pos);
        let mut parts: Vec<&str> = vec![];
        // Il/ilce kaydinda mahalle gereksiz
        for i in a.into_iter().skip(if e.class <= 1 { 2 } else { 0 }).flatten() { let n = admin.name(i).trim_end_matches(" Mahallesi"); if n != e.name && !parts.contains(&n) { parts.push(n); } }
        let place = parts.join(", ");
        let mut t = tokens(&e.name);
        t.extend(tokens(&place));
        t.extend(category(e.class).split(' ').filter(|c| !c.is_empty()).map(Into::into));
        // Yumusayan ek: "kaymakamlik" yazan "Kaymakamligi"ni da bulsun
        let hard: Vec<String> = t.iter().filter(|w| w.len() > 5 && (w.ends_with("ligi") || w.ends_with("lugu"))).map(|w| format!("{}k", &w[..w.len() - 2])).collect();
        t.extend(hard);
        t.sort();
        t.dedup();
        (place, t)
    }).collect();

    let mut words: BTreeMap<&str, Vec<u32>> = BTreeMap::new();
    for (i, (_, t)) in info.iter().enumerate() { for w in t { words.entry(w).or_default().push(i as u32); } }

    // Kapi numaralari: adi ayni olan en yakin sokaga baglanir.
    let mut by_name: HashMap<String, Vec<u32>> = HashMap::new();
    for (i, e) in entries.iter().enumerate().filter(|(_, e)| e.class >= 128) { by_name.entry(tokens(&e.name).join(" ")).or_default().push(i as u32); }
    let house = |t: &Tags, p: Pt| -> Option<(u32, (String, Pt))> {
        let (num, st) = (tag(t, "addr:housenumber")?, tag(t, "addr:street")?);
        let num = tokens(num).join("");
        let d = |i: u32| { let q = entries[i as usize].pos; (q.0 as f64 - p.0 as f64).hypot(q.1 as f64 - p.1 as f64) };
        let best = by_name.get(&tokens(st).join(" "))?.iter().copied().min_by(|a, b| d(*a).total_cmp(&d(*b)))?;
        // ~2.5 km
        (!num.is_empty() && d(best) < 175_000.0).then_some((best, (num, p)))
    };
    let mut houses: Vec<(u32, (String, Pt))> = osm.nodes.par_iter().filter_map(|n| house(&n.tags, n.pos)).collect();
    houses.par_extend(osm.ways.par_iter().filter(|w| tag(&w.tags, "addr:housenumber").is_some()).filter_map(|w| house(&w.tags, osm.pos(w.refs[0])?)));
    houses.par_sort();
    houses.dedup_by(|a, b| a.0 == b.0 && a.1 .0 == b.1 .0);

    let mut s: [Vec<u8>; 11] = Default::default();
    let put = |v: &mut Vec<u8>, x: u32| v.extend(x.to_le_bytes());
    let text = |v: &mut Vec<u8>, t: &str| { varint(v, t.len() as u32); v.extend(t.as_bytes()); };
    let mut places: HashMap<&str, u32> = HashMap::new();
    for (e, (place, _)) in entries.iter().zip(&info) {
        put(&mut s[0], e.pos.0 as u32); put(&mut s[0], e.pos.1 as u32);
        s[1].extend([e.rank, e.class]);
        let o = s[3].len() as u32; put(&mut s[2], o);
        let p = *places.entry(place).or_insert_with(|| { let o = s[8].len() as u32; text(&mut s[8], place); o });
        text(&mut s[3], &e.name); varint(&mut s[3], p);
    }
    for (w, ids) in &words {
        let (a, b) = (s[5].len() as u32, s[7].len() as u32);
        put(&mut s[4], a); put(&mut s[6], b);
        s[5].extend(w.as_bytes());
        let mut prev = 0;
        for &i in ids { varint(&mut s[7], i - prev); prev = i; }
    }
    let (a, b) = (s[5].len() as u32, s[7].len() as u32);
    put(&mut s[4], a); put(&mut s[6], b);
    let mut nh = 0;
    for g in houses.chunk_by(|a, b| a.0 == b.0) {
        nh += 1;
        let o = s[10].len() as u32;
        put(&mut s[9], g[0].0); put(&mut s[9], o);
        varint(&mut s[10], g.len() as u32);
        let p = entries[g[0].0 as usize].pos;
        for (_, (n, q)) in g { text(&mut s[10], n); zig(&mut s[10], q.0 - p.0); zig(&mut s[10], q.1 - p.1); }
    }
    let mut out = Vec::new();
    for v in [entries.len() as u32, words.len() as u32, nh] { put(&mut out, v); }
    let mut at = 12 + 12 * 4;
    for x in &s { put(&mut out, at as u32); at += x.len(); }
    put(&mut out, at as u32);
    for x in s { out.extend(x); }
    eprintln!("arama: {} kayit, {} sozcuk, {} kapi no, {:.1} MB", entries.len(), words.len(), houses.len(), out.len() as f64 / 1e6);
    out
}
