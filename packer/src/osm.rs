//! PBF'yi bir kez okuyup dugumleri ve ilgili yollari bellege alir.
use crate::geom::{project, Pt};
use osmpbf::{BlobDecode, BlobReader, Element};
use rayon::prelude::*;
use std::collections::HashMap;

pub type Tags = Vec<(String, String)>;
pub fn tag<'a>(t: &'a Tags, k: &str) -> Option<&'a str> { t.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str()) }

pub struct Way { pub id: i64, pub refs: Vec<i64>, pub tags: Tags }
pub struct Rel { pub id: i64, pub tags: Tags, pub members: Vec<Member> }
pub struct Member { pub id: i64, pub role: String, pub kind: u8 } // 0 dugum, 1 yol, 2 iliski
pub struct TNode { pub id: i64, pub pos: Pt, pub tags: Tags }

#[derive(Default)]
pub struct Osm { ids: Vec<i64>, pos: Vec<Pt>, pub nodes: Vec<TNode>, pub ways: Vec<Way>, pub rels: Vec<Rel>, way_at: HashMap<i64, u32> }

/// Boyutu sismesin diye kullanilmayan etiketler atilir.
const KEYS: &[&str] = &["name", "name:tr", "highway", "place", "natural", "landuse", "leisure", "waterway", "railway",
    "amenity", "building", "boundary", "admin_level", "population", "ref", "bridge", "tunnel", "layer", "aeroway",
    "tourism", "shop", "type", "maxspeed", "oneway", "junction", "toll", "access", "motor_vehicle", "motorcar", "vehicle", "service",
    "addr:housenumber", "addr:street", "addr:neighbourhood", "addr:suburb", "addr:quarter", "restriction", "except", "destination", "exit_to", "historic", "area", "surface",
    "brand", "water", "man_made", "office", "capital", "lanes", "turn:lanes", "place_of_worship", "religion", "maritime", "route"];

fn pick<'a>(it: impl Iterator<Item = (&'a str, &'a str)>) -> Tags {
    it.filter(|(k, _)| KEYS.contains(k)).map(|(k, v)| (k.into(), v.into())).collect()
}

impl Osm {
    pub fn load(path: &str) -> Osm {
        let mut parts: Vec<Osm> = BlobReader::from_path(path).unwrap().par_bridge().filter_map(|b| {
            let BlobDecode::OsmData(block) = b.unwrap().decode().unwrap() else { return None };
            let mut o = Osm::default();
            block.for_each_element(|e| match e {
                Element::Node(n) => o.node(n.id(), n.lon(), n.lat(), pick(n.tags())),
                Element::DenseNode(n) => o.node(n.id(), n.lon(), n.lat(), pick(n.tags())),
                Element::Way(w) => o.ways.push(Way { id: w.id(), refs: w.refs().collect(), tags: pick(w.tags()) }),
                Element::Relation(r) => {
                    let tags = pick(r.tags());
                    if tags.is_empty() { return; }
                    let members = r.members().map(|m| Member {
                        id: m.member_id, role: m.role().unwrap_or("").into(),
                        kind: match m.member_type { osmpbf::RelMemberType::Node => 0, osmpbf::RelMemberType::Way => 1, _ => 2 },
                    }).collect();
                    o.rels.push(Rel { id: r.id(), tags, members });
                }
            });
            Some(o)
        }).collect();
        parts.par_sort_by_key(|p| (p.ids.first().copied().unwrap_or(i64::MAX), p.ways.first().map_or(i64::MAX, |w| w.id)));
        let mut o = Osm::default();
        o.ids.reserve(parts.iter().map(|p| p.ids.len()).sum());
        o.pos.reserve(o.ids.capacity());
        for p in parts {
            o.ids.extend(p.ids); o.pos.extend(p.pos); o.nodes.extend(p.nodes); o.ways.extend(p.ways); o.rels.extend(p.rels);
        }
        assert!(o.ids.windows(2).all(|w| w[0] < w[1]), "PBF dugumleri sirali degil");
        o.way_at = o.ways.iter().enumerate().map(|(i, w)| (w.id, i as u32)).collect();
        o
    }
    fn node(&mut self, id: i64, lon: f64, lat: f64, tags: Tags) {
        let pos = project(lon, lat);
        self.ids.push(id);
        self.pos.push(pos);
        if !tags.is_empty() { self.nodes.push(TNode { id, pos, tags }); }
    }
    pub fn pos(&self, id: i64) -> Option<Pt> { self.ids.binary_search(&id).ok().map(|i| self.pos[i]) }
    pub fn line(&self, w: &Way) -> Vec<Pt> {
        let mut v: Vec<Pt> = w.refs.iter().filter_map(|&r| self.pos(r)).collect();
        v.dedup();
        v
    }
    pub fn way(&self, id: i64) -> Option<&Way> { self.way_at.get(&id).map(|&i| &self.ways[i as usize]) }

    /// Iliskinin yollarini kapali halkalara birlestirir: (dis, ic).
    pub fn rings(&self, r: &Rel) -> (Vec<Vec<Pt>>, Vec<Vec<Pt>>) {
        let get = |inner: bool| {
            let ways: Vec<&[i64]> = r.members.iter()
                .filter(|m| m.kind == 1 && (m.role == "inner") == inner)
                .filter_map(|m| self.way(m.id)).map(|w| &w.refs[..]).filter(|r| r.len() > 1).collect();
            join(&ways).into_iter().filter(|r| r.len() > 3 && r[0] == r[r.len() - 1]).map(|r| {
                let mut p: Vec<Pt> = r[1..].iter().filter_map(|&i| self.pos(i)).collect();
                p.dedup();
                p
            }).filter(|p| p.len() > 2).collect()
        };
        (get(false), get(true))
    }
}

/// Uc noktalari ortak olan zincirleri birlestirir.
pub fn join(ways: &[&[i64]]) -> Vec<Vec<i64>> {
    let mut ends: HashMap<i64, Vec<usize>> = HashMap::new();
    for (i, w) in ways.iter().enumerate() {
        ends.entry(w[0]).or_default().push(i);
        ends.entry(w[w.len() - 1]).or_default().push(i);
    }
    let mut used = vec![false; ways.len()];
    let mut out = Vec::new();
    for s in 0..ways.len() {
        if used[s] { continue; }
        used[s] = true;
        let mut c = ways[s].to_vec();
        for _ in 0..2 {
            while c[0] != c[c.len() - 1] {
                let tail = c[c.len() - 1];
                let Some(&n) = ends[&tail].iter().find(|&&i| !used[i]) else { break };
                used[n] = true;
                if ways[n][0] == tail { c.extend_from_slice(&ways[n][1..]); }
                else { c.extend(ways[n].iter().rev().skip(1)); }
            }
            c.reverse();
        }
        out.push(c);
    }
    out
}
