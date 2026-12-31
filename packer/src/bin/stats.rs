//! Paket bicimini secmek icin Turkiye verisini sayar.
use osmpbf::{Element, ElementReader};
use std::collections::HashMap;

type Counts = HashMap<String, (u64, u64)>; // adet, nokta/uye sayisi

fn add(c: &mut Counts, k: String, n: u64) {
    let e = c.entry(k).or_default();
    e.0 += 1;
    e.1 += n;
}

fn main() {
    let path = std::env::args().nth(1).expect("kullanim: stats <dosya.osm.pbf>");
    let count = |kind: &str, tags: &mut dyn Iterator<Item = (&str, &str)>, n: u64| {
        let mut c = Counts::new();
        add(&mut c, format!("{kind} TOPLAM"), n);
        let (mut named, mut hw) = (false, false);
        for (k, v) in tags {
            match k {
                "highway" | "place" | "natural" | "landuse" | "waterway" | "railway" | "amenity" | "restriction" | "admin_level" => {
                    add(&mut c, format!("{kind} {k}={v}"), n);
                    hw |= k == "highway";
                }
                "building" | "maxspeed" | "addr:housenumber" | "addr:street" | "shop" | "tourism" | "toll" | "turn:lanes" | "oneway" | "ref" =>
                    add(&mut c, format!("{kind} {k}=*"), n),
                "name" => named = true,
                _ => {}
            }
        }
        if named { add(&mut c, format!("{kind} isimli"), n); }
        if named && hw { add(&mut c, format!("{kind} isimli highway"), n); }
        c
    };
    let total = ElementReader::from_path(&path).unwrap().par_map_reduce(
        |e| match e {
            Element::Node(n) => count("node", &mut n.tags(), 1),
            Element::DenseNode(n) => count("node", &mut n.tags(), 1),
            Element::Way(w) => count("way", &mut w.tags(), w.refs().len() as u64),
            Element::Relation(r) => count("rel", &mut r.tags(), r.members().len() as u64),
        },
        Counts::new,
        |mut a, b| {
            if a.len() < b.len() { return merge(b, a); }
            for (k, v) in b { let e = a.entry(k).or_default(); e.0 += v.0; e.1 += v.1; }
            a
        },
    ).unwrap();
    let mut rows: Vec<_> = total.into_iter().filter(|(_, v)| v.0 >= 300).collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1));
    for (k, (n, p)) in rows { println!("{n:>10} {p:>11}  {k}"); }
}

fn merge(mut a: Counts, b: Counts) -> Counts {
    for (k, v) in b { let e = a.entry(k).or_default(); e.0 += v.0; e.1 += v.1; }
    a
}
