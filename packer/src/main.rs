//! OSM Turkiye -> turkiye.chm (cihazin dogrudan okudugu tek harita dosyasi)
use flate2::{write::DeflateEncoder, Compression};
use packer::{geom::*, osm::*, search, tile::{self, LEVELS}};
use rayon::prelude::*;
use std::{collections::HashMap, io::Write, time::Instant};

/// Windows'un ayiricisi 22 is parcaciginda kilitleniyor (karo basina 0,02 sn yerine 4 sn).
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

// Alan siniflari, cizim sirasiyla
mod fc { pub const RESIDENTIAL: u8 = 0; pub const INDUSTRIAL: u8 = 1; pub const CAMPUS: u8 = 2; pub const GRASS: u8 = 3;
    pub const FOREST: u8 = 4; pub const SAND: u8 = 5; pub const AIRPORT: u8 = 6; pub const WATER: u8 = 7; pub const BUILDING: u8 = 8; }
// Cizgi siniflari, cizim sirasiyla
mod lc { pub const STREAM: u8 = 0; pub const RIVER: u8 = 1; pub const PROVINCE: u8 = 2; pub const COUNTRY: u8 = 3; pub const RAIL: u8 = 4;
    pub const RUNWAY: u8 = 5; pub const PATH: u8 = 6; pub const TRACK: u8 = 7; pub const SERVICE: u8 = 8; pub const RESIDENTIAL: u8 = 9;
    pub const TERTIARY: u8 = 10; pub const SECONDARY: u8 = 11; pub const PRIMARY: u8 = 12; pub const LINK: u8 = 13; pub const TRUNK: u8 = 14; pub const MOTORWAY: u8 = 15; }
/// Yol numarasi etiketi sinifi
const REF: u8 = 32;

struct Line { class: u8, flags: u8, min: u32, refs: Vec<i64>, name: String, num: String }
struct Poly { class: u8, min: u32, rings: Vec<Vec<Pt>> }
struct Label { class: u8, rank: u8, min: u32, pos: Pt, name: String }

fn road(t: &Tags) -> Option<(u8, u32)> {
    Some(match tag(t, "highway")? {
        "motorway" => (lc::MOTORWAY, 6), "trunk" => (lc::TRUNK, 6), "primary" => (lc::PRIMARY, 8),
        "motorway_link" | "trunk_link" => (lc::LINK, 12),
        "secondary" => (lc::SECONDARY, 10), "primary_link" => (lc::SECONDARY, 12),
        "tertiary" => (lc::TERTIARY, 10), "secondary_link" | "tertiary_link" => (lc::TERTIARY, 12),
        "residential" | "unclassified" | "living_street" | "road" => (lc::RESIDENTIAL, 12),
        "service" => (lc::SERVICE, 14), "track" => (lc::TRACK, 14),
        "footway" | "path" | "pedestrian" | "steps" | "cycleway" | "bridleway" => (lc::PATH, 14),
        _ => return None,
    })
}

fn fill_class(t: &Tags) -> Option<(u8, u32)> {
    let is = |k: &str, v: &[&str]| tag(t, k).is_some_and(|x| v.contains(&x));
    if tag(t, "building").is_some_and(|b| b != "no") { return Some((fc::BUILDING, 14)); }
    if is("natural", &["water"]) || is("waterway", &["riverbank", "dock"]) || is("landuse", &["reservoir", "basin"]) { return Some((fc::WATER, 6)); }
    if is("natural", &["wood"]) || is("landuse", &["forest"]) { return Some((fc::FOREST, 6)); }
    if is("natural", &["beach", "sand"]) { return Some((fc::SAND, 12)); }
    if is("aeroway", &["aerodrome"]) { return Some((fc::AIRPORT, 10)); }
    if is("leisure", &["park", "garden", "pitch", "golf_course", "nature_reserve", "playground"]) && !is("leisure", &["nature_reserve"])
        || is("landuse", &["grass", "cemetery", "meadow", "recreation_ground", "village_green"]) { return Some((fc::GRASS, 12)); }
    if is("amenity", &["hospital", "school", "university", "college", "kindergarten"]) { return Some((fc::CAMPUS, 12)); }
    if is("landuse", &["industrial", "commercial", "retail"]) { return Some((fc::INDUSTRIAL, 10)); }
    if is("landuse", &["residential"]) { return Some((fc::RESIDENTIAL, 8)); }
    None
}

fn name(t: &Tags) -> Option<&str> { tag(t, "name:tr").or(tag(t, "name")).map(str::trim).filter(|n| !n.is_empty() && n.chars().count() < 60) }

/// 0-15 yerlesim, 16+ isletme/ilgi noktasi
fn label_class(t: &Tags) -> Option<(u8, u8, u32)> {
    let pop = |d: f64| {
        let p = tag(t, "population").and_then(|p| p.replace([' ', '.', ','], "").parse::<f64>().ok()).filter(|p| *p > 0.0).unwrap_or(d);
        ((p.log2() * 10.0) as i32).clamp(0, 255) as u8
    };
    if let Some(p) = tag(t, "place") {
        return Some(match p {
            "city" => (0, pop(3e5), 6), "town" => (1, pop(2e4), 8), "village" => (3, pop(500.0), 12),
            "suburb" | "quarter" => (2, pop(8e3), 12), "neighbourhood" => (4, pop(1e3), 14),
            "hamlet" | "isolated_dwelling" | "locality" => (5, pop(50.0), 14),
            _ => return None,
        });
    }
    if tag(t, "natural") == Some("peak") { return Some((29, 20, 14)); }
    if tag(t, "aeroway") == Some("aerodrome") { return Some((16, 190, 10)); }
    let c = match tag(t, "amenity").unwrap_or("") {
        "fuel" => (17, 90), "hospital" => (18, 95), "pharmacy" => (19, 60), "parking" => (20, 50), "place_of_worship" => (21, 55),
        "school" | "university" | "college" => (22, 50), "restaurant" | "fast_food" => (23, 35), "cafe" => (24, 32),
        "bank" | "atm" => (25, 30), "police" => (26, 70), "bus_station" => (27, 80), "charging_station" => (28, 70), _ => (0, 0),
    };
    if c.0 > 0 { return Some((c.0, c.1, 14)); }
    match tag(t, "tourism").unwrap_or("") {
        "hotel" => return Some((30, 45, 14)), "museum" | "attraction" => return Some((31, 65, 14)), _ => {}
    }
    match tag(t, "shop").unwrap_or("") {
        "" => None, "mall" => Some((32, 85, 14)), "supermarket" => Some((32, 45, 14)), _ => Some((33, 15, 14)),
    }
}

/// Deniz: hazir su poligonlari (EPSG:4326 shapefile)
fn sea(path: &str) -> Vec<Poly> {
    let d = std::fs::read(path).unwrap();
    let f = |o: usize| f64::from_le_bytes(d[o..o + 8].try_into().unwrap());
    let i = |o: usize| i32::from_le_bytes(d[o..o + 4].try_into().unwrap()) as usize;
    let (mut at, mut out) = (100, Vec::new());
    while at + 8 < d.len() {
        let len = i32::from_be_bytes(d[at + 4..at + 8].try_into().unwrap()) as usize * 2;
        let r = at + 8;
        at = r + len;
        if i(r) != 5 || f(r + 20) < 22.0 || f(r + 4) > 48.0 || f(r + 28) < 33.0 || f(r + 12) > 47.5 { continue; }
        let (np, n) = (i(r + 36), i(r + 40));
        let pts = r + 44 + np * 4;
        let rings: Vec<Vec<Pt>> = (0..np).map(|k| {
            let end = if k + 1 < np { i(r + 44 + (k + 1) * 4) } else { n };
            let mut v: Vec<Pt> = (i(r + 44 + k * 4) + 1..end).map(|q| project(f(pts + q * 16), f(pts + q * 16 + 8))).collect();
            v.dedup();
            v
        }).filter(|v| v.len() > 2).collect();
        if !rings.is_empty() { out.push(Poly { class: fc::WATER, min: 6, rings }); }
    }
    out
}

/// Karsilastirma icin sade ad
fn plain(s: &str) -> String {
    s.chars().flat_map(char::to_lowercase).filter_map(|c| Some(match c { 'ç' => 'c', 'ğ' => 'g', 'ı' => 'i', 'ö' => 'o', 'ş' => 's', 'ü' => 'u', 'â' => 'a', 'î' => 'i', 'û' => 'u', c if c.is_alphanumeric() || c == ' ' => c, _ => return None })).collect()
}
/// Siniri cizilmis ama ad noktasi olmayan mahalleler
fn quarters(osm: &Osm, labels: &mut Vec<Label>) {
    let mut have: HashMap<String, Vec<Pt>> = HashMap::new();
    let key = |n: &str| plain(n.trim_end_matches(" Mahallesi").trim_end_matches(" Mah.").trim_end_matches(" Köyü"));
    for l in labels.iter().filter(|l| l.class < 16) { have.entry(key(&l.name)).or_default().push(l.pos); }
    let new: Vec<Label> = osm.rels.par_iter().filter(|r| tag(&r.tags, "boundary") == Some("administrative") && tag(&r.tags, "admin_level") == Some("8")).filter_map(|r| {
        let n = name(&r.tags)?;
        let ring = osm.rings(r).0.into_iter().max_by_key(|x| x.len()).filter(|x| x.len() > 3)?;
        if have.get(&key(n)).is_some_and(|v| v.iter().any(|p| contains(&ring, *p))) { return None; }
        let b = Rect::of(&ring);
        // Agirlik merkezi; hilal bicimli alanda disarida kalirsa etiket konmaz
        let (mut s, mut x, mut y) = (0.0, 0.0, 0.0);
        for i in 0..ring.len() {
            let (p, q) = (ring[i], ring[(i + 1) % ring.len()]);
            let (px, py, qx, qy) = ((p.0 as i64 - b.x0) as f64, (p.1 as i64 - b.y0) as f64, (q.0 as i64 - b.x0) as f64, (q.1 as i64 - b.y0) as f64);
            let k = px * qy - qx * py;
            s += k; x += (px + qx) * k; y += (py + qy) * k;
        }
        let c = ((x / (3.0 * s)) as i64 + b.x0, (y / (3.0 * s)) as i64 + b.y0);
        let c = (c.0 as i32, c.1 as i32);
        (s != 0.0 && contains(&ring, c)).then(|| Label { class: 4, rank: 100, min: 14, pos: c, name: n.trim_end_matches(" Mahallesi").into() })
    }).collect();
    labels.extend(new);
}
/// Adreslerde gecen mahalleler (tools/mahalleler.py ve OSM adres etiketleri). Ilce sinirinin icindeki kayitlar gruplanir,
/// adres o ilceyi/ili anmiyorsa sayilmaz; etiket, gercek bir adresin uzerine (grubun ortasindakine) konur.
fn addressed(osm: &Osm, path: Option<String>, labels: &mut Vec<Label>) {
    let admin = search::Admin::new(osm);
    let key = |n: &str| plain(n.trim_end_matches(" Mahallesi").trim_end_matches(" Mah.").trim_end_matches(" Mah").trim_end_matches(" Köyü")).replace(' ', "");
    // ad, yer, adres metni (None: OSM etiketi, dogrudan guvenilir)
    let mut rows: Vec<(String, Pt, Option<String>)> = vec![];
    if let Some(p) = path { for r in std::fs::read_to_string(p).unwrap().lines() {
        let f: Vec<&str> = r.split('\t').collect();
        rows.push((f[0].into(), project(f[2].parse().unwrap(), f[1].parse().unwrap()), Some(f[3].into())));
    } }
    let of = |t: &Tags| ["addr:neighbourhood", "addr:quarter", "addr:suburb"].iter().find_map(|k| tag(t, k)).map(str::trim)
        .filter(|n| (3..40).contains(&n.chars().count()) && !n.contains([',', ';', '/']) && n.chars().any(char::is_lowercase)).map(|n| n.trim_end_matches(" Mahallesi").trim_end_matches(" Mah.").trim_end_matches(" Mah").to_string());
    rows.extend(osm.nodes.iter().filter_map(|n| Some((of(&n.tags)?, n.pos, None))));
    rows.extend(osm.ways.iter().filter_map(|w| Some((of(&w.tags)?, osm.pos(w.refs[0])?, None))));
    let placed: Vec<Option<(u32, bool, bool)>> = rows.par_iter().map(|(_, p, text)| {
        let [_, d, c] = admin.at(*p);
        let d = d?;
        let Some(t) = text else { return Some((d, true, true)) };
        let has = |n: &str| t.contains(&plain(n.trim_end_matches(" Merkez")));
        // Merkez ilcede ilin adi yeter
        Some((d, has(admin.name(d)), c.is_some_and(|c| has(admin.name(c)))))
    }).collect();
    let mut groups: HashMap<(u32, String), Vec<(usize, bool)>> = HashMap::new();
    for (i, x) in placed.iter().enumerate() { if let Some((d, strong, weak)) = x { if *strong || *weak { groups.entry((*d, key(&rows[i].0))).or_default().push((i, *strong)); } } }
    let mut have: HashMap<String, Vec<Pt>> = HashMap::new();
    for l in labels.iter().filter(|l| (2..=5).contains(&l.class)) { have.entry(key(&l.name)).or_default().push(l.pos); }
    let mut new: Vec<Label> = groups.into_par_iter().filter_map(|((d, k), v)| {
        // Ortanca, uzaktakiler (yanlis konumlu kayitlar) atilir
        let mid = |v: &[(usize, bool)]| { let m = |f: &dyn Fn(Pt) -> i32| { let mut x: Vec<i32> = v.iter().map(|i| f(rows[i.0].1)).collect(); x.sort(); x[x.len() / 2] }; (m(&|p| p.0), m(&|p| p.1)) };
        let far = |a: Pt, b: Pt| carharita::data::distance(a, b);
        let m = mid(&v);
        let near: Vec<(usize, bool)> = v.iter().copied().filter(|i| far(rows[i.0].1, m) < 2000.0).collect();
        // Ayni yerdeki tekrar kayit tek sayilir
        let mut spots: Vec<Pt> = near.iter().map(|i| (rows[i.0].1 .0 >> 10, rows[i.0].1 .1 >> 10)).collect();
        spots.sort(); spots.dedup();
        if near.len() * 2 < v.len() || !(near.iter().any(|i| i.1) || spots.len() >= 3) { return None; }
        let m = mid(&near);
        let best = near.iter().min_by(|a, b| far(rows[a.0].1, m).total_cmp(&far(rows[b.0].1, m)).then(rows[a.0].1.cmp(&rows[b.0].1)))?;
        let (name, pos, _) = &rows[best.0];
        // Haritada zaten var mi? (ayni ilcede ayni ad)
        if have.get(&k).is_some_and(|h| h.iter().any(|p| far(*p, *pos) < 1500.0 || admin.at(*p)[1] == Some(d))) { return None; }
        Some(Label { class: 4, rank: 105, min: 14, pos: *pos, name: name.clone() })
    }).collect();
    new.sort_by(|a, b| a.pos.cmp(&b.pos).then(a.name.cmp(&b.name)));
    labels.extend(new);
}
/// Ek binalar (tools/binalar.py): yalnizca Turkiye icinde ve haritada bina olmayan yerde.
fn buildings(osm: &Osm, path: &str, polys: &[Poly]) -> Vec<Poly> {
    let d = std::fs::read(path).unwrap();
    let u = |o: usize| u32::from_le_bytes(d[o..o + 4].try_into().unwrap()) as usize;
    let f = |o: usize| f64::from_le_bytes(d[o..o + 8].try_into().unwrap());
    // WKB: 1 bayt sira, tur, halka sayisi, [nokta sayisi, noktalar]; ic avlular atilir
    let (mut at, mut rings) = (0, Vec::<(usize, usize)>::new());
    fn skip(u: &dyn Fn(usize) -> usize, at: &mut usize, rings: &mut Vec<(usize, usize)>) {
        let kind = u(*at + 1);
        let n = u(*at + 5);
        *at += 9;
        match kind {
            3 => for k in 0..n { let c = u(*at); if k == 0 { rings.push((*at + 4, c)); } *at += 4 + c * 16; },
            6 => for _ in 0..n { skip(u, at, rings) },
            _ => panic!("beklenmeyen WKB turu {kind}"),
        }
    }
    while at < d.len() { skip(&u, &mut at, &mut rings); }
    const CELL: u32 = 8; // ~4 m
    let have: std::collections::HashSet<(i32, i32)> = polys.par_iter().filter(|p| p.class == fc::BUILDING).flat_map_iter(|p| {
        let b = Rect::of(&p.rings[0]);
        // Buyuk yapida orta, kucukte tum kutu isaretlenir
        let (x0, x1, y0, y1) = (b.x0 >> CELL, b.x1 >> CELL, b.y0 >> CELL, b.y1 >> CELL);
        (x0..=x1.min(x0 + 60)).flat_map(move |x| (y0..=y1.min(y0 + 60)).map(move |y| (x as i32, y as i32)))
    }).collect();
    let admin = search::Admin::new(osm);
    // Ulke denetimi ~400 m'lik hucreyle
    let cells: std::collections::HashSet<(i32, i32)> = rings.par_iter().map(|&(o, _)| { let p = project(f(o), f(o + 8)); (p.0 >> 15, p.1 >> 15) }).collect();
    let home: std::collections::HashSet<(i32, i32)> = cells.into_par_iter().filter(|c| admin.at((c.0 << 15 | 1 << 14, c.1 << 15 | 1 << 14))[2].is_some()).collect();
    rings.par_iter().filter_map(|&(o, n)| {
        let mut p: Vec<Pt> = (0..n.saturating_sub(1)).map(|i| project(f(o + i * 16), f(o + i * 16 + 8))).collect();
        p.dedup();
        if p.len() < 3 || !home.contains(&(p[0].0 >> 15, p[0].1 >> 15)) { return None; }
        let b = Rect::of(&p);
        if have.contains(&(((b.x0 + b.x1) / 2 >> CELL) as i32, ((b.y0 + b.y1) / 2 >> CELL) as i32)) { return None; }
        Some(Poly { class: fc::BUILDING, min: 14, rings: vec![p] })
    }).collect()
}
/// Ek yer listesi (tools/yerler.py): OSM'de ya da listede zaten olan yer atlanir.
fn extra(path: &str, labels: &mut Vec<Label>) {
    const CELL: u32 = 15; // ~400 m
    let mut grid: HashMap<(i32, i32), Vec<(u8, Pt, String)>> = HashMap::new();
    for l in labels.iter().filter(|l| l.class >= 16) { grid.entry((l.pos.0 >> CELL, l.pos.1 >> CELL)).or_default().push((l.class, l.pos, plain(&l.name))); }
    for row in std::fs::read_to_string(path).unwrap().lines() {
        let f: Vec<&str> = row.split('\t').collect();
        let (class, rank, pos, key) = (f[0].parse::<u8>().unwrap(), f[1].parse().unwrap(), project(f[3].parse().unwrap(), f[2].parse().unwrap()), plain(f[4]));
        // Tek olan yerlerde (okul, cami, hastane...) yakin ayni tur yeter; dukkanlarda ad da benzemeli
        let single = !matches!(class, 23 | 24 | 25 | 32 | 34);
        let same = |o: &(u8, Pt, String)| {
            let d = carharita::data::distance(o.1, pos);
            let alike = o.2 == key || key.split(' ').any(|w| w.len() > 3 && o.2.split(' ').next() == Some(w)) || o.2.split(' ').any(|w| w.len() > 3 && key.split(' ').next() == Some(w));
            d < 350.0 && o.2 == key || d < 150.0 && alike || o.0 == class && d < if single { 60.0 } else { 12.0 }
        };
        let c = (pos.0 >> CELL, pos.1 >> CELL);
        if (-1..=1).any(|x| (-1..=1).any(|y| grid.get(&(c.0 + x, c.1 + y)).is_some_and(|v| v.iter().any(same)))) { continue; }
        grid.entry(c).or_default().push((class, pos, key));
        labels.push(Label { class, rank, min: 14, pos, name: f[4].into() });
    }
}

type Piece = (u64, Item);
enum Item { Fill(u8, Vec<Vec<Pt>>), Line(u8, u8, Vec<Pt>), Street(u8, Vec<Pt>, String), Label(usize) }
/// kind 0: temel, 1: binalar (yalnizca yakinken okunur)
fn key(z: u32, kind: u64, x: u32, y: u32) -> u64 { (z as u64) << 56 | kind << 48 | (x as u64) << 24 | y as u64 }

/// Geometriyi dortlu agacla hedef seviyenin karolarina dagitir.
fn descend<G>(g: G, bb: Rect, z: u32, x: u32, y: u32, target: u32, clip: &dyn Fn(&G, &Rect) -> Option<G>, bounds: &dyn Fn(&G) -> Rect, emit: &mut dyn FnMut(u32, u32, G)) {
    let g = if bb.inside(&tile_rect(z, x, y)) { g } else { match clip(&g, &tile_rect(z, x, y)) { Some(g) => g, None => return } };
    if z == target { return emit(x, y, g); }
    let bb = bounds(&g);
    let kids: Vec<_> = [(0, 0), (1, 0), (0, 1), (1, 1)].iter().map(|(a, b)| (x * 2 + a, y * 2 + b)).filter(|&(a, b)| tile_rect(z + 1, a, b).hits(&bb)).collect();
    for (a, b) in kids {
        if let Some(c) = clip(&g, &tile_rect(z + 1, a, b)) { let bb = bounds(&c); descend(c, bb, z + 1, a, b, target, clip, bounds, emit); }
    }
}
/// Kutuyu tamamen iceren en derin karo; sinirda komsulari kacirmamak icin tampon hesaba katilir.
fn start(bb: &Rect, target: u32) -> (u32, u32, u32) {
    for z in (1..=target).rev() {
        let s = WORLD_BITS - z;
        let b = (1i64 << s) / 32;
        let (x, y) = ((bb.x0 - b) >> s, (bb.y0 - b) >> s);
        if x == (bb.x1 + b) >> s && y == (bb.y1 + b) >> s && x >= 0 && y >= 0 { return (z, x as u32, y as u32); }
    }
    (0, 0, 0)
}

fn poly_pieces(p: &Poly, z: u32, out: &mut Vec<Piece>) {
    let unit = (1i64 << (WORLD_BITS - z - tile::EXTENT_BITS)) as f64;
    let min_area = if z == 14 { 0.0 } else { (if p.class == fc::WATER { 24.0 * 24.0 } else { 40.0 * 40.0 }) * unit * unit };
    if area(&p.rings[0]).abs() < min_area { return; }
    let tol = unit * if z == 14 { 1.0 } else { 6.0 };
    let rings: Vec<Vec<Pt>> = p.rings.iter().enumerate()
        .filter(|(i, r)| *i == 0 || area(r).abs() >= min_area)
        .map(|(_, r)| simplify_ring(r, tol)).filter(|r| r.len() > 2).collect();
    if rings.is_empty() { return; }
    let bb = Rect::of(&rings[0]);
    let (sz, sx, sy) = start(&bb, z);
    let kind = (p.class == fc::BUILDING) as u64;
    descend(rings, bb, sz, sx, sy, z,
        &|g, r| { let o = clip_ring(&g[0], r); if o.is_empty() { return None; }
            let mut v = vec![o]; v.extend(g[1..].iter().map(|h| clip_ring(h, r)).filter(|h| !h.is_empty())); Some(v) },
        &|g| Rect::of(&g[0]),
        &mut |x, y, g| out.push((key(z, kind, x, y), Item::Fill(p.class, g))));
}
fn line_pieces(pts: Vec<Pt>, z: u32, emit: &mut dyn FnMut(u32, u32, Vec<Pt>)) {
    if pts.len() < 2 { return; }
    let bb = Rect::of(&pts);
    let (sz, sx, sy) = start(&bb, z);
    descend(vec![pts], bb, sz, sx, sy, z,
        &|g, r| { let v: Vec<_> = g.iter().flat_map(|l| clip_line(l, r)).collect(); (!v.is_empty()).then_some(v) },
        &|g| { let mut b = Rect::of(&g[0]); for l in &g[1..] { let c = Rect::of(l); b = Rect { x0: b.x0.min(c.x0), y0: b.y0.min(c.y0), x1: b.x1.max(c.x1), y1: b.y1.max(c.y1) }; } b },
        &mut |x, y, g| for l in g { emit(x, y, l) });
}

fn shrink(g: Vec<Vec<Pt>>, unit: i64, out: &mut Vec<Vec<Vec<Pt>>>) {
    let b = Rect::of(&g[0]);
    if g.iter().map(Vec::len).sum::<usize>() < 600 && g.len() < 30 || (b.x1 - b.x0).max(b.y1 - b.y0) < 64 * unit { out.push(g); return; }
    let (mx, my) = ((b.x0 + b.x1) / 2, (b.y0 + b.y1) / 2);
    // Parcalar 1 birim ust uste biner: aralarinda kil payi cizgi gorunmez.
    for q in [Rect { x1: mx + unit, y1: my + unit, ..b }, Rect { x0: mx, y1: my + unit, ..b }, Rect { x1: mx + unit, y0: my, ..b }, Rect { x0: mx, y0: my, ..b }] {
        let o = clip_ring(&g[0], &q);
        if o.is_empty() { continue; }
        let mut v = vec![o];
        v.extend(g[1..].iter().map(|h| clip_ring(h, &q)).filter(|h| !h.is_empty()));
        shrink(v, unit, out);
    }
}

fn encode(z: u32, x: u32, y: u32, items: &[Piece], labels: &[Label]) -> Vec<u8> {
    let mut o = Vec::new();
    let loc = |p: &Pt| tile::local(*p, z, x, y);
    let mut fills: Vec<(&u8, &Vec<Vec<Pt>>)> = items.iter().filter_map(|(_, i)| if let Item::Fill(c, g) = i { Some((c, g)) } else { None }).collect();
    fills.sort_by_key(|f| *f.0);
    for group in fills.chunk_by(|a, b| a.0 == b.0) {
        let (mut v, mut idx): (Vec<(i32, i32)>, Vec<u32>) = (vec![], vec![]);
        // Kulak kesme buyuk/cok delikli alanlarda karesel yavaslar: once kareler halinde bol.
        let small: Vec<Vec<Vec<Pt>>> = group.iter().flat_map(|(_, g)| { let mut v = vec![]; shrink((*g).clone(), 1i64 << (WORLD_BITS - z - tile::EXTENT_BITS), &mut v); v }).collect();
        for rings in &small {
            let (mut flat, mut holes, mut pts) = (vec![], vec![], vec![]);
            for (k, r) in rings.iter().enumerate() {
                let mut q: Vec<(i32, i32)> = r.iter().map(loc).collect();
                q.dedup();
                while q.len() > 1 && q[0] == q[q.len() - 1] { q.pop(); }
                if q.len() < 3 { if k == 0 { break } else { continue } }
                if k > 0 { holes.push(pts.len()); }
                for p in &q { flat.push(p.0 as f64); flat.push(p.1 as f64); }
                pts.extend(q);
            }
            if pts.len() < 3 || pts.len() > 65535 { continue; }
            let t0 = Instant::now();
            let Ok(tri) = earcutr::earcut(&flat, &holes, 2) else { continue };
            slow("ucgenleme", t0, || format!("sinif {} nokta {} delik {}", group[0].0, pts.len(), holes.len()));
            if v.len() + pts.len() > 65535 { tile::fill(&mut o, *group[0].0, &v, &idx); v.clear(); idx.clear(); }
            idx.extend(tri.iter().map(|i| (*i + v.len()) as u32));
            v.extend(pts);
        }
        if !idx.is_empty() { tile::fill(&mut o, *group[0].0, &v, &idx); }
    }
    let t1 = Instant::now();
    let mut ls: Vec<(u8, u8, Vec<(i32, i32)>)> = items.iter().filter_map(|(_, i)| if let Item::Line(c, f, p) = i {
        let mut q: Vec<_> = p.iter().map(loc).collect();
        q.dedup();
        (q.len() > 1).then_some((*c, *f, q))
    } else { None }).collect();
    ls.sort_by_key(|l| (l.0, l.1));
    for g in ls.chunk_by(|a, b| (a.0, a.1) == (b.0, b.1)) {
        tile::lines(&mut o, g[0].0, g[0].1, &g.iter().map(|l| l.2.clone()).collect::<Vec<_>>());
    }
    // Ayni adin karodaki en uzun parcasi yeter.
    let len = |p: &[Pt]| p.windows(2).map(|w| ((w[0].0 - w[1].0) as f64).hypot((w[0].1 - w[1].1) as f64)).sum::<f64>();
    let mut best: HashMap<(&str, bool), (u8, &Vec<Pt>, f64)> = HashMap::new();
    for (_, i) in items.iter() {
        if let Item::Street(c, p, n) = i {
            let l = len(p);
            let e = best.entry((n, *c >= REF)).or_insert((*c, p, 0.0));
            if l > e.2 { *e = (*c, p, l); }
        }
    }
    let mut streets: Vec<_> = best.into_iter().collect();
    streets.sort_by(|a, b| b.1 .0.cmp(&a.1 .0).then(b.1 .2.total_cmp(&a.1 .2)).then(a.0.cmp(&b.0)));
    for ((n, _), (c, p, l)) in streets {
        let mut q: Vec<_> = p.iter().map(loc).collect();
        q.dedup();
        if q.len() < 2 { continue; }
        let units = l / (1i64 << (WORLD_BITS - z - tile::EXTENT_BITS)) as f64;
        tile::line_label(&mut o, c, (units / 64.0).min(255.0) as u8, &q, n);
    }
    slow("cizgi+sokak", t1, || format!("z{z} {x} {y}"));
    let mut lb: Vec<&Label> = items.iter().filter_map(|(_, i)| if let Item::Label(k) = i { Some(&labels[*k]) } else { None }).collect();
    lb.sort_by(|a, b| b.rank.cmp(&a.rank).then(a.name.cmp(&b.name)));
    for l in lb { tile::label(&mut o, l.class, l.rank, loc(&l.pos), &l.name); }
    o
}

/// Paralelligi bozan dev parcalari gorunur kilar.
fn slow(what: &str, t: Instant, info: impl Fn() -> String) {
    let s = t.elapsed().as_secs_f32();
    if s > 3.0 { eprintln!("  yavas {what}: {s:.0}s {}", info()); }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let ([_, pbf, shp, out] | [_, pbf, shp, out, _]) = &a[..] else { panic!("kullanim: packer <pbf> <water.shp> <cikti.chm> [ek klasoru: yerler.tsv, mahalleler.tsv, binalar.bin]") };
    let more = |n: &str| a.get(4).map(|d| format!("{d}/{n}")).filter(|p| std::path::Path::new(p).exists());
    let t = Instant::now();
    let osm: &'static Osm = Box::leak(Box::new(Osm::load(pbf)));
    let route = std::thread::spawn(move || packer::route::build(osm));
    eprintln!("[{:.0}s] okundu: {} yol, {} iliski", t.elapsed().as_secs_f32(), osm.ways.len(), osm.rels.len());

    // Sinirlar: iliskideki yollarin en ust duzeyi kullanilir.
    let mut border: HashMap<i64, u8> = HashMap::new();
    for r in osm.rels.iter().filter(|r| tag(&r.tags, "boundary") == Some("administrative")) {
        let c = match tag(&r.tags, "admin_level") { Some("2") => lc::COUNTRY, Some("4") => lc::PROVINCE, _ => continue };
        for m in r.members.iter().filter(|m| m.kind == 1) { let e = border.entry(m.id).or_insert(c); *e = (*e).max(c); }
    }
    let lines: Vec<Line> = osm.ways.par_iter().flat_map_iter(|w| {
        let t = &w.tags;
        let flags = tag(t, "bridge").is_some_and(|b| b != "no") as u8 | (tag(t, "tunnel").is_some_and(|b| b != "no") as u8) << 1;
        let mut v = Vec::new();
        let mut add = |class, min, name: &str, num: &str| v.push(Line { class, flags, min, refs: w.refs.clone(), name: name.into(), num: num.into() });
        if w.refs.len() < 2 { return v; }
        if let Some((c, m)) = road(t).filter(|_| tag(t, "area") != Some("yes")) {
            add(c, m, name(t).unwrap_or(""), if c >= lc::SECONDARY && c != lc::LINK { tag(t, "ref").unwrap_or("").split(';').next().unwrap().trim() } else { "" });
        }
        match tag(t, "railway") { Some("rail") if tag(t, "service").is_none() => add(lc::RAIL, 10, "", ""), Some("rail" | "light_rail" | "subway" | "tram") => add(lc::RAIL, 14, "", ""), _ => {} }
        match tag(t, "waterway") { Some("river") => add(lc::RIVER, 8, name(t).unwrap_or(""), ""), Some("canal") => add(lc::RIVER, 12, "", ""), Some("stream") => add(lc::STREAM, 14, "", ""), _ => {} }
        if tag(t, "aeroway") == Some("runway") { add(lc::RUNWAY, 10, "", ""); }
        if let Some(&c) = border.get(&w.id).filter(|_| tag(t, "maritime") != Some("yes")) { add(c, 6, "", ""); }
        v
    }).collect();

    let mut polys: Vec<Poly> = osm.ways.par_iter().filter(|w| w.refs.len() > 3 && w.refs[0] == w.refs[w.refs.len() - 1]).filter_map(|w| {
        let (class, min) = fill_class(&w.tags)?;
        let mut p = osm.line(w);
        if p.len() > 1 && p[0] == p[p.len() - 1] { p.pop(); }
        (p.len() > 2).then(|| Poly { class, min, rings: vec![p] })
    }).collect();
    polys.par_extend(osm.rels.par_iter().filter(|r| tag(&r.tags, "type") == Some("multipolygon")).flat_map_iter(|r| {
        let Some((class, min)) = fill_class(&r.tags) else { return vec![] };
        let (outer, inner) = osm.rings(r);
        let mut v: Vec<Poly> = outer.into_iter().map(|o| Poly { class, min, rings: vec![o] }).collect();
        for h in inner { if let Some(p) = v.iter_mut().find(|p| contains(&p.rings[0], h[0])) { p.rings.push(h); } }
        v
    }));
    let sea = sea(shp);
    eprintln!("[{:.0}s] {} cizgi, {} alan, {} deniz parcasi", t.elapsed().as_secs_f32(), lines.len(), polys.len(), sea.len());
    polys.extend(sea);
    if let Some(p) = more("binalar.bin") {
        let v = buildings(osm, &p, &polys);
        eprintln!("[{:.0}s] {} ek bina", t.elapsed().as_secs_f32(), v.len());
        polys.extend(v);
    }

    let mut labels: Vec<Label> = osm.nodes.par_iter().filter_map(|n| {
        let (class, rank, min) = label_class(&n.tags)?;
        Some(Label { class, rank, min, pos: n.pos, name: name(&n.tags)?.into() })
    }).collect();
    labels.par_extend(osm.ways.par_iter().filter_map(|w| {
        let (class, rank, min) = label_class(&w.tags)?;
        let n = name(&w.tags)?;
        let b = Rect::of(&osm.line(w));
        (class >= 16 && b.x0 <= b.x1).then(|| Label { class, rank, min, pos: (((b.x0 + b.x1) / 2) as i32, ((b.y0 + b.y1) / 2) as i32), name: n.into() })
    }));
    let known = labels.len();
    quarters(osm, &mut labels);
    let areas = labels.len() - known;
    addressed(osm, more("mahalleler.tsv"), &mut labels);
    let told = labels.len() - known - areas;
    if let Some(p) = more("yerler.tsv") { extra(&p, &mut labels); }
    eprintln!("[{:.0}s] {} etiket ({areas} mahalle sinirdan, {told} mahalle adreslerden, {} yer ek kaynaktan)", t.elapsed().as_secs_f32(), labels.len(), labels.len() - known - areas - told);

    let entries = labels.iter().map(|l| search::Entry { name: l.name.clone(), class: l.class, rank: l.rank, pos: l.pos }).collect();
    let mut streets: Vec<(usize, search::Entry)> = lines.par_iter().filter(|l| l.class >= lc::SERVICE && !l.name.is_empty()).filter_map(|l| {
        let pos = osm.pos(l.refs[l.refs.len() / 2])?;
        Some((l.refs.len(), search::Entry { name: l.name.clone(), class: 128 + l.class, rank: 30 + (l.class - lc::SERVICE) * 7, pos }))
    }).collect();
    streets.par_sort_by(|a, b| (b.1.rank, b.0).cmp(&(a.1.rank, a.0)).then(a.1.pos.cmp(&b.1.pos)));
    let find = std::thread::spawn(move || search::build(osm, entries, streets.into_iter().map(|s| s.1).collect()));

    let mut f = std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(out).unwrap());
    f.write_all(&[0u8; 64]).unwrap();
    let (mut off, mut index) = (64u64, Vec::<(u64, u64, u32)>::new());
    // Gelistirme icin: PACK_LEVELS=12 gibi yalnizca secili seviyeler
    let only: Option<Vec<u32>> = std::env::var("PACK_LEVELS").ok().map(|v| v.split(',').map(|x| x.parse().unwrap()).collect());
    for z in LEVELS.into_iter().filter(|z| only.as_ref().map_or(true, |o| o.contains(z))) {
        let unit = (1i64 << (WORLD_BITS - z - tile::EXTENT_BITS)) as f64;
        // Uzak seviyelerde kisa yollar once birlestirilir ki sadelestirme ise yarasin.
        let mut groups: HashMap<(u8, u8), Vec<&[i64]>> = HashMap::new();
        for l in lines.iter().filter(|l| l.min <= z) { groups.entry((l.class, if z < 12 { 0 } else { l.flags })).or_default().push(&l.refs); }
        let mut pieces: Vec<Piece> = groups.into_par_iter().flat_map(|((c, fl), ways)| {
            let chains: Vec<Vec<i64>> = if z < 14 { join(&ways) } else { ways.iter().map(|w| w.to_vec()).collect() };
            chains.into_par_iter().flat_map_iter(move |r| [(c, fl, r)]).collect::<Vec<_>>()
        }).flat_map_iter(|(c, fl, r)| {
            let mut p: Vec<Pt> = r.iter().filter_map(|&i| osm.pos(i)).collect();
            p.dedup();
            let mut v = Vec::new();
            line_pieces(simplify(&p, unit * if z == 14 { 1.0 } else { 5.0 }), z, &mut |x, y, l| v.push((key(z, 0, x, y), Item::Line(c, fl, l))));
            v
        }).collect();
        if z >= 8 {
            pieces.par_extend(lines.par_iter().filter(|l| l.min <= z && (z == 14 && !l.name.is_empty() || !l.num.is_empty())).flat_map_iter(|l| {
                let mut p: Vec<Pt> = l.refs.iter().filter_map(|&i| osm.pos(i)).collect();
                p.dedup();
                let mut v = Vec::new();
                line_pieces(simplify(&p, unit * 4.0), z, &mut |x, y, g| {
                    if !l.num.is_empty() { v.push((key(z, 0, x, y), Item::Street(l.class + REF, g.clone(), l.num.clone()))); }
                    if z == 14 && !l.name.is_empty() { v.push((key(z, 0, x, y), Item::Street(l.class, g, l.name.clone()))); }
                });
                v
            }));
        }
        pieces.par_extend(polys.par_iter().filter(|p| p.min <= z).flat_map_iter(|p| {
            let (t0, mut v) = (Instant::now(), Vec::new());
            poly_pieces(p, z, &mut v);
            slow("alan bolme", t0, || format!("sinif {} halka {} nokta {}", p.class, p.rings.len(), p.rings.iter().map(Vec::len).sum::<usize>()));
            v
        }));
        eprintln!("[{:.0}s] z{z}: {} parca", t.elapsed().as_secs_f32(), pieces.len());
        pieces.par_extend(labels.par_iter().enumerate().filter(|(_, l)| l.min <= z).map(|(i, l)| {
            let s = WORLD_BITS - z;
            (key(z, 0, (l.pos.0 >> s) as u32, (l.pos.1 >> s) as u32), Item::Label(i))
        }));
        pieces.par_sort_by_key(|p| p.0);
        eprintln!("[{:.0}s] z{z}: siralandi", t.elapsed().as_secs_f32());
        let mut ranges = Vec::new();
        let mut a = 0;
        while a < pieces.len() {
            let b = a + pieces[a..].partition_point(|p| p.0 == pieces[a].0);
            ranges.push((a, b));
            a = b;
        }
        let tiles: Vec<(u64, Vec<u8>, usize)> = ranges.into_par_iter().with_max_len(1).map(|(a, b)| {
            let c = &pieces[a..b];
            let k = c[0].0;
            let (t0, n) = (Instant::now(), c.len());
            let raw = encode(z, (k >> 24 & 0xff_ffff) as u32, (k & 0xff_ffff) as u32, c, &labels);
            slow("karo", t0, || format!("{k:x} {n} parca, ham {} KB", raw.len() / 1024));
            let mut e = DeflateEncoder::new(Vec::new(), Compression::best());
            e.write_all(&raw).unwrap();
            (k, e.finish().unwrap(), raw.len())
        }).filter(|t| t.2 > 0).collect();
        for kind in 0..2 {
            let s: Vec<_> = tiles.iter().filter(|t| t.0 >> 48 & 0xff == kind).collect();
            if let Some(m) = s.iter().max_by_key(|t| t.2) {
                eprintln!("[{:.0}s] z{z}/{kind}: {} karo, {:.1} MB, en buyuk ham {} KB", t.elapsed().as_secs_f32(), s.len(), s.iter().map(|t| t.1.len()).sum::<usize>() as f64 / 1e6, m.2 / 1024);
            }
        }
        for (k, d, _) in tiles { f.write_all(&d).unwrap(); index.push((k, off, d.len() as u32)); off += d.len() as u64; }
    }
    for (k, o, l) in &index { f.write_all(&k.to_le_bytes()).unwrap(); f.write_all(&o.to_le_bytes()).unwrap(); f.write_all(&l.to_le_bytes()).unwrap(); }
    // Ek bolumler mmap ile okunur: 64 KB hizali.
    let mut end = off + index.len() as u64 * 20;
    let mut table = vec![];
    for s in [find.join().unwrap(), route.join().unwrap()] {
        let at = end.next_multiple_of(65536);
        f.write_all(&vec![0; (at - end) as usize]).unwrap();
        f.write_all(&s).unwrap();
        table.push((at, s.len() as u64));
        end = at + s.len() as u64;
    }
    assert!(end < 1 << 31, "dosya 2 GB sinirini asti");
    f.flush().unwrap();
    // Baslik en son: yarim kalan dosya gecerli sayilmaz.
    use std::os::windows::fs::FileExt;
    let mut h = Vec::new();
    h.extend(b"CHM1"); h.extend(2u32.to_le_bytes()); h.extend(off.to_le_bytes()); h.extend((index.len() as u32).to_le_bytes()); h.resize(24, 0);
    for (a, l) in table { h.extend(a.to_le_bytes()); h.extend(l.to_le_bytes()); }
    h.resize(64, 0);
    f.get_ref().seek_write(&h, 0).unwrap();
    eprintln!("[{:.0}s] bitti: {:.1} MB, {} karo", t.elapsed().as_secs_f32(), end as f64 / 1e6, index.len());
}
