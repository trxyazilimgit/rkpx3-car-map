//! Bir noktanin cevresinde OSM'de ne var: yakin <pbf> enlem boylam km
use packer::osm::{tag, Osm};
use std::collections::BTreeMap;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let f = |i: usize| a[i].parse::<f64>().unwrap();
    let osm = Osm::load(&a[1]);
    let c = packer::geom::project(f(3), f(2));
    let near = |p: (i32, i32)| carharita::data::distance(p, c) < f(4) * 1000.0;
    let mut roads: BTreeMap<String, (u32, u32)> = BTreeMap::new();
    for n in &osm.nodes { if near(n.pos) && tag(&n.tags, "name").is_some() { println!("nokta {:?}", n.tags); } }
    for w in &osm.ways {
        let Some(p) = w.refs.first().and_then(|r| osm.pos(*r)) else { continue };
        if !near(p) { continue; }
        if let Some(h) = tag(&w.tags, "highway") { let e = roads.entry(h.into()).or_default(); e.0 += 1; e.1 += tag(&w.tags, "name").is_some() as u32; if e.1 <= 4 && tag(&w.tags, "name").is_some() { println!("yol {:?}", w.tags); } }
        else if tag(&w.tags, "name").is_some() { println!("alan {:?}", w.tags); }
    }
    println!("yollar (toplam, isimli): {roads:?}");
    let (mut lv, mut named_only) = (BTreeMap::<String, u32>::new(), 0);
    let places: std::collections::HashSet<String> = osm.nodes.iter().filter(|n| tag(&n.tags, "place").is_some()).filter_map(|n| tag(&n.tags, "name")).map(|s| s.to_lowercase()).collect();
    for r in &osm.rels { if let Some(l) = tag(&r.tags, "admin_level") { *lv.entry(l.into()).or_default() += 1; if l == "8" || l == "10" { if let Some(n) = tag(&r.tags, "name") { named_only += !places.contains(&n.to_lowercase().replace(" mahallesi", "")) as u32; } }
        let (o, _) = osm.rings(r); if l != "2" && o.iter().any(|x| packer::geom::contains(x, c)) { println!("sinir {:?}", r.tags); } } }
    println!("sinir duzeyleri {lv:?}; nokta etiketi hic olmayan mahalle siniri {named_only}");
}
