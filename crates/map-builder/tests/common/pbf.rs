//! Writes `.osm.pbf` files for tests.

use map_builder::osm::OsmData;
use std::collections::BTreeMap;
use std::io::Write;

fn varint(out: &mut Vec<u8>, mut n: u64) {
    while n > 0x7f {
        out.push(n as u8 | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
}

fn number(out: &mut Vec<u8>, field: u64, n: u64) {
    varint(out, field << 3);
    varint(out, n);
}

fn bytes(out: &mut Vec<u8>, field: u64, content: &[u8]) {
    varint(out, field << 3 | 2);
    varint(out, content.len() as u64);
    out.extend(content);
}

fn zigzag(n: i64) -> u64 {
    (n << 1 ^ n >> 63) as u64
}

fn packed(numbers: impl IntoIterator<Item = u64>) -> Vec<u8> {
    let mut out = Vec::new();
    numbers.into_iter().for_each(|n| varint(&mut out, n));
    out
}

fn deltas(numbers: impl IntoIterator<Item = i64>) -> Vec<u8> {
    let mut last = 0;
    packed(numbers.into_iter().map(|n| {
        let step = n - last;
        last = n;
        zigzag(step)
    }))
}

/// Texts of one block. The first one stays empty.
struct Texts(Vec<String>, BTreeMap<String, u64>);

impl Texts {
    fn new() -> Self {
        Self(vec![String::new()], BTreeMap::new())
    }

    fn index(&mut self, text: &str) -> u64 {
        let next = self.0.len() as u64;
        *self.1.entry(text.to_owned()).or_insert_with(|| {
            self.0.push(text.to_owned());
            next
        })
    }

    fn tags(&mut self, out: &mut Vec<u8>, tags: &BTreeMap<String, String>) {
        let keys: Vec<u64> = tags.keys().map(|k| self.index(k)).collect();
        let values: Vec<u64> = tags.values().map(|v| self.index(v)).collect();
        bytes(out, 2, &packed(keys));
        bytes(out, 3, &packed(values));
    }

    fn block(&self, group: &[u8]) -> Vec<u8> {
        let mut table = Vec::new();
        self.0
            .iter()
            .for_each(|t| bytes(&mut table, 1, t.as_bytes()));
        let mut out = Vec::new();
        bytes(&mut out, 1, &table);
        bytes(&mut out, 2, group);
        out
    }
}

fn blob(out: &mut Vec<u8>, kind: &str, content: &[u8]) {
    let mut zlib = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    zlib.write_all(content).unwrap();
    let mut blob = Vec::new();
    number(&mut blob, 2, content.len() as u64);
    bytes(&mut blob, 3, &zlib.finish().unwrap());
    let mut header = Vec::new();
    bytes(&mut header, 1, kind.as_bytes());
    number(&mut header, 3, blob.len() as u64);
    out.extend((header.len() as u32).to_be_bytes());
    out.extend(header);
    out.extend(blob);
}

/// `dense`: nodes in the short form that all large files have.
pub fn write(data: &OsmData, dense: bool, needs: &[&str]) -> Vec<u8> {
    const BLOCK: usize = 8000;
    let mut out = Vec::new();
    let mut header = Vec::new();
    needs
        .iter()
        .for_each(|n| bytes(&mut header, 4, n.as_bytes()));
    blob(&mut out, "OSMHeader", &header);

    let none = BTreeMap::new();
    let nodes: Vec<_> = data.nodes.iter().collect();
    for part in nodes.chunks(BLOCK) {
        let units = |v: f64| (v * 1e7).round() as i64;
        let (mut texts, mut group) = (Texts::new(), Vec::new());
        let tags = |id| data.node_tags.get(id).unwrap_or(&none);
        if dense {
            let mut list = Vec::new();
            bytes(&mut list, 1, &deltas(part.iter().map(|n| *n.0)));
            bytes(&mut list, 8, &deltas(part.iter().map(|n| units(n.1.lat))));
            bytes(&mut list, 9, &deltas(part.iter().map(|n| units(n.1.lon))));
            let mut pairs = Vec::new();
            for (id, _) in part {
                for (k, v) in tags(id) {
                    pairs.extend([texts.index(k), texts.index(v)]);
                }
                pairs.push(0);
            }
            bytes(&mut list, 10, &packed(pairs));
            bytes(&mut group, 2, &list);
        } else {
            for (id, at) in part {
                let mut node = Vec::new();
                number(&mut node, 1, zigzag(**id));
                texts.tags(&mut node, tags(id));
                number(&mut node, 8, zigzag(units(at.lat)));
                number(&mut node, 9, zigzag(units(at.lon)));
                bytes(&mut group, 1, &node);
            }
        }
        blob(&mut out, "OSMData", &texts.block(&group));
    }
    for part in data.ways.chunks(BLOCK) {
        let (mut texts, mut group) = (Texts::new(), Vec::new());
        for w in part {
            let mut way = Vec::new();
            number(&mut way, 1, w.id as u64);
            texts.tags(&mut way, &w.tags);
            bytes(&mut way, 8, &deltas(w.nodes.iter().copied()));
            bytes(&mut group, 3, &way);
        }
        blob(&mut out, "OSMData", &texts.block(&group));
    }
    for part in data.relations.chunks(BLOCK) {
        let (mut texts, mut group) = (Texts::new(), Vec::new());
        for r in part {
            let mut relation = Vec::new();
            number(&mut relation, 1, r.id as u64);
            texts.tags(&mut relation, &r.tags);
            let role = |inner| if inner { "inner" } else { "outer" };
            let roles: Vec<u64> = r.members.iter().map(|m| texts.index(role(m.1))).collect();
            bytes(&mut relation, 8, &packed(roles));
            bytes(&mut relation, 9, &deltas(r.members.iter().map(|m| m.0)));
            bytes(&mut relation, 10, &packed(r.members.iter().map(|_| 1)));
            bytes(&mut group, 4, &relation);
        }
        blob(&mut out, "OSMData", &texts.block(&group));
    }
    out
}
