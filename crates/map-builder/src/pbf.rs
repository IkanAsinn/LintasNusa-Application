//! Reader for `.osm.pbf`, the format of whole provinces and islands.
//!
//! Such a file is far larger than the region that is built from it, so only
//! what touches the area stays in memory. It is a list of blobs that can be
//! unpacked one by one: the reader goes through them several times, on all
//! cores, and each time takes out what the time before asked for.
//!
//! Format: <https://wiki.openstreetmap.org/wiki/PBF_Format>

use crate::mapped::Footprint;
use crate::osm::{Area, OsmData, Relation, Tags, Way};
use crate::{Result, in_file, in_parallel};
use geo::LatLon;
use std::collections::{BTreeSet, HashMap};
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// Limits of the format. A larger size means that the file is broken.
const MAX_HEADER: usize = 64 * 1024;
const MAX_BLOB: usize = 32 * 1024 * 1024;
/// Parts of the format that a reader has to know about.
const UNDERSTOOD: [&str; 2] = ["OsmSchema-V0.6", "DenseNodes"];
const MULTIPOLYGON: &str = "multipolygon";

const NODES: u8 = 1;
const WAYS: u8 = 2;
const RELATIONS: u8 = 4;

/// One value of a protocol buffer message.
#[derive(Clone, Copy)]
enum Value<'a> {
    Number(u64),
    Bytes(&'a [u8]),
}

impl<'a> Value<'a> {
    fn bytes(self) -> Result<&'a [u8]> {
        match self {
            Value::Bytes(b) => Ok(b),
            Value::Number(_) => Err("a number where a message should be".into()),
        }
    }

    fn number(self) -> Result<u64> {
        match self {
            Value::Number(n) => Ok(n),
            Value::Bytes(_) => Err("a message where a number should be".into()),
        }
    }
}

/// Goes through the fields of a message.
struct Message<'a>(&'a [u8]);

impl<'a> Message<'a> {
    fn varint(&mut self) -> Result<u64> {
        let mut out = 0;
        for shift in (0..64).step_by(7) {
            let (&byte, rest) = self.0.split_first().ok_or("cut off")?;
            self.0 = rest;
            out |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(out);
            }
        }
        Err("a number without an end".into())
    }

    fn take(&mut self, length: u64) -> Result<&'a [u8]> {
        let length = usize::try_from(length).map_err(|e| e.to_string())?;
        let (taken, rest) = self.0.split_at_checked(length).ok_or("cut off")?;
        self.0 = rest;
        Ok(taken)
    }

    fn field(&mut self) -> Result<(u64, Value<'a>)> {
        let key = self.varint()?;
        let value = match key & 7 {
            0 => Value::Number(self.varint()?),
            1 => Value::Bytes(self.take(8)?),
            2 => {
                let length = self.varint()?;
                Value::Bytes(self.take(length)?)
            }
            5 => Value::Bytes(self.take(4)?),
            other => return Err(format!("unknown kind of field {other}")),
        };
        Ok((key >> 3, value))
    }
}

impl<'a> Iterator for Message<'a> {
    type Item = Result<(u64, Value<'a>)>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.0.is_empty() {
            return None;
        }
        let field = self.field();
        if field.is_err() {
            self.0 = &[];
        }
        Some(field)
    }
}

/// The numbers of a packed list.
fn packed(bytes: &[u8]) -> Result<Vec<u64>> {
    let mut list = Message(bytes);
    let mut out = Vec::new();
    while !list.0.is_empty() {
        out.push(list.varint()?);
    }
    Ok(out)
}

fn signed(n: u64) -> i64 {
    (n >> 1) as i64 ^ -((n & 1) as i64)
}

/// A packed list in which each number is the difference to the one before.
fn deltas(bytes: &[u8]) -> Result<Vec<i64>> {
    let mut at = 0_i64;
    let add = |n| {
        at = at.wrapping_add(signed(n));
        at
    };
    Ok(packed(bytes)?.into_iter().map(add).collect())
}

/// Where a blob lies in its file.
struct Blob {
    file: usize,
    start: u64,
    size: usize,
}

fn unpack(blob: &[u8]) -> Result<Vec<u8>> {
    let mut size = 0;
    let mut data = None;
    for field in Message(blob) {
        match field? {
            (1, v) => return Ok(v.bytes()?.to_vec()),
            (2, v) => size = v.number()? as usize,
            (3, v) => data = Some(v.bytes()?),
            (4..=7, _) => return Err("compressed in another way than zlib".into()),
            _ => {}
        }
    }
    let data = data.ok_or("a blob without data")?;
    if size > MAX_BLOB {
        return Err(format!("a blob of {size} bytes"));
    }
    let mut out = Vec::with_capacity(size);
    let unpacked = flate2::read::ZlibDecoder::new(data).take(size as u64 + 1);
    { unpacked }
        .read_to_end(&mut out)
        .map_err(|e| e.to_string())?;
    if out.len() != size {
        return Err("a blob of another size than it says".into());
    }
    Ok(out)
}

/// Finds all blobs with map data and checks that the file can be understood.
fn blobs_of(file: usize, path: &Path) -> Result<Vec<Blob>> {
    let mut input = BufReader::new(File::open(path).map_err(|e| e.to_string())?);
    let end = input.get_ref().metadata().map_err(|e| e.to_string())?.len();
    let mut out = Vec::new();
    let mut at = 0;
    let mut has_header = false;
    while at < end {
        let mut length = [0; 4];
        input.read_exact(&mut length).map_err(|e| e.to_string())?;
        let length = u32::from_be_bytes(length) as usize;
        if length > MAX_HEADER {
            return Err("not an .osm.pbf file".into());
        }
        let mut header = vec![0; length];
        input.read_exact(&mut header).map_err(|e| e.to_string())?;
        let (mut kind, mut size) = (&b""[..], 0);
        for field in Message(&header) {
            match field? {
                (1, v) => kind = v.bytes()?,
                (3, v) => size = v.number()? as usize,
                _ => {}
            }
        }
        let start = at + 4 + length as u64;
        at = start + size as u64;
        if size > MAX_BLOB || at > end {
            return Err("the file is cut off or broken".into());
        }
        let blob = Blob { file, start, size };
        match kind {
            b"OSMHeader" => {
                let mut bytes = vec![0; size];
                input.read_exact(&mut bytes).map_err(|e| e.to_string())?;
                check_header(&unpack(&bytes)?)?;
                has_header = true;
                continue;
            }
            b"OSMData" => out.push(blob),
            // The format says to skip what one does not know.
            _ => {}
        }
        input
            .seek_relative(size as i64)
            .map_err(|e| e.to_string())?;
    }
    if !has_header || out.is_empty() {
        return Err("there is no map in this file".into());
    }
    Ok(out)
}

fn check_header(header: &[u8]) -> Result<()> {
    for field in Message(header) {
        if let (4, v) = field? {
            let feature = String::from_utf8_lossy(v.bytes()?);
            if !UNDERSTOOD.contains(&&*feature) {
                return Err(format!("needs '{feature}', which this tool cannot read"));
            }
        }
    }
    Ok(())
}

/// An unpacked blob: some thousand nodes, ways or relations.
struct Block<'a> {
    strings: Vec<&'a [u8]>,
    groups: Vec<&'a [u8]>,
    granularity: i64,
    /// Latitude and longitude in billionths of a degree.
    offset: [i64; 2],
}

impl<'a> Block<'a> {
    fn new(bytes: &'a [u8]) -> Result<Self> {
        let mut block = Self {
            strings: Vec::new(),
            groups: Vec::new(),
            granularity: 100,
            offset: [0; 2],
        };
        for field in Message(bytes) {
            match field? {
                (1, v) => {
                    for text in Message(v.bytes()?) {
                        block.strings.push(text?.1.bytes()?);
                    }
                }
                (2, v) => block.groups.push(v.bytes()?),
                (17, v) => block.granularity = v.number()? as i64,
                (19, v) => block.offset[0] = v.number()? as i64,
                (20, v) => block.offset[1] = v.number()? as i64,
                _ => {}
            }
        }
        Ok(block)
    }

    fn text(&self, index: u64) -> Result<&'a str> {
        let text = self.strings.get(index as usize).ok_or("no such text")?;
        std::str::from_utf8(text).map_err(|e| e.to_string())
    }

    fn tags(&self, keys: &[u64], values: &[u64]) -> Result<Tags> {
        let pair = |(&k, &v)| Ok((self.text(k)?.to_owned(), self.text(v)?.to_owned()));
        keys.iter().zip(values).map(pair).collect()
    }

    /// The same number that one gets from reading the decimals in XML.
    fn place(&self, lat: i64, lon: i64) -> LatLon {
        let degrees = |n: i64, offset| {
            let billionths = n.wrapping_mul(self.granularity).wrapping_add(offset);
            billionths as f64 / 1e9
        };
        LatLon::new(degrees(lat, self.offset[0]), degrees(lon, self.offset[1]))
    }

    /// What kinds of things there are.
    fn kinds(&self) -> Result<u8> {
        let mut kinds = 0;
        for group in &self.groups {
            for field in Message(group) {
                kinds |= match field?.0 {
                    1 | 2 => NODES,
                    3 => WAYS,
                    4 => RELATIONS,
                    _ => 0,
                };
            }
        }
        Ok(kinds)
    }

    /// Calls `each` with every node and where its tags are.
    fn nodes(&self, mut each: impl FnMut(i64, LatLon, &[u64], &[u64]) -> Result<()>) -> Result<()> {
        for group in &self.groups {
            for field in Message(group) {
                match field? {
                    (1, v) => {
                        let (mut id, mut lat, mut lon) = (0, 0, 0);
                        let (mut keys, mut values) = (Vec::new(), Vec::new());
                        for field in Message(v.bytes()?) {
                            match field? {
                                (1, v) => id = signed(v.number()?),
                                (2, v) => keys = packed(v.bytes()?)?,
                                (3, v) => values = packed(v.bytes()?)?,
                                (8, v) => lat = signed(v.number()?),
                                (9, v) => lon = signed(v.number()?),
                                _ => {}
                            }
                        }
                        each(id, self.place(lat, lon), &keys, &values)?;
                    }
                    (2, v) => self.dense_nodes(v.bytes()?, &mut each)?,
                    _ => {}
                }
            }
        }
        Ok(())
    }

    fn dense_nodes(
        &self,
        bytes: &[u8],
        each: &mut impl FnMut(i64, LatLon, &[u64], &[u64]) -> Result<()>,
    ) -> Result<()> {
        let (mut ids, mut lats, mut lons) = (Vec::new(), Vec::new(), Vec::new());
        let mut tags = Vec::new();
        for field in Message(bytes) {
            match field? {
                (1, v) => ids = deltas(v.bytes()?)?,
                (8, v) => lats = deltas(v.bytes()?)?,
                (9, v) => lons = deltas(v.bytes()?)?,
                (10, v) => tags = packed(v.bytes()?)?,
                _ => {}
            }
        }
        if lats.len() != ids.len() || lons.len() != ids.len() {
            return Err("nodes without a place".into());
        }
        // Key, value, key, value, 0 for each node, or nothing at all.
        let mut tags = tags.into_iter();
        let (mut keys, mut values) = (Vec::new(), Vec::new());
        for i in 0..ids.len() {
            keys.clear();
            values.clear();
            while let Some(key) = tags.next().filter(|&k| k != 0) {
                keys.push(key);
                values.push(tags.next().ok_or("a key without a value")?);
            }
            each(ids[i], self.place(lats[i], lons[i]), &keys, &values)?;
        }
        Ok(())
    }

    fn ways(
        &self,
        wanted: impl Fn(i64, &[i64]) -> bool,
        and: impl Fn(i64, &Tags) -> bool,
    ) -> Result<Vec<Way>> {
        let mut out = Vec::new();
        for bytes in self.all(3)? {
            let (mut id, mut nodes) = (0, Vec::new());
            let (mut keys, mut values) = (Vec::new(), Vec::new());
            for field in Message(bytes) {
                match field? {
                    (1, v) => id = v.number()? as i64,
                    (2, v) => keys = packed(v.bytes()?)?,
                    (3, v) => values = packed(v.bytes()?)?,
                    (8, v) => nodes = deltas(v.bytes()?)?,
                    _ => {}
                }
            }
            if !wanted(id, &nodes) {
                continue;
            }
            let tags = self.tags(&keys, &values)?;
            if and(id, &tags) {
                nodes.shrink_to_fit();
                out.push(Way { id, nodes, tags });
            }
        }
        Ok(out)
    }

    /// Areas made of ways of which at least one is `wanted`.
    fn areas(&self, wanted: impl Fn(i64) -> bool) -> Result<Vec<Relation>> {
        let mut out = Vec::new();
        for bytes in self.all(4)? {
            let (mut id, mut members) = (0, Vec::new());
            let (mut keys, mut values) = (Vec::new(), Vec::new());
            let (mut roles, mut kinds) = (Vec::new(), Vec::new());
            for field in Message(bytes) {
                match field? {
                    (1, v) => id = v.number()? as i64,
                    (2, v) => keys = packed(v.bytes()?)?,
                    (3, v) => values = packed(v.bytes()?)?,
                    (8, v) => roles = packed(v.bytes()?)?,
                    (9, v) => members = deltas(v.bytes()?)?,
                    (10, v) => kinds = packed(v.bytes()?)?,
                    _ => {}
                }
            }
            if roles.len() != members.len() || kinds.len() != members.len() {
                return Err(format!("relation {id} has broken members"));
            }
            let tags = self.tags(&keys, &values)?;
            if tags.get("type").is_none_or(|t| t != MULTIPOLYGON) {
                continue;
            }
            let members = (0..members.len())
                .filter(|&i| kinds[i] == 1)
                .map(|i| Ok((members[i], self.text(roles[i])? == "inner")))
                .collect::<Result<Vec<_>>>()?;
            if members.iter().any(|m| wanted(m.0)) {
                out.push(Relation { id, members, tags });
            }
        }
        Ok(out)
    }

    /// Every message with this number in any group.
    fn all(&self, number: u64) -> Result<Vec<&'a [u8]>> {
        let mut out = Vec::new();
        for group in &self.groups {
            for field in Message(group) {
                let (n, v) = field?;
                if n == number {
                    out.push(v.bytes()?);
                }
            }
        }
        Ok(out)
    }
}

/// All files as one, blob by blob.
struct Files<'a> {
    paths: &'a [PathBuf],
    blobs: Vec<Blob>,
}

impl Files<'_> {
    fn go_through<R: Send>(
        &self,
        blobs: &[&Blob],
        work: impl Fn(&Block) -> Result<R> + Sync,
    ) -> Result<Vec<R>> {
        let one = |blob: &&Blob| -> Result<R> {
            let path = &self.paths[blob.file];
            let result = (|| {
                let mut file = File::open(path).map_err(|e| e.to_string())?;
                let mut bytes = vec![0; blob.size];
                file.seek(SeekFrom::Start(blob.start))
                    .and_then(|_| file.read_exact(&mut bytes))
                    .map_err(|e| e.to_string())?;
                work(&Block::new(&unpack(&bytes)?)?)
            })();
            in_file(result, path)
        };
        in_parallel(blobs, one).into_iter().collect()
    }
}

/// What to take out of the files.
pub struct Wanted<'a> {
    pub area: Area,
    /// Only what lies along these roads. Everything in the area if left out.
    pub along: Option<Along<'a>>,
    /// Told a way and the places of its nodes, it says if a footprint, or
    /// nothing at all, can stand in for it. Then nodes that no other way has
    /// are left out as well: most of a map is the corners of buildings.
    pub shorten: Option<&'a Shorten<'a>>,
    /// Nodes to keep in any case.
    pub nodes: Vec<i64>,
}

pub type Shorten<'a> = dyn Fn(&Way, &[LatLon]) -> Option<Option<Footprint>> + Sync + 'a;

pub struct Along<'a> {
    pub is_road: &'a (dyn Fn(i64, &Tags) -> bool + Sync),
    /// Ways that nobody will ask for: there are millions of small streets.
    pub is_left_out: &'a (dyn Fn(i64, &Tags) -> bool + Sync),
    pub reach_m: f64,
}

/// Outlines of land and water are often larger than the strip along a road.
fn is_land(tags: &Tags) -> bool {
    ["natural", "landuse", "leisure"]
        .iter()
        .any(|key| tags.contains_key(key))
}

/// Size of a square of the strip along the roads, in degrees.
const SQUARE: f64 = 0.01;
/// Metres in a degree of latitude, rounded down. Good enough for a strip.
const DEGREE_M: f64 = 110_000.0;

fn square(p: LatLon) -> (i32, i32) {
    let index = |v: f64| (v / SQUARE).floor() as i32;
    (index(p.lat), index(p.lon))
}

/// Squares within reach of a line.
fn strip(lines: &[Vec<LatLon>], area: &Area, reach_m: f64) -> BTreeSet<(i32, i32)> {
    let mut on_road = BTreeSet::new();
    for line in lines {
        for ends in line.windows(2) {
            let [a, b] = [ends[0], ends[1]];
            let long = (b.lat - a.lat).abs().max((b.lon - a.lon).abs());
            let parts = (long / (0.5 * SQUARE)).ceil().max(1.0);
            for i in 0..=parts as usize {
                let t = i as f64 / parts;
                let lat = a.lat + t * (b.lat - a.lat);
                let p = LatLon::new(lat, a.lon + t * (b.lon - a.lon));
                if area.contains(p) {
                    on_road.insert(square(p));
                }
            }
        }
    }
    // A degree of longitude is shorter, by 1% at most on these islands.
    let reach = (reach_m / (0.99 * DEGREE_M * SQUARE)).ceil() as i32;
    let around = |(lat, lon): (i32, i32)| {
        (-reach..=reach).flat_map(move |i| (-reach..=reach).map(move |j| (lat + i, lon + j)))
    };
    on_road.into_iter().flat_map(around).collect()
}

/// Nodes with their places, by file and block. There can be a hundred million:
/// they stay as they were read, without a second list.
struct Inside(Vec<Vec<Vec<(i64, LatLon)>>>);

impl Inside {
    /// Blocks of a file come one after the other.
    fn add(&mut self, file: usize, mut places: Vec<(i64, LatLon)>) {
        let Some(&(first, _)) = places.iter().min_by_key(|p| p.0) else {
            return;
        };
        let blocks = &mut self.0[file];
        // Files are sorted by id. If one is not, that part becomes one block.
        while blocks
            .last()
            .and_then(|b| b.last())
            .is_some_and(|l| l.0 >= first)
        {
            let mut before = blocks.pop().expect("there is one");
            before.append(&mut places);
            places = before;
        }
        if !places.is_sorted_by_key(|p| p.0) {
            places.sort_by_key(|p| p.0);
        }
        blocks.push(places);
    }

    /// Of a node in several files the last one counts.
    fn get(&self, id: i64) -> Option<LatLon> {
        self.0.iter().rev().find_map(|blocks| {
            let after = blocks.partition_point(|b| b[0].0 <= id);
            let block = &blocks[after.checked_sub(1)?];
            let i = block.binary_search_by_key(&id, |n| n.0).ok()?;
            Some(block[i].1)
        })
    }
}

/// Everything that touches the area, with all of its nodes: a road or an
/// outline that leaves the area stays whole. Things that are in several of the
/// files, along a border, come out once.
pub fn read(paths: &[PathBuf], wanted: &Wanted) -> Result<OsmData> {
    let mut blobs = Vec::new();
    for (i, path) in paths.iter().enumerate() {
        blobs.extend(in_file(blobs_of(i, path), path)?);
    }
    let files = Files { paths, blobs };
    let everything: Vec<&Blob> = files.blobs.iter().collect();
    let kinds = files.go_through(&everything, |b| b.kinds())?;
    let with = |kind| -> Vec<&Blob> {
        let blobs = files.blobs.iter().zip(&kinds);
        blobs.filter(|b| b.1 & kind != 0).map(|b| b.0).collect()
    };
    let [with_nodes, with_ways, with_relations] = [NODES, WAYS, RELATIONS].map(with);
    let area = &wanted.area;
    let mut data = OsmData::default();

    let is_in = |list: &[i64], id: i64| list.binary_search(&id).is_ok();
    let places_of = |ids: &[i64]| -> Result<Vec<(i64, LatLon)>> {
        let found = files.go_through(&with_nodes, |block| {
            let mut places = Vec::new();
            block.nodes(|id, at, _, _| {
                if is_in(ids, id) {
                    places.push((id, at));
                }
                Ok(())
            })?;
            Ok(places)
        })?;
        Ok(found.into_iter().flatten().collect())
    };

    let mut squares = None;
    if let Some(along) = &wanted.along {
        let large = files.go_through(&with_ways, |block| {
            block.ways(
                |_, _| true,
                |id, tags| is_land(tags) || (along.is_road)(id, tags),
            )
        })?;
        let large: Vec<Way> = large.into_iter().flatten().collect();
        let nodes = sorted(large.iter().flat_map(|w| &w.nodes).copied());
        let places: HashMap<i64, LatLon> = places_of(&nodes)?.into_iter().collect();
        let line = |w: &Way| {
            w.nodes
                .iter()
                .filter_map(|n| places.get(n).copied())
                .collect()
        };
        let roads = large.iter().filter(|w| (along.is_road)(w.id, &w.tags));
        let roads: Vec<Vec<LatLon>> = roads.map(line).collect();
        squares = Some(strip(&roads, area, along.reach_m));
        let inside = |w: &Way| line(w).into_iter().any(|p| area.contains(p));
        data.ways = large
            .into_iter()
            .filter(|w| is_land(&w.tags) && inside(w))
            .collect();
    }

    let found = files.go_through(&with_nodes, |block| {
        let mut places: Vec<(i64, LatLon)> = Vec::new();
        let mut tagged: Vec<(i64, Tags)> = Vec::new();
        block.nodes(|id, at, keys, values| {
            let near = squares.as_ref().is_none_or(|s| s.contains(&square(at)));
            if near && area.contains(at) {
                places.push((id, at));
                if !keys.is_empty() {
                    tagged.push((id, block.tags(keys, values)?));
                }
            }
            Ok(())
        })?;
        places.shrink_to_fit();
        Ok((places, tagged))
    })?;
    let mut inside = Inside(vec![Vec::new(); paths.len()]);
    for ((places, tagged), blob) in found.into_iter().zip(&with_nodes) {
        inside.add(blob.file, places);
        data.node_tags.extend(tagged);
    }
    let place_of = |id: i64| inside.get(id);

    let ways = files.go_through(&with_ways, |block| {
        let mut ways = block.ways(
            |_, nodes| nodes.iter().any(|&n| place_of(n).is_some()),
            |id, tags| {
                !wanted
                    .along
                    .as_ref()
                    .is_some_and(|a| (a.is_left_out)(id, tags))
            },
        )?;
        let mut buildings = Vec::new();
        if let Some(shorten) = wanted.shorten {
            ways.retain(|way| {
                let places: Option<Vec<_>> = way.nodes.iter().map(|&n| place_of(n)).collect();
                let short = places.and_then(|p| shorten(way, &p));
                buildings.extend(short.flatten());
                short.is_none()
            });
            ways.shrink_to_fit();
        }
        Ok((ways, buildings))
    })?;
    for (ways, buildings) in ways {
        data.ways.extend(ways);
        data.buildings.extend(buildings);
    }
    data.buildings.sort_by_key(|f| f.id);
    data.buildings.dedup_by_key(|f| f.id);
    let known = sorted(data.ways.iter().map(|w| w.id));
    let whole =
        |way| is_in(&known, way) || data.buildings.binary_search_by_key(&way, |f| f.id).is_ok();

    let areas = files.go_through(&with_relations, |b| b.areas(whole))?;
    data.relations = areas.into_iter().flatten().collect();
    data.relations
        .sort_by_key(|r| (r.id, usize::MAX - r.members.len()));
    data.relations.dedup_by_key(|r| r.id);

    // The rest of outlines that are only partly here.
    let members = data.relations.iter().flat_map(|r| &r.members);
    let missing = sorted(members.map(|m| m.0).filter(|&way| !is_in(&known, way)));
    if !missing.is_empty() {
        let more = files.go_through(&with_ways, |b| {
            b.ways(|id, _| is_in(&missing, id), |_, _| true)
        })?;
        data.ways.extend(more.into_iter().flatten());
    }
    data.ways
        .sort_by_key(|w| (w.id, usize::MAX - w.nodes.len()));
    data.ways.dedup_by_key(|w| w.id);

    let used = sorted(data.ways.iter().flat_map(|w| &w.nodes).copied());
    let (near, outside): (Vec<i64>, Vec<i64>) =
        used.into_iter().partition(|&n| place_of(n).is_some());
    data.nodes = places_of(&outside)?.into_iter().collect();
    if wanted.shorten.is_some() {
        let tagged = data.node_tags.keys().copied().chain(near);
        let tagged = tagged.chain(wanted.nodes.iter().copied());
        let tagged = tagged.filter_map(|n| Some((n, place_of(n)?)));
        data.nodes.extend(tagged);
    } else {
        data.nodes
            .extend(inside.0.iter().flatten().flatten().copied());
    }
    for way in &mut data.ways {
        keep_known(&mut way.nodes, |n| data.nodes.contains_key(&n));
    }
    data.ways.retain(|w| w.nodes.len() > 1);
    Ok(data)
}

/// A file of one province lacks some nodes of roads that leave it. The longest
/// piece without a gap stays.
fn keep_known(nodes: &mut Vec<i64>, is_known: impl Fn(i64) -> bool) {
    if nodes.iter().all(|&n| is_known(n)) {
        return;
    }
    let pieces = nodes.split(|&n| !is_known(n));
    *nodes = pieces.rev().max_by_key(|p| p.len()).unwrap_or(&[]).to_vec();
}

fn sorted(ids: impl Iterator<Item = i64>) -> Vec<i64> {
    let mut out: Vec<i64> = ids.collect();
    out.sort_unstable();
    out.dedup();
    out
}
