//! Rota bolumu: yol parcalari, izgara, radarlar ve iki rota olcutu (en hizli / ucretsiz). Okuyucusu core/src/route.rs
use crate::{ch, geom::*, osm::*, tile::{varint, zig}};
use rayon::prelude::*;
use std::collections::{BTreeMap, HashMap, HashSet};

const FWD: u8 = 1; const BWD: u8 = 2; const TOLL: u8 = 4; const TUNNEL: u8 = 8; const ROUND: u8 = 16; const LINK: u8 = 32; const FERRY: u8 = 64;
struct Edge { a: u32, b: u32, way: i64, pts: Vec<Pt>, len: f64, flags: u8, class: u8, limit: u8, speed: u8, name: u32, num: u32 }

/// (sinif, varsayilan km/s, baglanti yolu mu)
fn kind(t: &Tags) -> Option<(u8, f64, bool)> {
    let k = match tag(t, "highway") {
        Some("motorway") => (15, 112.0, false), Some("trunk") => (14, 85.0, false), Some("primary") => (12, 65.0, false), Some("secondary") => (11, 52.0, false), Some("tertiary") => (10, 42.0, false),
        Some("motorway_link") => (15, 60.0, true), Some("trunk_link") => (14, 48.0, true), Some("primary_link") => (12, 40.0, true), Some("secondary_link") => (11, 35.0, true), Some("tertiary_link") => (10, 32.0, true),
        Some("unclassified" | "road") => (9, 34.0, false), Some("residential") => (9, 25.0, false), Some("living_street") => (8, 14.0, false), Some("service") => (8, 12.0, false),
        _ if tag(t, "route") == Some("ferry") => (8, 14.0, false),
        _ => return None,
    };
    let no = |k: &str| tag(t, k).map(|v| matches!(v, "no" | "private" | "agricultural" | "forestry" | "military" | "emergency" | "bus"));
    let blocked = no("motorcar").or(no("motor_vehicle")).or(no("vehicle")).or(no("access")).unwrap_or(false);
    // Otopark ici ve ozel girisler rotaya yaramaz, dosyayi sisirir.
    let tiny = tag(t, "highway") == Some("service") && matches!(tag(t, "service"), Some("parking_aisle" | "driveway" | "drive-through"));
    (!blocked && !tiny && tag(t, "area") != Some("yes")).then_some(k)
}
fn meters(p: &[Pt]) -> f64 { p.windows(2).map(|w| carharita::data::distance(w[0], w[1])).sum() }
/// Kavsaktan ~20 m otedeki noktaya yon (256 = tam tur, 0 kuzey, saat yonu).
fn bearing(p: impl Iterator<Item = Pt> + Clone) -> u8 { carharita::route::bearing_at(p) }

pub fn build(osm: &Osm) -> Vec<u8> {
    let ways: Vec<(&Way, (u8, f64, bool))> = osm.ways.par_iter().filter(|w| w.refs.len() > 1).filter_map(|w| Some((w, kind(&w.tags)?))).collect();
    // Kavsaklar: birden cok yolda gecen dugumler ve uclar
    let mut uses: Vec<i64> = ways.par_iter().flat_map_iter(|(w, _)| w.refs.iter().copied().chain([w.refs[0], w.refs[w.refs.len() - 1]])).collect();
    uses.par_sort_unstable();
    let mut junction: Vec<i64> = uses.par_chunk_by(|a, b| a == b).filter(|c| c.len() > 1).map(|c| c[0]).collect();
    junction.par_sort_unstable();
    drop(uses);
    // Numaralar mekansal sirada: komsu kavsaklar yakin numara alir, dosya ve disk okumasi kuculur.
    let spread = |v: i32| { let mut x = v as u64; for (s, m) in [(16, 0x0000_FFFF_0000_FFFFu64), (8, 0x00FF_00FF_00FF_00FF), (4, 0x0F0F_0F0F_0F0F_0F0F), (2, 0x3333_3333_3333_3333), (1, 0x5555_5555_5555_5555)] { x = (x | x << s) & m; } x };
    let mut place: Vec<(u64, u32)> = junction.par_iter().enumerate().map(|(i, &n)| { let p = osm.pos(n).unwrap_or((0, 0)); (spread(p.0) | spread(p.1) << 1, i as u32) }).collect();
    place.par_sort_unstable();
    let mut number = vec![0u32; junction.len()];
    for (k, p) in place.iter().enumerate() { number[p.1 as usize] = k as u32; }
    let jid = |n: i64| junction.binary_search(&n).ok().map(|i| number[i]);

    let mut names: Vec<u8> = vec![0];
    let mut name_at: HashMap<&str, u32> = HashMap::from([("", 0)]);
    let ids: Vec<(u32, u32)> = ways.iter().map(|(w, _)| {
        let mut id = |s: &'_ str| -> u32 { let s: &str = unsafe { &*(s as *const str) }; *name_at.entry(s).or_insert_with(|| { let o = names.len() as u32; varint(&mut names, s.len() as u32); names.extend(s.as_bytes()); o }) };
        (id(tag(&w.tags, "name").unwrap_or("").trim()), id(tag(&w.tags, "ref").unwrap_or("").split(';').next().unwrap().trim()))
    }).collect();

    let edges: Vec<Edge> = ways.par_iter().zip(&ids).flat_map_iter(|((w, (class, base, link)), &(name, num))| {
        let t = &w.tags;
        let yes = |k: &str| tag(t, k).is_some_and(|v| v != "no");
        let round = matches!(tag(t, "junction"), Some("roundabout" | "circular"));
        let mut flags = match tag(t, "oneway") { Some("yes" | "1" | "true") => FWD, Some("-1") => BWD, Some("no") => FWD | BWD, Some("reversible") => 0, _ if round || (*class == 15) => FWD, _ => FWD | BWD };
        if yes("toll") { flags |= TOLL }
        if yes("tunnel") { flags |= TUNNEL }
        if round { flags |= ROUND }
        if *link { flags |= LINK }
        if tag(t, "route") == Some("ferry") { flags |= FERRY }
        let limit = tag(t, "maxspeed").and_then(|m| m.split([' ', ';']).next()?.parse::<u8>().ok()).filter(|l| (10..=140).contains(l)).unwrap_or(0);
        let mut speed = if limit > 0 { (limit as f64 * 0.88).clamp(base * 0.5, base * 1.25) } else { *base };
        if tag(t, "surface").is_some_and(|s| matches!(s, "unpaved" | "gravel" | "dirt" | "ground" | "earth" | "sand" | "mud")) { speed = speed.min(22.0); }
        let mut v = vec![];
        let mut s = 0;
        for i in 1..w.refs.len() {
            if i + 1 < w.refs.len() && jid(w.refs[i]).is_none() { continue; }
            let (Some(a), Some(b)) = (jid(w.refs[s]), jid(w.refs[i])) else { s = i; continue };
            let mut pts: Vec<Pt> = w.refs[s..=i].iter().filter_map(|&r| osm.pos(r)).collect();
            pts.dedup();
            s = i;
            if pts.len() < 2 || flags & 3 == 0 { continue; }
            let len = meters(&pts);
            v.push(Edge { a, b, way: w.id, pts: simplify(&pts, 40.0), len, flags, class: *class, limit, speed: speed.round().max(5.0) as u8, name, num });
        }
        v
    }).collect();
    eprintln!("rota: {} yol, {} kavsak, {} parca", ways.len(), junction.len(), edges.len());

    // Kavsak basina parcalar
    let mut touch: Vec<Vec<u32>> = vec![vec![]; junction.len()];
    for (i, e) in edges.iter().enumerate() { touch[e.a as usize].push(i as u32); if e.a != e.b { touch[e.b as usize].push(i as u32); } }

    // Donus yasaklari: (kavsak) -> (gelen yol, giden yol, yalnizca mi)
    let mut bans: BTreeMap<u32, Vec<(i64, i64, bool)>> = BTreeMap::new();
    for r in &osm.rels {
        let Some(k) = tag(&r.tags, "restriction") else { continue };
        if tag(&r.tags, "except").is_some_and(|e| e.contains("motorcar") || e.contains("motor_vehicle")) { continue; }
        let get = |role: &str, kind: u8| r.members.iter().find(|m| m.role == role && m.kind == kind).map(|m| m.id);
        if let (Some(f), Some(t), Some(v)) = (get("from", 1), get("to", 1), get("via", 0).and_then(jid)) { bans.entry(v).or_default().push((f, t, k.starts_with("only"))); }
    }
    let on = |arc: u32| edges[arc as usize / 2].flags & if arc & 1 == 0 { FWD } else { BWD } != 0;
    let ends = |arc: u32| { let e = &edges[arc as usize / 2]; if arc & 1 == 0 { (e.a, e.b) } else { (e.b, e.a) } };
    let mut head: Vec<u32> = (0..edges.len() as u32 * 2).map(|a| ends(a).1).collect();
    let mut tails: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut n = junction.len() as u32;
    for (&v, rules) in &bans {
        let arcs: Vec<u32> = touch[v as usize].iter().flat_map(|e| [e * 2, e * 2 + 1]).filter(|&a| on(a)).collect();
        let inn: Vec<u32> = arcs.iter().copied().filter(|&a| ends(a).1 == v).collect();
        if inn.is_empty() { continue; }
        for (i, &a) in inn.iter().enumerate() { head[a as usize] = if i == 0 { v } else { n += 1; n - 1 }; }
        for &o in arcs.iter().filter(|&&a| ends(a).0 == v) {
            let to = edges[o as usize / 2].way;
            let ok = inn.iter().filter(|&&i| {
                let from = edges[i as usize / 2].way;
                i / 2 != o / 2 && !rules.iter().any(|r| r.0 == from && if r.2 { r.1 != to } else { r.1 == to && from != to })
            }).map(|&i| head[i as usize]).collect();
            tails.insert(o, ok);
        }
    }
    let tail = |a: u32| tails.get(&a).cloned().unwrap_or_else(|| vec![ends(a).0]);

    let signal: HashSet<u32> = osm.nodes.iter().filter(|x| tag(&x.tags, "highway") == Some("traffic_signals")).filter_map(|x| jid(x.id)).collect();
    // Birim: 1/50 sn. Her kavsak kucuk, isik buyuk gecikme ekler.
    let cost = |a: u32, free: bool| {
        let e = &edges[a as usize / 2];
        let v = ends(a).1;
        let s = e.len / (e.speed as f64 / 3.6) + if signal.contains(&v) { 8.0 } else if touch[v as usize].len() > 2 && e.class < 14 { 1.2 } else { 0.0 } + if e.flags & FERRY != 0 { 900.0 } else { 0.0 };
        (s * 50.0 * if free && e.flags & TOLL != 0 { 12.0 } else { 1.0 }).max(1.0) as u32
    };
    let metric = |free: bool| {
        let t = std::time::Instant::now();
        let arcs: Vec<(u32, u32, u32, u32)> = (0..edges.len() as u32 * 2).filter(|&a| on(a)).flat_map(|a| { let w = cost(a, free); let h = head[a as usize]; tail(a).into_iter().map(move |t| (t, h, w, a)) }).collect();
        let c = ch::build(n as usize, &arcs);
        let mut at = vec![0u32; n as usize];
        for (v, r) in c.rank.iter().enumerate() { at[*r as usize] = v as u32; }
        let (mut off, mut blob) = (Vec::with_capacity(n as usize * 4 + 4), Vec::new());
        let mut count = 0;
        for (r, &v) in at.iter().enumerate() {
            off.extend((blob.len() as u32).to_le_bytes());
            let (o, i) = &c.up[v as usize];
            varint(&mut blob, (o.len() + i.len()) as u32);
            count += o.len() + i.len();
            for (dir, l) in [(1u8, o), (2, i)] { for x in l {
                blob.push(dir | if x.short { 4 } else { 0 });
                varint(&mut blob, r as u32 - c.rank[x.to as usize]);
                varint(&mut blob, x.w);
                varint(&mut blob, if x.short { c.rank[x.data as usize] - r as u32 } else { x.data });
            } }
        }
        off.extend((blob.len() as u32).to_le_bytes());
        eprintln!("rota olcutu (ucretsiz={free}): {} yay -> {count}, {:.0} sn, {:.1} MB", arcs.len(), t.elapsed().as_secs_f32(), blob.len() as f64 / 1e6);
        [c.rank.iter().flat_map(|r| r.to_le_bytes()).collect::<Vec<u8>>(), off, blob]
    };
    let (m0, m1) = rayon::join(|| metric(false), || metric(true));

    let arm = |v: u32, skip: u32, o: &mut Vec<u8>| {
        let mut l = vec![];
        for &i in &touch[v as usize] {
            let e = &edges[i as usize];
            for (at_a, dir) in [(true, FWD), (false, BWD)] {
                if (if at_a { e.a } else { e.b }) != v || (i == skip && e.a != e.b) { continue; }
                let b = if at_a { bearing(e.pts.iter().copied()) } else { bearing(e.pts.iter().rev().copied()) };
                l.push([b, e.class | if e.flags & dir != 0 { 16 } else { 0 } | if e.flags & ROUND != 0 { 32 } else { 0 } | if e.flags & LINK != 0 { 64 } else { 0 }]);
            }
        }
        l.truncate(12);
        o.push(l.len() as u8);
        for a in l { o.extend(a); }
    };
    let blobs: Vec<Vec<u8>> = edges.par_iter().enumerate().map(|(i, e)| {
        let i = i as u32;
        let mut o = vec![e.flags, e.class, e.limit, e.speed];
        varint(&mut o, e.name); varint(&mut o, e.num);
        varint(&mut o, (e.len * 10.0) as u32);
        varint(&mut o, e.a);
        let base = e.a as i32;
        for a in [i * 2, i * 2 + 1] { if on(a) { zig(&mut o, head[a as usize] as i32 - base); let t = tail(a); varint(&mut o, t.len() as u32); for x in t { zig(&mut o, x as i32 - base); } } }
        arm(e.b, i, &mut o);
        arm(e.a, i, &mut o);
        varint(&mut o, e.pts.len() as u32);
        let (mut x, mut y) = (0, 0);
        for p in &e.pts { let q = (p.0 >> 3, p.1 >> 3); zig(&mut o, q.0 - x); zig(&mut o, q.1 - y); (x, y) = q; }
        o
    }).collect();
    let mut s: [Vec<u8>; 12] = Default::default();
    for b in blobs { let o = s[1].len() as u32; s[0].extend(o.to_le_bytes()); s[1].extend(b); }
    let o = s[1].len() as u32; s[0].extend(o.to_le_bytes());
    s[2] = names;
    // Izgara (z15): konumdan yola
    let mut cells: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for (i, e) in edges.iter().enumerate() { for w in e.pts.windows(2) {
        let b = Rect::of(w);
        for x in b.x0 >> 16..=b.x1 >> 16 { for y in b.y0 >> 16..=b.y1 >> 16 { let c = cells.entry((x << 16 | y) as u32).or_default(); if c.last() != Some(&(i as u32)) { c.push(i as u32); } } }
    } }
    let nc = cells.len() as u32;
    for (k, v) in cells { s[3].extend(k.to_le_bytes()); let o = s[4].len() as u32; s[3].extend(o.to_le_bytes()); varint(&mut s[4], v.len() as u32); let mut p = 0; for i in v { varint(&mut s[4], i - p); p = i; } }
    let mut cams = 0u32;
    for x in osm.nodes.iter().filter(|x| tag(&x.tags, "highway") == Some("speed_camera")) {
        cams += 1;
        let l = tag(&x.tags, "maxspeed").and_then(|m| m.parse::<u32>().ok()).unwrap_or(0);
        for v in [x.pos.0 as u32, x.pos.1 as u32, l] { s[5].extend(v.to_le_bytes()); }
    }
    for (i, v) in m0.into_iter().chain(m1).enumerate() { s[6 + i] = v; }
    let mut out = vec![];
    for v in [n, edges.len() as u32, nc, cams] { out.extend(v.to_le_bytes()); }
    let mut at: usize = 16 + 12 * 4;
    // Olcut bolumleri ayri eslenir: sayfa sinirina hizala.
    for i in 0..12 { if i == 6 || i == 9 { at = at.next_multiple_of(4096); } out.extend((at as u32).to_le_bytes()); at += s[i].len(); }
    for (i, x) in s.iter().enumerate() { if i == 6 || i == 9 { out.resize(out.len().next_multiple_of(4096), 0); } out.extend(x); }
    eprintln!("rota: {} radar, bolumler MB {:?}, toplam {:.0} MB", cams, s.iter().map(|x| x.len() / 1_000_000).collect::<Vec<_>>(), out.len() as f64 / 1e6);
    out
}
