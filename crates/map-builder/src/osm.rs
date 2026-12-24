//! Minimal OSM XML reader and writer, plain or compressed with gzip.

use crate::mapped::Footprint;
use crate::{Result, in_file};
use geo::LatLon;
use std::collections::BTreeMap;
use std::fmt::Write;
use std::io::Read;
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct OsmData {
    pub nodes: BTreeMap<i64, LatLon>,
    pub ways: Vec<Way>,
    /// Tags of points of interest. Most nodes have none.
    pub node_tags: BTreeMap<i64, Tags>,
    /// Only areas (`type=multipolygon`).
    pub relations: Vec<Relation>,
    /// Buildings of which nothing but this is needed. Their ways are left out.
    pub buildings: Vec<Footprint>,
}

/// Keys and values, sorted by key. Of buildings there are millions, each with
/// one or two: a map for each would take several times the memory.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tags(Vec<(String, String)>);

impl Tags {
    fn find(&self, key: &str) -> std::result::Result<usize, usize> {
        self.0.binary_search_by(|t| t.0.as_str().cmp(key))
    }

    pub fn get(&self, key: &str) -> Option<&String> {
        self.find(key).ok().map(|i| &self.0[i].1)
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.find(key).is_ok()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn insert(&mut self, key: String, value: String) {
        match self.find(&key) {
            Ok(i) => self.0[i].1 = value,
            Err(i) => self.0.insert(i, (key, value)),
        }
    }

    pub fn remove(&mut self, key: &str) -> Option<String> {
        self.find(key).ok().map(|i| self.0.remove(i).1)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &String)> {
        self.0.iter().map(|(k, v)| (k, v))
    }
}

/// The last of several values for a key counts.
impl FromIterator<(String, String)> for Tags {
    fn from_iter<I: IntoIterator<Item = (String, String)>>(all: I) -> Self {
        let all = all.into_iter();
        let mut tags = Self(Vec::with_capacity(all.size_hint().0));
        all.for_each(|(k, v)| tags.insert(k, v));
        tags
    }
}

impl<const N: usize> From<[(String, String); N]> for Tags {
    fn from(all: [(String, String); N]) -> Self {
        all.into_iter().collect()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Relation {
    pub id: i64,
    /// Ways, and whether they surround a hole.
    pub members: Vec<(i64, bool)>,
    pub tags: Tags,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Way {
    pub id: i64,
    pub nodes: Vec<i64>,
    pub tags: Tags,
}

/// A rectangle on the map: south-west and north-east corner.
#[derive(Clone, Copy, Debug)]
pub struct Area(pub [LatLon; 2]);

impl Area {
    pub fn contains(&self, p: LatLon) -> bool {
        let [low, high] = self.0;
        (low.lat..=high.lat).contains(&p.lat) && (low.lon..=high.lon).contains(&p.lon)
    }
}

impl Way {
    pub fn tag(&self, key: &str) -> Option<&str> {
        self.tags.get(key).map(String::as_str)
    }
}

/// Reads `.osm` and `.osm.gz`.
pub fn read(path: &Path) -> Result<OsmData> {
    let bytes = in_file(std::fs::read(path), path)?;
    let mut text = String::new();
    if bytes.starts_with(&[0x1f, 0x8b]) {
        let mut unpacked = flate2::read::MultiGzDecoder::new(&bytes[..]);
        in_file(unpacked.read_to_string(&mut text), path)?;
    } else {
        text = in_file(String::from_utf8(bytes), path)?;
    }
    in_file(parse_xml(&text), path)
}

pub fn parse_xml(text: &str) -> Result<OsmData> {
    let doc = roxmltree::Document::parse(text).map_err(|e| e.to_string())?;
    let mut data = OsmData::default();
    let attr = |n: roxmltree::Node, key: &str| -> Result<String> {
        n.attribute(key)
            .map(str::to_owned)
            .ok_or(format!("<{}> without {key}", n.tag_name().name()))
    };
    let number = |s: String| s.parse::<f64>().map_err(|_| format!("bad number '{s}'"));
    let id = |s: String| s.parse::<i64>().map_err(|_| format!("bad id '{s}'"));
    for e in doc.root_element().children().filter(|n| n.is_element()) {
        match e.tag_name().name() {
            "node" => {
                let p = LatLon::new(number(attr(e, "lat")?)?, number(attr(e, "lon")?)?);
                let id = id(attr(e, "id")?)?;
                data.nodes.insert(id, p);
                let mut tags = Tags::default();
                for c in e.children().filter(|n| n.has_tag_name("tag")) {
                    tags.insert(attr(c, "k")?, attr(c, "v")?);
                }
                if !tags.is_empty() {
                    data.node_tags.insert(id, tags);
                }
            }
            "way" => {
                let mut way = Way {
                    id: id(attr(e, "id")?)?,
                    ..Way::default()
                };
                for c in e.children().filter(|n| n.is_element()) {
                    match c.tag_name().name() {
                        "nd" => way.nodes.push(id(attr(c, "ref")?)?),
                        "tag" => {
                            way.tags.insert(attr(c, "k")?, attr(c, "v")?);
                        }
                        _ => {}
                    }
                }
                data.ways.push(way);
            }
            "relation" => {
                let mut relation = Relation {
                    id: id(attr(e, "id")?)?,
                    ..Relation::default()
                };
                for c in e.children().filter(|n| n.is_element()) {
                    match c.tag_name().name() {
                        "member" if attr(c, "type")? == "way" => {
                            let inner = c.attribute("role") == Some("inner");
                            relation.members.push((id(attr(c, "ref")?)?, inner));
                        }
                        "tag" => {
                            relation.tags.insert(attr(c, "k")?, attr(c, "v")?);
                        }
                        _ => {}
                    }
                }
                if relation
                    .tags
                    .get("type")
                    .is_some_and(|t| t == "multipolygon")
                {
                    data.relations.push(relation);
                }
            }
            _ => {}
        }
    }
    data.ways.sort_by_key(|w| w.id);
    data.relations.sort_by_key(|r| r.id);
    Ok(data)
}

pub fn write_xml(data: &OsmData, comment: &str) -> String {
    let escape = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('"', "&quot;")
    };
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = writeln!(out, "<!-- {comment} -->");
    out.push_str("<osm version=\"0.6\" generator=\"map-builder sample\">\n");
    for (id, p) in &data.nodes {
        let tags = data.node_tags.get(id);
        let end = if tags.is_some() { "" } else { "/" };
        let _ = writeln!(
            out,
            "  <node id=\"{id}\" lat=\"{:.7}\" lon=\"{:.7}\"{end}>",
            p.lat, p.lon
        );
        if let Some(tags) = tags {
            for (k, v) in tags.iter() {
                let _ = writeln!(out, "    <tag k=\"{}\" v=\"{}\"/>", escape(k), escape(v));
            }
            out.push_str("  </node>\n");
        }
    }
    for w in &data.ways {
        let _ = writeln!(out, "  <way id=\"{}\">", w.id);
        for n in &w.nodes {
            let _ = writeln!(out, "    <nd ref=\"{n}\"/>");
        }
        for (k, v) in w.tags.iter() {
            let _ = writeln!(out, "    <tag k=\"{}\" v=\"{}\"/>", escape(k), escape(v));
        }
        out.push_str("  </way>\n");
    }
    for r in &data.relations {
        let _ = writeln!(out, "  <relation id=\"{}\">", r.id);
        for (way, inner) in &r.members {
            let role = if *inner { "inner" } else { "outer" };
            let _ = writeln!(
                out,
                "    <member type=\"way\" ref=\"{way}\" role=\"{role}\"/>"
            );
        }
        for (k, v) in r.tags.iter() {
            let _ = writeln!(out, "    <tag k=\"{}\" v=\"{}\"/>", escape(k), escape(v));
        }
        out.push_str("  </relation>\n");
    }
    out.push_str("</osm>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xml_round_trip() {
        let mut data = OsmData::default();
        data.nodes.insert(-2, LatLon::new(-8.5, 105.25));
        data.nodes.insert(-1, LatLon::new(-8.6, 105.5));
        data.node_tags
            .insert(-2, [("amenity".to_owned(), "fuel".to_owned())].into());
        data.ways.push(Way {
            id: -7,
            nodes: vec![-1, -2],
            tags: [("name".to_owned(), "A & \"B\" <C>".to_owned())].into(),
        });
        data.relations.push(Relation {
            id: -9,
            members: vec![(-7, false), (-8, true)],
            tags: [("type".to_owned(), "multipolygon".to_owned())].into(),
        });
        assert_eq!(parse_xml(&write_xml(&data, "test")).unwrap(), data);
    }
}
