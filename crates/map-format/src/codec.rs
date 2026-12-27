use crate::wire::{Reader, Writer};
use crate::*;
use flate2::{Compression, Crc, read::ZlibDecoder, write::ZlibEncoder};
use geo::{ChunkId, Island};
use std::io::{Read, Write};

const CHUNK_MAGIC: &[u8; 4] = b"LNCK";
const FAR_MAGIC: &[u8; 4] = b"LNFB";
const SKYLINE_MAGIC: &[u8; 4] = b"LNSK";
const HEADER_BYTES: usize = 28;
const FLAG_SYNTHETIC: u8 = 1;
/// Upper bound on the unpacked size, so a corrupt header cannot exhaust memory.
const MAX_PAYLOAD: u32 = 256 << 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormatError {
    NotAMapFile,
    /// The file was built with another format version. Rebuild the map.
    WrongVersion(u16),
    Truncated,
    BadChecksum,
    Invalid(&'static str),
}

impl std::fmt::Display for FormatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotAMapFile => write!(f, "not a Lintas Nusa map file"),
            Self::WrongVersion(v) => write!(
                f,
                "map format version {v}, but this program needs {FORMAT_VERSION}; rebuild the map"
            ),
            Self::Truncated => write!(f, "file is truncated"),
            Self::BadChecksum => write!(f, "checksum mismatch, file is damaged"),
            Self::Invalid(what) => write!(f, "invalid value: {what}"),
        }
    }
}

impl std::error::Error for FormatError {}

type Result<T> = std::result::Result<T, FormatError>;

fn seal(
    magic: &[u8; 4],
    island: Island,
    synthetic: bool,
    key: [i32; 2],
    payload: &[u8],
) -> Vec<u8> {
    let mut crc = Crc::new();
    crc.update(payload);
    let mut w = Writer::default();
    w.raw(magic);
    w.u16(FORMAT_VERSION);
    w.u8(island.code());
    w.u8(if synthetic { FLAG_SYNTHETIC } else { 0 });
    w.i32(key[0]);
    w.i32(key[1]);
    w.u32(payload.len() as u32);
    w.u32(crc.sum());
    w.u32(0); // reserved
    debug_assert_eq!(w.bytes.len(), HEADER_BYTES);
    let mut z = ZlibEncoder::new(w.bytes, Compression::new(6));
    z.write_all(payload).expect("writing to memory");
    z.finish().expect("writing to memory")
}

struct Opened {
    island: Island,
    synthetic: bool,
    key: [i32; 2],
    payload: Vec<u8>,
}

fn open(magic: &[u8; 4], bytes: &[u8]) -> Result<Opened> {
    let mut r = Reader::new(bytes);
    if r.raw(4).map_err(|_| FormatError::NotAMapFile)? != magic {
        return Err(FormatError::NotAMapFile);
    }
    let version = r.u16()?;
    if version != FORMAT_VERSION {
        return Err(FormatError::WrongVersion(version));
    }
    let island = Island::from_code(r.u8()?).ok_or(FormatError::Invalid("island"))?;
    let flags = r.u8()?;
    let key = [r.i32()?, r.i32()?];
    let raw_len = r.u32()?;
    let crc_expected = r.u32()?;
    r.u32()?;
    if raw_len > MAX_PAYLOAD {
        return Err(FormatError::Invalid("payload size"));
    }
    let mut payload = Vec::with_capacity(raw_len as usize);
    ZlibDecoder::new(&bytes[HEADER_BYTES..])
        .take(u64::from(raw_len) + 1)
        .read_to_end(&mut payload)
        .map_err(|_| FormatError::Truncated)?;
    let mut crc = Crc::new();
    crc.update(&payload);
    if payload.len() != raw_len as usize || crc.sum() != crc_expected {
        return Err(FormatError::BadChecksum);
    }
    Ok(Opened {
        island,
        synthetic: flags & FLAG_SYNTHETIC != 0,
        key,
        payload,
    })
}

/// Row-major grid stored as differences: from the west, and from the south in column 0.
fn put_grid(w: &mut Writer, grid: &[i32], columns: usize) {
    for (i, &v) in grid.iter().enumerate() {
        let previous = match (i % columns, i / columns) {
            (0, 0) => 0,
            (0, _) => grid[i - columns],
            _ => grid[i - 1],
        };
        w.var(v.wrapping_sub(previous));
    }
}

fn get_grid(r: &mut Reader, count: usize, columns: usize) -> Result<Vec<i32>> {
    let mut grid: Vec<i32> = Vec::with_capacity(count);
    for i in 0..count {
        let previous = match (i % columns, i / columns) {
            (0, 0) => 0,
            (0, _) => grid[i - columns],
            _ => grid[i - 1],
        };
        grid.push(previous.wrapping_add(r.var()?));
    }
    Ok(grid)
}

fn put_point(w: &mut Writer, p: QPoint) {
    w.i32(p.east);
    w.i32(p.north);
    w.i32(p.up);
}

fn get_point(r: &mut Reader) -> Result<QPoint> {
    Ok(QPoint {
        east: r.i32()?,
        north: r.i32()?,
        up: r.i32()?,
    })
}

fn pick<T: Copy>(all: &[T], code: u16, what: &'static str) -> Result<T> {
    all.get(usize::from(code))
        .copied()
        .ok_or(FormatError::Invalid(what))
}

fn many<T>(
    r: &mut Reader,
    min_item_bytes: usize,
    mut item: impl FnMut(&mut Reader) -> Result<T>,
) -> Result<Vec<T>> {
    let n = r.len(min_item_bytes)?;
    (0..n).map(|_| item(r)).collect()
}

/// Serialises a chunk. The same chunk always gives the same bytes.
pub fn encode_chunk(chunk: &Chunk) -> Vec<u8> {
    let mut w = Writer::default();
    w.section(b"TERR", |w| put_terrain(w, &chunk.terrain));
    w.section(b"ROAD", |w| {
        w.len(chunk.roads.len());
        chunk.roads.iter().for_each(|s| put_strip(w, s));
    });
    w.section(b"JUNC", |w| {
        w.len(chunk.junctions.len());
        for j in &chunk.junctions {
            w.u32(j.road);
            w.u8(j.surface as u8);
            w.len(j.vertices.len());
            for &(p, part) in &j.vertices {
                put_point(w, p);
                w.u8(part as u8);
            }
            w.len(j.indices.len());
            j.indices.iter().for_each(|&i| w.u16(i));
        }
    });
    w.section(b"LANE", |w| {
        w.len(chunk.lanes.len());
        chunk.lanes.iter().for_each(|l| put_lane(w, l));
    });
    w.section(b"WATR", |w| {
        w.len(chunk.water.len());
        for s in &chunk.water {
            w.u8(s.kind as u8);
            w.i32(s.level);
            debug_assert_eq!(s.cells.len(), BASE_CELLS);
            s.cells.iter().for_each(|&row| w.u64(row));
        }
    });
    w.section(b"OBJS", |w| {
        w.len(chunk.objects.len());
        chunk.objects.iter().for_each(|o| put_object(w, o));
    });
    w.section(b"WIRE", |w| {
        w.len(chunk.power_spans.len());
        for s in &chunk.power_spans {
            put_point(w, s.from);
            put_point(w, s.to);
            s.yaw.iter().for_each(|&v| w.u16(v));
        }
    });
    w.section(b"RAIL", |w| {
        w.len(chunk.rails.len());
        for r in &chunk.rails {
            put_point(w, r.from);
            put_point(w, r.to);
            r.yaw.iter().for_each(|&v| w.u16(v));
            w.u8(r.last.into());
        }
    });
    w.section(b"SIGL", |w| {
        w.len(chunk.signals.len());
        chunk.signals.iter().for_each(|s| put_signal(w, s));
    });
    w.section(b"TOLL", |w| {
        w.len(chunk.tolls.len());
        chunk.tolls.iter().for_each(|t| put_toll(w, t));
    });
    w.section(b"SIGN", |w| {
        w.len(chunk.signs.len());
        for s in &chunk.signs {
            w.u8(s.kind as u8);
            put_point(w, s.position);
            w.u16(s.yaw);
            w.u16(s.value);
            w.len(s.lines.len());
            s.lines.iter().for_each(|l| w.text(l));
        }
    });
    seal(
        CHUNK_MAGIC,
        chunk.id.island,
        chunk.synthetic,
        [chunk.id.x, chunk.id.y],
        &w.bytes,
    )
}

/// Reads a chunk. Unknown sections are skipped, missing ones are an error.
pub fn decode_chunk(bytes: &[u8]) -> Result<Chunk> {
    let file = open(CHUNK_MAGIC, bytes)?;
    let mut r = Reader::new(&file.payload);
    let (mut terrain, mut roads, mut junctions) = (None, None, None);
    let (mut lanes, mut water, mut objects, mut spans) = (None, None, None, None);
    let (mut signals, mut rails, mut tolls, mut signs) = (None, None, None, None);
    while !r.is_empty() {
        let (tag, mut s) = r.section()?;
        match &tag {
            b"TERR" => terrain = Some(get_terrain(&mut s)?),
            b"ROAD" => roads = Some(many(&mut s, 16, get_strip)?),
            b"JUNC" => junctions = Some(many(&mut s, 13, get_junction)?),
            b"LANE" => lanes = Some(many(&mut s, 27, get_lane)?),
            b"WATR" => water = Some(many(&mut s, 5 + 8 * BASE_CELLS, get_water)?),
            b"OBJS" => objects = Some(many(&mut s, 22, get_object)?),
            b"WIRE" => spans = Some(many(&mut s, 28, get_span)?),
            b"RAIL" => rails = Some(many(&mut s, 29, get_rail)?),
            b"SIGL" => signals = Some(many(&mut s, 27, get_signal)?),
            b"TOLL" => tolls = Some(many(&mut s, 26, get_toll)?),
            b"SIGN" => signs = Some(many(&mut s, 21, get_sign)?),
            _ => {}
        }
    }
    let missing = FormatError::Invalid("missing section");
    Ok(Chunk {
        id: ChunkId::new(file.island, file.key[0], file.key[1]),
        synthetic: file.synthetic,
        terrain: terrain.ok_or(missing.clone())?,
        roads: roads.ok_or(missing.clone())?,
        junctions: junctions.ok_or(missing.clone())?,
        lanes: lanes.ok_or(missing.clone())?,
        water: water.ok_or(missing.clone())?,
        objects: objects.ok_or(missing.clone())?,
        power_spans: spans.ok_or(missing.clone())?,
        rails: rails.ok_or(missing.clone())?,
        signals: signals.ok_or(missing.clone())?,
        tolls: tolls.ok_or(missing.clone())?,
        signs: signs.ok_or(missing)?,
    })
}

fn put_terrain(w: &mut Writer, t: &TerrainTile) {
    put_grid(w, &t.heights, BASE_VERTS);
    t.normals.iter().for_each(|n| w.raw(&n.map(|v| v as u8)));
    w.raw(&t.classes);
    w.raw(t.refined.as_bytes());
    w.len(t.patches.len());
    for p in &t.patches {
        w.raw(&p.cell);
        put_grid(w, &p.heights, FINE_VERTS);
        p.normals.iter().for_each(|n| w.raw(&n.map(|v| v as u8)));
    }
}

fn get_normal(r: &mut Reader) -> Result<[i8; 2]> {
    Ok([r.u8()? as i8, r.u8()? as i8])
}

fn get_terrain(r: &mut Reader) -> Result<TerrainTile> {
    let n = BASE_VERTS * BASE_VERTS;
    const FINE: usize = FINE_VERTS * FINE_VERTS;
    let heights = get_grid(r, n, BASE_VERTS)?;
    let normals = (0..n).map(|_| get_normal(r)).collect::<Result<_>>()?;
    let classes = r.raw(n)?.to_vec();
    if classes.iter().any(|&c| c >= land::COUNT) {
        return Err(FormatError::Invalid("land class"));
    }
    let refined = RefinedMask::from_bytes(r.raw(RefinedMask::BYTES)?).expect("length matches");
    let patches = many(r, 2 + FINE, |r| {
        let cell = [r.u8()?, r.u8()?];
        if cell.iter().any(|&c| usize::from(c) >= BASE_CELLS) {
            return Err(FormatError::Invalid("terrain patch cell"));
        }
        let heights = get_grid(r, FINE, FINE_VERTS)?;
        let mut normals = [[0; 2]; FINE];
        for n in &mut normals {
            *n = get_normal(r)?;
        }
        Ok(TerrainPatch {
            cell,
            heights: heights.try_into().expect("length matches"),
            normals,
        })
    })?;
    Ok(TerrainTile {
        heights,
        normals,
        classes,
        refined,
        patches,
    })
}

fn put_strip(w: &mut Writer, s: &RoadStrip) {
    w.u32(s.road);
    w.u8(s.class as u8);
    w.u8(s.surface as u8);
    w.u8(s.lanes);
    w.u8(s.estimated);
    w.u32(s.first_station);
    w.len(s.stations.len());
    for st in &s.stations {
        put_point(w, st.center);
        st.right.iter().for_each(|&v| w.i16(v));
        w.u16(st.half_width);
        st.shoulder.iter().for_each(|&v| w.u16(v));
        st.paved.iter().for_each(|&v| w.u16(v));
        st.edge_rise.iter().for_each(|&v| w.i16(v));
        w.u8(st.flags);
        w.f32(st.along);
    }
}

fn get_strip(r: &mut Reader) -> Result<RoadStrip> {
    Ok(RoadStrip {
        road: r.u32()?,
        class: pick(&RoadClass::ALL, r.u8()?.into(), "road class")?,
        surface: pick(&RoadSurface::ALL, r.u8()?.into(), "road surface")?,
        lanes: r.u8()?,
        estimated: r.u8()?,
        first_station: r.u32()?,
        stations: many(r, 35, |r| {
            Ok(Station {
                center: get_point(r)?,
                right: [r.i16()?, r.i16()?],
                half_width: r.u16()?,
                shoulder: [r.u16()?, r.u16()?],
                paved: [r.u16()?, r.u16()?],
                edge_rise: [r.i16()?, r.i16()?],
                flags: r.u8()?,
                along: r.f32()?,
            })
        })?,
    })
}

fn get_junction(r: &mut Reader) -> Result<JunctionPatch> {
    let road = r.u32()?;
    let surface = pick(&RoadSurface::ALL, r.u8()?.into(), "road surface")?;
    let vertices = many(r, 13, |r| {
        Ok((
            get_point(r)?,
            pick(&PatchPart::ALL, r.u8()?.into(), "patch part")?,
        ))
    })?;
    let indices = many(r, 2, |r| r.u16())?;
    if indices.len() % 3 != 0 || indices.iter().any(|&i| usize::from(i) >= vertices.len()) {
        return Err(FormatError::Invalid("junction index"));
    }
    Ok(JunctionPatch {
        road,
        surface,
        vertices,
        indices,
    })
}

fn put_lane(w: &mut Writer, l: &LanePiece) {
    w.u32(l.lane);
    w.u16(l.piece);
    w.u8(l.kind as u8);
    w.u32(l.road);
    w.u8(l.speed_limit_kmh);
    w.u16(l.width_cm);
    w.u32(l.junction);
    match l.control {
        LaneControl::Free => w.u8(0),
        LaneControl::GiveWay => w.u8(1),
        LaneControl::Signal(group) => w.u8(2 + group),
    }
    w.len(l.points.len());
    l.points.iter().for_each(|&p| put_point(w, p));
    debug_assert_eq!(l.passing.len() + 1, l.points.len());
    for eight in l.passing.chunks(8) {
        w.u8((0..eight.len()).map(|i| u8::from(eight[i]) << i).sum());
    }
    w.len(l.next.len());
    for n in &l.next {
        w.i32(n.chunk.0);
        w.i32(n.chunk.1);
        w.u32(n.lane);
        w.u16(n.piece);
    }
}

fn get_lane(r: &mut Reader) -> Result<LanePiece> {
    let lane = r.u32()?;
    let piece = r.u16()?;
    let kind = pick(&LaneKind::ALL, r.u8()?.into(), "lane kind")?;
    let road = r.u32()?;
    let speed_limit_kmh = r.u8()?;
    let width_cm = r.u16()?;
    let junction = r.u32()?;
    let control = match r.u8()? {
        0 => LaneControl::Free,
        1 => LaneControl::GiveWay,
        code if code < 10 => LaneControl::Signal(code - 2),
        _ => return Err(FormatError::Invalid("lane control")),
    };
    let points = many(r, 12, get_point)?;
    if points.len() < 2 {
        return Err(FormatError::Invalid("lane without length"));
    }
    let steps = points.len() - 1;
    let bits = r.raw(steps.div_ceil(8))?;
    Ok(LanePiece {
        lane,
        piece,
        kind,
        road,
        speed_limit_kmh,
        width_cm,
        junction,
        control,
        points,
        passing: (0..steps)
            .map(|i| bits[i / 8] >> (i % 8) & 1 == 1)
            .collect(),
        next: many(r, 14, |r| {
            Ok(LaneRef {
                chunk: (r.i32()?, r.i32()?),
                lane: r.u32()?,
                piece: r.u16()?,
            })
        })?,
    })
}

fn put_signal(w: &mut Writer, s: &SignalPlan) {
    w.u32(s.junction);
    put_point(w, s.middle);
    [s.offset_s, s.yellow_s, s.clear_s]
        .iter()
        .for_each(|&v| w.u8(v));
    w.len(s.phases.len());
    for p in &s.phases {
        w.u8(p.groups);
        w.u8(p.green_s);
    }
    w.len(s.heads.len());
    for h in &s.heads {
        put_point(w, h.position);
        w.u16(h.yaw);
        w.u8(h.group);
        w.u8(h.over_road.into());
    }
}

fn get_signal(r: &mut Reader) -> Result<SignalPlan> {
    Ok(SignalPlan {
        junction: r.u32()?,
        middle: get_point(r)?,
        offset_s: r.u8()?,
        yellow_s: r.u8()?,
        clear_s: r.u8()?,
        phases: many(r, 2, |r| {
            Ok(SignalPhase {
                groups: r.u8()?,
                green_s: r.u8()?,
            })
        })?,
        heads: many(r, 16, |r| {
            Ok(SignalHead {
                position: get_point(r)?,
                yaw: r.u16()?,
                group: r.u8()?,
                over_road: r.u8()? != 0,
            })
        })?,
    })
}

fn put_toll(w: &mut Writer, t: &TollGate) {
    put_point(w, t.position);
    w.u16(t.yaw);
    w.u16(t.half_width_cm);
    w.u16(t.pitch_cm);
    w.text(&t.name);
    w.len(t.islands.len());
    for i in &t.islands {
        put_point(w, i.position);
        w.u16(i.yaw);
        w.u8(i.grade as u8);
        w.u8(i.booth.into());
    }
}

fn get_toll(r: &mut Reader) -> Result<TollGate> {
    Ok(TollGate {
        position: get_point(r)?,
        yaw: r.u16()?,
        half_width_cm: r.u16()?,
        pitch_cm: r.u16()?,
        name: r.text()?,
        islands: many(r, 16, |r| {
            Ok(TollIsland {
                position: get_point(r)?,
                yaw: r.u16()?,
                grade: r.u8()? as i8,
                booth: r.u8()? != 0,
            })
        })?,
    })
}

fn get_sign(r: &mut Reader) -> Result<RoadSign> {
    Ok(RoadSign {
        kind: pick(&SignKind::ALL, r.u8()?.into(), "sign kind")?,
        position: get_point(r)?,
        yaw: r.u16()?,
        value: r.u16()?,
        lines: many(r, 4, |r| r.text())?,
    })
}

fn get_water(r: &mut Reader) -> Result<WaterSurface> {
    Ok(WaterSurface {
        kind: pick(&WaterKind::ALL, r.u8()?.into(), "water kind")?,
        level: r.i32()?,
        cells: (0..BASE_CELLS).map(|_| r.u64()).collect::<Result<_>>()?,
    })
}

fn get_span(r: &mut Reader) -> Result<PowerSpan> {
    Ok(PowerSpan {
        from: get_point(r)?,
        to: get_point(r)?,
        yaw: [r.u16()?, r.u16()?],
    })
}

fn get_rail(r: &mut Reader) -> Result<RailSpan> {
    Ok(RailSpan {
        from: get_point(r)?,
        to: get_point(r)?,
        yaw: [r.u16()?, r.u16()?],
        last: r.u8()? != 0,
    })
}

fn put_object(w: &mut Writer, o: &ObjectPlacement) {
    w.u16(o.kind as u16);
    put_point(w, o.position);
    w.u16(o.yaw);
    o.size_cm.iter().for_each(|&v| w.u16(v));
}

fn get_object(r: &mut Reader) -> Result<ObjectPlacement> {
    Ok(ObjectPlacement {
        kind: pick(&ObjectKind::ALL, r.u16()?, "object kind")?,
        position: get_point(r)?,
        yaw: r.u16()?,
        size_cm: [r.u16()?, r.u16()?, r.u16()?],
    })
}

impl Skyline {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.len(self.towers.len());
        for ([x, y], tower) in &self.towers {
            w.i32(*x);
            w.i32(*y);
            put_object(&mut w, tower);
        }
        seal(SKYLINE_MAGIC, self.island, self.synthetic, [0, 0], &w.bytes)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self> {
        let file = open(SKYLINE_MAGIC, bytes)?;
        let mut r = Reader::new(&file.payload);
        let count = r.len(30)?;
        let mut towers = Vec::with_capacity(count);
        for _ in 0..count {
            let chunk = [r.i32()?, r.i32()?];
            let tower = get_object(&mut r)?;
            if !tower.kind.is_tower() {
                return Err(FormatError::Invalid("tower"));
            }
            towers.push((chunk, tower));
        }
        Ok(Self {
            island: file.island,
            synthetic: file.synthetic,
            towers,
        })
    }
}

impl FarTerrain {
    pub fn insert(&mut self, at: [u16; 2], block: &FarBlock) {
        let mut w = Writer::default();
        put_grid(&mut w, &block.heights, FAR_SIDE);
        w.raw(&block.classes);
        let mut z = ZlibEncoder::new(Vec::new(), Compression::new(6));
        z.write_all(&w.bytes).expect("writing to memory");
        let packed = z.finish().expect("writing to memory");
        self.blocks.insert(at, packed);
    }

    /// Unpacks a block, if there is one here.
    pub fn block(&self, at: [u16; 2]) -> Result<Option<FarBlock>> {
        const COUNT: usize = FAR_SIDE * FAR_SIDE;
        let Some(packed) = self.blocks.get(&at) else {
            return Ok(None);
        };
        // Up to five bytes for a height and one for a class.
        let mut bytes = Vec::with_capacity(2 * COUNT);
        ZlibDecoder::new(&packed[..])
            .take(6 * COUNT as u64)
            .read_to_end(&mut bytes)
            .map_err(|_| FormatError::Truncated)?;
        let mut r = Reader::new(&bytes);
        let heights = get_grid(&mut r, COUNT, FAR_SIDE)?;
        let classes = r.raw(COUNT)?.to_vec();
        if classes.iter().any(|&c| c >= land::COUNT) {
            return Err(FormatError::Invalid("land class"));
        }
        Ok(Some(FarBlock { heights, classes }))
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.u16(self.chunks[0]);
        w.u16(self.chunks[1]);
        w.u32(self.blocks.len() as u32);
        for (at, packed) in &self.blocks {
            w.u16(at[0]);
            w.u16(at[1]);
            w.u32(packed.len() as u32);
            w.raw(packed);
        }
        seal(
            FAR_MAGIC,
            self.island,
            self.synthetic,
            self.first_chunk,
            &w.bytes,
        )
    }

    pub fn decode(bytes: &[u8]) -> Result<Self> {
        let file = open(FAR_MAGIC, bytes)?;
        let mut r = Reader::new(&file.payload);
        let chunks = [r.u16()?, r.u16()?];
        let mut far = Self::new(file.island, file.synthetic, file.key, chunks);
        for _ in 0..r.u32()? {
            let at = [r.u16()?, r.u16()?];
            let length = r.u32()? as usize;
            far.blocks.insert(at, r.raw(length)?.to_vec());
        }
        Ok(far)
    }
}
