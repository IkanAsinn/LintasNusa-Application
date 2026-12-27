//! Builds a region from its source folder and writes it to disk.

use crate::clock;
use crate::coast::Coast;
use crate::config::{Overrides, RegionSource, RoadDefaults, class_name, read_toml};
use crate::dem::{DemSheet, HeightField};
use crate::junction::{Mouth, build_mouths, fill_gaps, settle_connectors};
use crate::lamps::has_lamps;
use crate::landmark::Landmarks;
use crate::lanes::{build_lanes, cluster_junctions, cut_into_chunks};
use crate::mapped::{BuiltUp, Mapped, only_a_building};
use crate::network::{Network, Selection, build_network, named_class};
use crate::paving::fit_shoulders;
use crate::place::Index;
use crate::port::Harbours;
use crate::rails::Rails;
use crate::road::{Opening, Overpass, Road, find_shared_decks};
use crate::scenery::{Village, scatter_plants};
use crate::signals::{Pole, control_junctions, place_poles, read_signs};
use crate::signs::{Board, SignRules, plan_signs, store_signs};
use crate::site::{Forecourts, read_pois};
use crate::street::has_walks;
use crate::terrain::Ground;
use crate::tolls::place_gates;
use crate::towers::{HeightFrom, Tower};
use crate::{Result, in_file, in_parallel, in_parallel_near, osm, pbf};
use geo::{CHUNK_SIZE, ChunkId, Island, LatLon, WorldPos};
use glam::DVec2;
use map_format::*;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::Path;
use std::sync::Mutex;

const FAR_FILE: &str = "far.lnf";
const SKYLINE_FILE: &str = "skyline.lns";
const REPORT_FILE: &str = "report.txt";
/// Roads go on this far past the last chunk.
const BORDER: f64 = 60.0;
/// The map is read this much further from the roads than chunks are built.
const BESIDE_CORRIDOR: f64 = 2000.0;
/// Buildings this many chunks away still count.
const NEARBY: i32 = 1;
/// A pier keeps this far from the pavement of the road below.
const PIER_CLEARANCE: f64 = 2.0;
const PIER_SPACING: f64 = 24.0;
const POST_SPACING: f64 = 36.0;
/// No guide post stands this close to a pole with traffic lights.
const BESIDE_POLES: f64 = 1.5;

pub struct Built {
    pub manifest: RegionManifest,
    pub chunks: Vec<Chunk>,
    pub far: FarTerrain,
    pub skyline: Skyline,
    pub atlas: Atlas,
    pub report: String,
    pub roads: Vec<Road>,
    pub network: Network,
    pub overpasses: Vec<Overpass>,
}

/// Everything up to finished roads, before junctions and ground.
pub struct RoadPlan {
    pub source: RegionSource,
    pub overrides: Overrides,
    pub osm: osm::OsmData,
    pub ids: Vec<ChunkId>,
    /// First and last chunk of the rectangle around all of them.
    pub corners: [ChunkId; 2],
    pub field: HeightField,
    pub network: Network,
    pub harbours: Harbours,
    pub roads: Vec<Road>,
    pub overpasses: Vec<Overpass>,
}

pub fn plan_roads(source_dir: &Path, defaults: &RoadDefaults) -> Result<RoadPlan> {
    let source: RegionSource = read_toml(&source_dir.join("region.toml"))?;
    let overrides: Overrides = match &source.overrides {
        Some(file) => read_toml(&source_dir.join(file))?,
        None => Overrides::default(),
    };

    let island = source.island;
    let projection = island.projection();
    let mut ids = chunk_ids(&source);
    let (Some(&first), Some(&last)) = (ids.first(), ids.last()) else {
        return Err("region bounds contain no chunk".into());
    };
    let min = first.origin();
    let max = last.origin() + DVec2::splat(CHUNK_SIZE);
    let mut osm = read_osm(source_dir, &source, &overrides, [min, max])?;
    clock::mark("OSM read");
    overrides.add_links(&mut osm)?;
    let coast = Coast::read(&osm, &projection);
    // Only now: reading the map takes the most memory of all.
    let sheets = source
        .dem
        .iter()
        .map(|f| DemSheet::read(&source_dir.join(f)))
        .collect::<Result<Vec<_>>>()?;
    let holes = source.max_hole_cells;
    let mut field = HeightField::from_sheets(sheets, &coast, &projection, min, max, holes);
    field.clear_cities(&BuiltUp::measure(&osm.buildings));
    clock::mark("city ground");
    let mut selection = Selection {
        classes: source.road_classes()?,
        area: source.roads.is_some().then(|| [min - BORDER, max + BORDER]),
        ..Selection::default()
    };
    let harbours = Harbours::read(&source.ports, &projection);
    let mut steep = Vec::new();
    let (mut network, mut roads, overpasses) = loop {
        let mut network = build_network(&osm, &projection, defaults, &overrides, &selection)?;
        crate::tolls::plan_gates(&osm, &mut network, &defaults.toll);
        clock::mark("network");
        let road_ends = harbours.connect(&mut network)?;
        let (roads, overpasses) = crate::road::build_roads(&network, &field, &road_ends);
        clock::mark("road heights");
        // Leaving some out changes the heights around them a little.
        let found = crate::road::steep_links(&network, &roads);
        let known = selection.without.len();
        let pairs = found
            .iter()
            .flat_map(|l| network.chains[l.chain].nodes.windows(2));
        let pairs = pairs.map(|p| [p[0].min(p[1]), p[0].max(p[1])]);
        selection.without.extend(pairs);
        if selection.without.len() == known {
            break (network, roads, overpasses);
        }
        steep.extend(found.iter().map(|l| l.note(&network, &projection)));
    };
    network.notes.append(&mut steep);
    crate::road::extend_bridges(&mut roads, &mut network.attrs);
    if let Some(reach) = source.corridor_m {
        ids = near_roads(ids, &roads, reach);
    }
    Ok(RoadPlan {
        source,
        overrides,
        osm,
        ids,
        corners: [first, last],
        field,
        network,
        harbours,
        roads,
        overpasses,
    })
}

/// Of large files, only what this region needs.
fn read_osm(
    source_dir: &Path,
    source: &RegionSource,
    overrides: &Overrides,
    [min, max]: [DVec2; 2],
) -> Result<osm::OsmData> {
    let paths: Vec<_> = source.osm.iter().map(|f| source_dir.join(f)).collect();
    let is_pbf = |p: &std::path::PathBuf| p.extension().is_some_and(|e| e == "pbf");
    if !paths.iter().all(is_pbf) {
        return match &paths[..] {
            [one] => osm::read(one),
            _ => Err("several OSM files have to be .osm.pbf, all of them".into()),
        };
    }
    let projection = source.island.projection();
    let corners = [min - 2.0 * BORDER, max + 2.0 * BORDER];
    let area = osm::Area(corners.map(|p| projection.inverse(p)));
    let classes = source.road_classes()?;
    let is_road = |id: i64, tags: &osm::Tags| {
        let class = tags.get("highway").and_then(|c| named_class(c));
        let chosen = |c| classes.as_ref().is_none_or(|all| all.contains(&c));
        overrides.ways.contains_key(&id.to_string()) || class.is_some_and(chosen)
    };
    let is_left_out = |id: i64, tags: &osm::Tags| {
        let class = tags.get("highway").and_then(|c| named_class(c));
        class.is_some() && !is_road(id, tags)
    };
    let along = source.corridor_m.map(|reach| pbf::Along {
        is_road: &is_road,
        is_left_out: &is_left_out,
        reach_m: reach + BESIDE_CORRIDOR,
    });
    let shorten = |way: &osm::Way, places: &[LatLon]| only_a_building(way, places, &projection);
    let wanted = pbf::Wanted {
        area,
        along,
        shorten: Some(&shorten),
        nodes: overrides.linked_nodes(),
    };
    pbf::read(&paths, &wanted)
}

/// Builds a region and keeps all of it in memory, for tests.
pub fn build_region(source_dir: &Path, defaults: &RoadDefaults) -> Result<Built> {
    let chunks = Mutex::new(Vec::new());
    let mut built = build(
        source_dir,
        defaults,
        || Ok(()),
        |chunk| {
            chunks.lock().expect("no panic while adding").push(chunk);
            Ok(())
        },
    )?;
    built.chunks = chunks.into_inner().expect("no panic while adding");
    built.chunks.sort_by_key(|c| c.id);
    Ok(built)
}

/// What belongs to one chunk, apart from its ground.
#[derive(Default)]
struct Parts {
    strips: Vec<RoadStrip>,
    patches: Vec<JunctionPatch>,
    lanes: Vec<LanePiece>,
    objects: Vec<ObjectPlacement>,
    spans: Vec<PowerSpan>,
    rails: Vec<RailSpan>,
    signals: Vec<SignalPlan>,
    tolls: Vec<TollGate>,
    signs: Vec<RoadSign>,
}

/// Plans the roads of the whole region, then makes chunk by chunk and hands
/// each to `store` as soon as it is finished, from several threads and in no
/// fixed order. The result has no chunks. `begin` is called before the first.
fn build(
    source_dir: &Path,
    defaults: &RoadDefaults,
    begin: impl FnOnce() -> Result<()>,
    store: impl Fn(Chunk) -> Result<()> + Sync,
) -> Result<Built> {
    let RoadPlan {
        source,
        overrides,
        mut osm,
        ids,
        corners: [first, last],
        field,
        network,
        harbours,
        mut roads,
        overpasses,
    } = plan_roads(source_dir, defaults)?;
    let island = source.island;
    let projection = island.projection();
    find_shared_decks(&mut roads, &network.attrs);
    let mut mouths = build_mouths(&network, &mut roads, defaults.corner_radius_m);
    crate::passing::mark_passing(&network, &mut roads);
    clock::mark("junctions");
    let clusters = cluster_junctions(&network, &roads);
    let mut graph = build_lanes(&network, &roads, &clusters);
    crate::clear::keep_clear(&mut graph, &roads, &network.attrs);
    settle_connectors(&mut graph, &roads, &mouths);
    let fillings = fill_gaps(&network, &mut graph, &roads, &mouths);
    mouths.extend(fillings);
    crate::rails::open_railings(&graph, &mut roads, &network.attrs);
    let controls = read_signs(&osm, &projection, &network, &clusters);
    let (lights, too_big) =
        control_junctions(&network, &mut roads, &mut graph, &controls, &clusters);
    clock::mark("lanes");
    let pois = read_pois(&osm, &projection);
    let courts = Forecourts::plan(&pois, &network, &roads, defaults.earthwork_reach_m);
    fit_shoulders(&mut roads, &courts);
    drop_distant_buildings(&mut osm, &ids);
    let mapped = Mapped::read(&mut osm, &projection);
    let landmarks = Landmarks::read(&source.landmarks, &projection);
    clock::mark("map data");
    let ground = Ground::new(
        &field,
        &roads,
        &network.attrs,
        &mouths,
        &courts,
        &harbours,
        &landmarks,
        &mapped,
        defaults.earthwork_reach_m,
    );

    let mut signals: BTreeMap<ChunkId, Vec<SignalPlan>> = BTreeMap::new();
    let mut poles: Vec<Pole> = Vec::new();
    for l in &lights {
        let new = place_poles(l, &network, &roads, &graph, &ground, &courts);
        let (id, plan) = crate::signals::finish(l, &new, &network, &roads, island);
        signals.entry(id).or_default().push(plan);
        poles.extend(new);
    }

    let rules = SignRules::load(None)?;
    let boards = plan_signs(&osm, &network, &roads, &ground, &courts, &rules);
    let names = road_names(osm, &network);
    let mut signs = store_signs(&boards, island);
    let mut tolls = place_gates(&network, &roads, &graph, &defaults.toll, island);
    let feet = boards.iter().map(|b| b.at.plane());
    let occupied: Vec<DVec2> = poles.iter().map(|p| p.at.plane()).chain(feet).collect();

    let wanted: BTreeSet<ChunkId> = ids.iter().copied().collect();
    let mut lanes = cut_into_chunks(&graph, island, &wanted);
    let mut strips = cut_strips(island, &network, &roads);
    let mut patches: BTreeMap<ChunkId, Vec<JunctionPatch>> = BTreeMap::new();
    for m in &mouths {
        let id = ChunkId::containing(island, m.center());
        patches
            .entry(id)
            .or_default()
            .push(junction_patch(m, id, &network, &roads));
    }

    for court in &courts.list {
        let id = ChunkId::containing(island, court.center());
        patches.entry(id).or_default().push(court.patch(id));
    }

    let village = Village::plan(
        source.seed,
        island,
        &projection,
        &network,
        &roads,
        &ground,
        &courts,
        &harbours,
        &pois,
        &occupied,
        &mapped,
        &wanted,
        &source.buildings,
    )?;
    let mut spans = village.spans();
    clock::mark("buildings");
    let rails = Rails::plan(
        &network,
        &roads,
        &ground,
        &courts,
        &village,
        &mapped.guard_rails,
    );
    let mut rail_spans = rails.spans(island, &roads, &mouths);
    clock::mark("guard rails");
    let mut objects = place_objects(
        island, &network, &roads, &ground, &courts, &occupied, &rails,
    );
    let mut skyline = Skyline {
        island,
        synthetic: source.synthetic,
        towers: Vec::new(),
    };
    for (id, tower) in village.towers.placements(island) {
        skyline.towers.push(([id.x, id.y], tower));
        objects.entry(id).or_default().push(tower);
    }
    // Neighbours are drawn together.
    skyline.towers.sort_by_key(|t| t.0);
    for (id, lamp) in village.lamps.placements(island) {
        if wanted.contains(&id) {
            objects.entry(id).or_default().push(lamp);
        }
    }
    clock::mark("objects");
    let parts: Vec<Mutex<Parts>> = ids
        .iter()
        .map(|id| {
            Mutex::new(Parts {
                strips: strips.remove(id).unwrap_or_default(),
                patches: patches.remove(id).unwrap_or_default(),
                lanes: lanes.remove(id).unwrap_or_default(),
                objects: objects.remove(id).unwrap_or_default(),
                spans: spans.remove(id).unwrap_or_default(),
                rails: rail_spans.remove(id).unwrap_or_default(),
                signals: signals.remove(id).unwrap_or_default(),
                tolls: tolls.remove(id).unwrap_or_default(),
                signs: signs.remove(id).unwrap_or_default(),
            })
        })
        .collect();
    begin()?;
    let numbers: Vec<usize> = (0..ids.len()).collect();
    let places = in_parallel(&numbers, |&i| {
        let id = ids[i];
        let mut parts = std::mem::take(&mut *parts[i].lock().expect("only taken once"));
        let terrain = ground.tile(id);
        let plants = scatter_plants(id, source.seed, &ground, &terrain, &village);
        parts.objects.extend(plants);
        parts.objects.extend(village.objects_in(id));
        parts.objects.sort_by_key(|o| o.kind);
        let chunk = Chunk {
            id,
            synthetic: source.synthetic,
            water: sea_water(&terrain, |p| ground.is_dug(id.origin() + p)),
            terrain,
            roads: parts.strips,
            junctions: parts.patches,
            lanes: parts.lanes,
            objects: parts.objects,
            power_spans: parts.spans,
            rails: parts.rails,
            signals: parts.signals,
            tolls: parts.tolls,
            signs: parts.signs,
        };
        let places = places_in(&chunk);
        store(chunk).map(|()| places)
    });
    let places = places.into_iter().collect::<Result<Vec<_>>>()?;
    let places = places.into_iter().flatten().collect();
    clock::mark("chunks");
    let far = draw_far(&source, [first, last], &ids, &ground);
    clock::mark("far terrain");

    let spawn = find_spawn(&source, &roads)?;
    let mut report = write_report(&source, &network, &roads, &field, ids.len(), &overrides);
    write_crossings(&mut report, &network, &overpasses, &projection);
    let _ = writeln!(
        report,
        "\nTempat singgah: {} di peta, {} SPBU punya pelataran, {} bangunan ditempatkan",
        pois.len(),
        courts.list.len(),
        village.stops
    );
    let _ = writeln!(
        report,
        "Pagar pengaman: {:.1} km, {} garis di peta, sisanya perkiraan di tepi yang curam",
        rails.length(&roads) / 1000.0,
        mapped.guard_rails.len()
    );
    if mapped.relations != [0, 0] {
        let [whole, cut] = mapped.relations;
        let _ = writeln!(
            report,
            "Area gabungan (relasi): {whole} dipakai, {cut} dilewati karena garis luarnya tidak lengkap"
        );
    }
    if !mapped.buildings.is_empty() {
        let [stand, small, blocked, steep, large] = village.mapped;
        let _ = writeln!(
            report,
            "Bangunan dari peta: {stand} berdiri. Dilewati: {small} terlalu kecil, {blocked} \
             menutup jalan atau bangunan lain, {steep} di tanah miring, {large} terlalu besar"
        );
        let _ = writeln!(
            report,
            "Rumah khas daerah: {} dari bangunan itu, rupanya tebakan",
            village.regional
        );
    }
    let towers = village.towers.count;
    if towers != Default::default() {
        let _ = writeln!(
            report,
            "Gedung tinggi dari peta: {} berdiri, {} dengan tinggi dari peta dan {} dari jumlah \
             lantai, tertinggi {:.0} m. Tidak dibuat sebagai gedung tinggi: {} terlalu ramping, \
             {} menutup jalan atau gedung lain, {} di tanah miring, {} dengan jumlah lantai yang \
             meragukan",
            towers.stand - towers.guessed,
            towers.measured,
            towers.stand - towers.guessed - towers.measured,
            towers.highest,
            towers.thin,
            towers.blocked,
            towers.steep,
            towers.doubtful
        );
        let _ = writeln!(
            report,
            "Gedung dengan tinggi perkiraan: {}, di pusat kota, dari luas tapaknya",
            towers.guessed
        );
        let _ = writeln!(
            report,
            "Bangunan besar dan rendah dari peta: {}, {} di antaranya dengan jumlah lantai \
             perkiraan. Rupanya tebakan",
            towers.blocks, towers.blocks_guessed
        );
        let mut highest: Vec<&Tower> = village.towers.list.iter().collect();
        highest.sort_by(|a, b| b.height.total_cmp(&a.height).then(a.id.cmp(&b.id)));
        for t in highest.iter().take(10) {
            let at = projection.inverse(t.at);
            let from = match t.from {
                HeightFrom::Source => "tinggi dari peta",
                HeightFrom::Levels => "dari jumlah lantai",
                HeightFrom::Guess => "perkiraan",
            };
            let _ = writeln!(
                report,
                "  {:.0} m di {:.5},{:.5}, {from}, OSM {}",
                t.height, at.lat, at.lon, t.id
            );
        }
    }
    let street = village.street;
    let _ = writeln!(
        report,
        "Trotoar di jalan besar kota: {:.1} km, jalur tanaman {:.1} km dengan {} pohon, {} pagar. \
         Semuanya tebakan",
        street.walks / 1000.0,
        street.hedges / 1000.0,
        street.trees,
        street.fences
    );
    let _ = writeln!(
        report,
        "Tiang lampu di jalan kota: {}, {} di antaranya di jalan yang lebih kecil, {} di jembatan dan \
         jalan layang. Letaknya tebakan",
        village.lamps.list.len(),
        village.lamps.on_streets,
        village.lamps.on_bridges
    );
    for l in &source.landmarks {
        let _ = writeln!(
            report,
            "Tengara: {} di {:.6}, {:.6}, pelataran {:.1} m di atas laut. {}",
            l.name, l.at.lat, l.at.lon, l.level_m, l.note
        );
    }
    let passing = roads.iter().flat_map(|r| r.stations.iter().zip(&r.passing));
    let share = passing.fold([0.0, 0.0], |[open, all], (_, p)| {
        let ways = p.iter().filter(|&&p| p).count() as f64;
        [open + ways / 2.0, all + 1.0]
    });
    let _ = writeln!(
        report,
        "Lampu lalu lintas: {} simpangan, {} tiang. Boleh menyalip di {:.0}% panjang jalan",
        lights.len(),
        poles.len(),
        100.0 * share[0] / share[1]
    );
    let count = |f: &dyn Fn(&Board) -> bool| boards.iter().filter(|b| f(b)).count();
    let _ = writeln!(
        report,
        "Gerbang tol: {} arah, {} gardu. Rambu: {} ({} petunjuk, {} batas kecepatan, {} tikungan, {} patok km)",
        network.gates.len(),
        network
            .gates
            .iter()
            .map(|g| u32::from(g.lanes))
            .sum::<u32>(),
        boards.len(),
        count(&|b| !b.lines.is_empty()),
        count(&|b| matches!(b.kind, SignKind::SpeedLimit | SignKind::LeastSpeed)),
        count(&|b| (SignKind::BendLeft..=SignKind::BendsRight).contains(&b.kind)),
        count(&|b| b.kind == SignKind::KmPost),
    );
    for node in too_big {
        let _ = writeln!(
            report,
            "PERINGATAN: simpangan {node} punya terlalu banyak lengan untuk lampu"
        );
    }
    Ok(Built {
        manifest: RegionManifest {
            format_version: FORMAT_VERSION,
            name: source.name,
            synthetic: source.synthetic,
            island,
            attribution: source.attribution,
            facts: source.facts,
            english: source.english,
            spawn,
            far_terrain: FAR_FILE.into(),
            skyline: (!skyline.towers.is_empty()).then(|| SKYLINE_FILE.into()),
            chunks: ids.iter().map(|id| [id.x, id.y]).collect(),
            ports: harbours.list.iter().map(|h| h.port.clone()).collect(),
            landmarks: landmarks.placed().cloned().collect(),
        },
        atlas: draw_atlas(&names, &network, &roads, places, &harbours),
        chunks: Vec::new(),
        far,
        skyline,
        report,
        roads,
        network,
        overpasses,
    })
}

/// The names of the ways that roads are made of. Nothing else of the map data
/// is needed any more.
fn road_names(osm: osm::OsmData, net: &Network) -> BTreeMap<i64, String> {
    let used: BTreeSet<i64> = net.attrs.iter().map(|a| a.way).collect();
    let ways = osm.ways.into_iter().filter(|w| used.contains(&w.id));
    ways.filter_map(|mut w| Some((w.id, w.tags.remove("name")?)))
        .collect()
}

fn whole(p: DVec2) -> [i32; 2] {
    [p.x.round() as i32, p.y.round() as i32]
}

/// The ground of the whole rectangle, for the horizon.
fn draw_far(
    source: &RegionSource,
    [first, last]: [ChunkId; 2],
    ids: &[ChunkId],
    ground: &Ground,
) -> FarTerrain {
    let chunks = [last.x - first.x + 1, last.y - first.y + 1].map(|v| v as u16);
    let corner = [first.x, first.y];
    let mut far = FarTerrain::new(source.island, source.synthetic, corner, chunks);

    // Blocks with chunks in them, then all from where somebody can be close.
    let size = FAR_BLOCK as i32;
    let home = |id: &ChunkId| [(id.x - first.x) / size, (id.y - first.y) / size];
    let used: BTreeSet<[i32; 2]> = ids.iter().map(home).collect();
    let reach = (FAR_REACH / (FAR_BLOCK as f64 * CHUNK_SIZE)).ceil() as i32 + 1;
    let [wide, high] = far.size().map(i32::from);
    let mut near: BTreeSet<[u16; 2]> = BTreeSet::new();
    for [x, y] in used {
        for i in (x - reach).max(0)..=(x + reach).min(wide - 1) {
            let rows = (y - reach).max(0)..=(y + reach).min(high - 1);
            near.extend(rows.map(|j| [i as u16, j as u16]));
        }
    }
    let near: Vec<[u16; 2]> = near.into_iter().collect();
    let found = in_parallel(&near, |&at| {
        let seen = (0..FAR_SIDE * FAR_SIDE).map(|i| {
            let p = far.place(at, i);
            let height = ground.height(p);
            (to_units(height), ground.land_class_at(p, height, [0, 0]))
        });
        let (heights, classes) = seen.unzip();
        FarBlock { heights, classes }
    });
    for (at, block) in near.iter().zip(&found) {
        if !block.is_deep() {
            far.insert(*at, block);
        }
    }
    far
}

/// Stops for travellers in a chunk, for the map.
fn places_in(chunk: &Chunk) -> Vec<AtlasPlace> {
    let objects = chunk.objects.iter().filter_map(|o| {
        let kind = match o.kind {
            ObjectKind::FuelStation => PlaceKind::Fuel,
            ObjectKind::PrayerRoom | ObjectKind::Surau => PlaceKind::Prayer,
            ObjectKind::Restroom => PlaceKind::Toilet,
            _ => return None,
        };
        let at = whole(o.position.to_world(chunk.id.origin()).plane());
        Some(AtlasPlace { kind, at })
    });
    objects.collect()
}

/// Centre lines of whole roads, split where the name changes, and places.
fn draw_atlas(
    names: &BTreeMap<i64, String>,
    net: &Network,
    roads: &[Road],
    places: Vec<AtlasPlace>,
    harbours: &Harbours,
) -> Atlas {
    let mut atlas = Atlas {
        places,
        ..Atlas::default()
    };
    for road in roads {
        let name = |i: usize| {
            let way = road.attrs(i, &net.attrs).way;
            names.get(&way).map_or("", String::as_str)
        };
        let mut start = 0;
        for i in 0..road.intervals.len() {
            if i + 1 < road.intervals.len() && name(i + 1) == name(start) {
                continue;
            }
            let piece = &road.stations[start..=i + 1];
            let line: Vec<DVec2> = piece.iter().map(|s| s.pos).collect();
            let width: f64 = piece.iter().map(|s| s.half_width * 2.0).sum();
            atlas.roads.push(AtlasRoad {
                name: name(start).to_owned(),
                width_m: ((width / piece.len() as f64) * 10.0).round() as f32 / 10.0,
                points: simplify(&line, 1.0).into_iter().map(whole).collect(),
            });
            start = i + 1;
        }
    }
    atlas
        .places
        .extend(harbours.list.iter().map(|h| AtlasPlace {
            kind: PlaceKind::Port,
            at: whole(h.middle()),
        }));
    atlas.places.sort_by_key(|p| (p.kind, p.at));
    atlas
}

/// Chunks whose centre lies in the bounds, sorted.
fn chunk_ids(source: &RegionSource) -> Vec<ChunkId> {
    let projection = source.island.projection();
    let b = source.bounds;
    let low = projection.forward(LatLon::new(b.south, b.west));
    let high = projection.forward(LatLon::new(b.north, b.east));
    let index = |v: f64| (v / CHUNK_SIZE - 0.5).ceil() as i32;
    let mut ids = Vec::new();
    for x in index(low.x)..index(high.x) {
        for y in index(low.y)..index(high.y) {
            ids.push(ChunkId::new(source.island, x, y));
        }
    }
    ids
}

/// Buildings outside of all chunks still tell how lively a place is, but only
/// nearby.
fn drop_distant_buildings(osm: &mut osm::OsmData, ids: &[ChunkId]) {
    let ids: BTreeSet<[i32; 2]> = ids.iter().map(|id| [id.x, id.y]).collect();
    let mut near = BTreeSet::new();
    for [x, y] in &ids {
        for dx in -NEARBY..=NEARBY {
            near.extend((-NEARBY..=NEARBY).map(|dy| [x + dx, y + dy]));
        }
    }
    osm.buildings.retain(|b| {
        let home = (b.at / CHUNK_SIZE).floor();
        near.contains(&[home.x as i32, home.y as i32])
    });
    osm.buildings.shrink_to_fit();
}

/// Chunks of which some part is at most `reach` away from a road.
fn near_roads(ids: Vec<ChunkId>, roads: &[Road], reach: f64) -> Vec<ChunkId> {
    let cells = (reach / CHUNK_SIZE).ceil() as i32 + 1;
    let mut near: BTreeSet<(i32, i32)> = BTreeSet::new();
    for s in roads.iter().flat_map(|r| r.stations.iter().step_by(16)) {
        let home = (s.pos / CHUNK_SIZE).floor();
        for x in home.x as i32 - cells..=home.x as i32 + cells {
            for y in home.y as i32 - cells..=home.y as i32 + cells {
                let center = (DVec2::new(f64::from(x), f64::from(y)) + 0.5) * CHUNK_SIZE;
                let away = (center - s.pos).abs() - CHUNK_SIZE / 2.0;
                if away.max(DVec2::ZERO).length() <= reach {
                    near.insert((x, y));
                }
            }
        }
    }
    ids.into_iter()
        .filter(|id| near.contains(&(id.x, id.y)))
        .collect()
}

fn cut_strips(island: Island, net: &Network, roads: &[Road]) -> BTreeMap<ChunkId, Vec<RoadStrip>> {
    let mut out: BTreeMap<ChunkId, Vec<RoadStrip>> = BTreeMap::new();
    for (r, road) in roads.iter().enumerate() {
        let mut open: Option<(ChunkId, RoadStrip)> = None;
        for i in road.drawn[0]..road.drawn[1] {
            let (a, b) = (&road.stations[i], &road.stations[i + 1]);
            let id = ChunkId::containing(island, (a.pos + b.pos) / 2.0);
            let attrs = road.attrs(i, &net.attrs);
            let same = open.as_ref().is_some_and(|(chunk, s)| {
                *chunk == id
                    && (s.class, s.surface, s.lanes, s.estimated)
                        == (attrs.class, attrs.surface, attrs.lanes, attrs.estimated)
            });
            if !same {
                if let Some((chunk, strip)) = open.take() {
                    out.entry(chunk).or_default().push(strip);
                }
                open = Some((
                    id,
                    RoadStrip {
                        road: r as u32,
                        class: attrs.class,
                        surface: attrs.surface,
                        lanes: attrs.lanes,
                        estimated: attrs.estimated,
                        first_station: i as u32,
                        stations: vec![stored_station(road, i, id, net)],
                    },
                ));
            }
            let (_, strip) = open.as_mut().expect("just opened");
            strip.stations.push(stored_station(road, i + 1, id, net));
        }
        if let Some((chunk, strip)) = open {
            out.entry(chunk).or_default().push(strip);
        }
    }
    out
}

fn stored_station(road: &Road, i: usize, id: ChunkId, net: &Network) -> Station {
    let s = &road.stations[i];
    // Flags describe the station, not the interval, so every chunk that stores
    // this station gets identical vertices. A bridge starts at its first station.
    let touching = [i.checked_sub(1), (i < road.intervals.len()).then_some(i)];
    let touching = || {
        touching
            .iter()
            .flatten()
            .map(|&k| (road.attrs(k, &net.attrs), k))
    };
    let mut flags = 0;
    if touching().any(|(a, _)| a.bridge) {
        flags |= station_flags::BRIDGE;
    }
    if touching().any(|(a, _)| a.tunnel) {
        flags |= station_flags::TUNNEL;
    }
    if touching().all(|(a, _)| a.oneway != 0) {
        flags |= station_flags::ONEWAY;
    }
    let oneway = flags & station_flags::ONEWAY != 0;
    let opening = |o: &&Opening| (o.stations[0]..=o.stations[1]).contains(&i);
    let openings = || road.openings.iter().filter(opening);
    let mouths = || road.mouths.iter().filter(opening);
    if mouths().next().is_some() || (!oneway && openings().next().is_some()) {
        flags |= station_flags::JUNCTION;
    }
    // On a bridge there is no railing across the mouth of another road.
    let bridge = flags & station_flags::BRIDGE != 0;
    let mouths = mouths().filter(|_| bridge);
    let open = openings().filter(|_| oneway || bridge).chain(mouths);
    for o in open {
        flags |= if o.side > 0.0 {
            station_flags::OPEN_RIGHT
        } else {
            station_flags::OPEN_LEFT
        };
    }
    let sides = [station_flags::OPEN_LEFT, station_flags::OPEN_RIGHT];
    let shared = oneway.then(|| road.shared[i]);
    for open in shared.into_iter().chain(road.crossed.get(&i).copied()) {
        for (open, flag) in open.into_iter().zip(sides) {
            flags |= if open { flag } else { 0 };
        }
    }
    if road.stops.contains(&i) {
        flags |= station_flags::STOP_LINE;
    }
    let open = flags & (station_flags::OPEN_LEFT | station_flags::OPEN_RIGHT) != 0;
    if !open && !touching().any(|(a, _)| a.oneway != 0) {
        flags |= match road.passing[i] {
            [true, true] => 0,
            [false, false] => station_flags::NO_PASSING,
            [true, false] => station_flags::NO_PASSING | station_flags::PASSING_WITH,
            [false, true] => station_flags::NO_PASSING | station_flags::PASSING_AGAINST,
        };
    }
    let units = |m: f64| to_units(m).clamp(0, i32::from(u16::MAX)) as u16;
    Station {
        center: QPoint::from_world(WorldPos::new(s.pos.x, s.pos.y, s.up), id.origin()),
        right: [s.right.x, s.right.y].map(|v| (v * 32767.0).round() as i16),
        half_width: units(s.half_width),
        shoulder: s.shoulders.map(units),
        paved: s.paved.map(units),
        edge_rise: [s.left_slope, s.right_slope].map(|v| to_units(v * s.half_width) as i16),
        flags,
        along: s.along as f32,
    }
}

fn junction_patch(m: &Mouth, id: ChunkId, net: &Network, roads: &[Road]) -> JunctionPatch {
    let arm = &roads[m.arm];
    JunctionPatch {
        road: m.arm as u32,
        surface: arm.attrs(arm.drawn[0], &net.attrs).surface,
        vertices: m
            .vertices
            .iter()
            .map(|&(p, up, part)| {
                (
                    QPoint::from_world(WorldPos::new(p.x, p.y, up), id.origin()),
                    part,
                )
            })
            .collect(),
        indices: m.indices.clone(),
    }
}

pub(crate) fn yaw_units(direction: DVec2) -> u16 {
    let turns = libm::atan2(direction.x, direction.y) / std::f64::consts::TAU;
    (turns.rem_euclid(1.0) * 65536.0).round() as u32 as u16
}

fn place_objects(
    island: Island,
    net: &Network,
    roads: &[Road],
    ground: &Ground,
    courts: &Forecourts,
    occupied: &[DVec2],
    rails: &Rails,
) -> BTreeMap<ChunkId, Vec<ObjectPlacement>> {
    let mut poles = Index::default();
    for (i, &at) in occupied.iter().enumerate() {
        poles.add(i, [at - BESIDE_POLES, at + BESIDE_POLES]);
    }
    let along_road = |&r: &usize| {
        let road = &roads[r];
        let mut out: Vec<(ChunkId, ObjectPlacement)> = Vec::new();
        let mut place = |kind, p: DVec2, up: f64, yaw: u16, size: [f64; 3]| {
            let id = ChunkId::containing(island, p);
            let object = ObjectPlacement {
                kind,
                position: QPoint::from_world(WorldPos::new(p.x, p.y, up), id.origin()),
                yaw,
                size_cm: size.map(|v| (v * 100.0).round().clamp(1.0, 65535.0) as u16),
            };
            out.push((id, object));
        };
        let mut next_pier = f64::NEG_INFINITY;
        let mut next_post = 0.0;
        for i in road.drawn[0]..road.drawn[1] {
            let s = &road.stations[i];
            let attrs = road.attrs(i, &net.attrs);
            if attrs.bridge {
                if next_pier == f64::NEG_INFINITY {
                    next_pier = s.along + PIER_SPACING / 2.0;
                }
                if s.along >= next_pier {
                    next_pier = s.along + PIER_SPACING;
                    let foot = ground.height(s.pos) - 1.0;
                    // Top ends inside the 1.1 m deep deck.
                    let height = s.up - 0.6 - foot;
                    let blocked = ground.distance_below(s.pos) < PIER_CLEARANCE;
                    if height > 1.0 && !blocked {
                        let width = 2.0 * s.half_width - 1.0;
                        let size = [width, height, 1.2];
                        place(
                            ObjectKind::BridgePier,
                            s.pos,
                            foot,
                            yaw_units(s.forward()),
                            size,
                        );
                    }
                }
                continue;
            }
            next_pier = f64::NEG_INFINITY;
            let in_mouth = road.in_junction(i);
            if s.along >= next_post
                && !in_mouth
                && !attrs.tunnel
                && !has_lamps(attrs.class, ground, s.pos)
                && !has_walks(attrs.class, ground, s.pos)
            {
                next_post = s.along + POST_SPACING;
                for side in [-1.0, 1.0] {
                    let p = s.offset(side * (s.outer(side) + 0.3));
                    let at_lights = poles.at(p).any(|i| occupied[i].distance(p) < BESIDE_POLES);
                    if courts.distance(p) < 1.0
                        || ground.port_distance(p) < 1.0
                        || ground.road_distance(p) < 0.15
                        || at_lights
                        || rails.beside(r, i, side)
                    {
                        continue;
                    }
                    let up = ground.height(p) - 0.1;
                    let yaw = yaw_units(s.forward());
                    place(ObjectKind::GuidePost, p, up, yaw, [0.14, 1.0, 0.14]);
                }
            }
        }
        out
    };
    let all: Vec<usize> = (0..roads.len()).collect();
    let found = in_parallel_near(&all, |&r| roads[r].start(), along_road);
    let mut out: BTreeMap<ChunkId, Vec<ObjectPlacement>> = BTreeMap::new();
    for (id, object) in found.into_iter().flatten() {
        out.entry(id).or_default().push(object);
    }
    out
}

/// Every cell that reaches below sea level, unless it was dug for an underpass.
/// Land below sea level behind a dyke needs real water outlines and is not
/// handled yet.
fn sea_water(tile: &TerrainTile, is_dug: impl Fn(DVec2) -> bool) -> Vec<WaterSurface> {
    let mut cells = vec![0u64; BASE_CELLS];
    for (y, row) in cells.iter_mut().enumerate() {
        for x in 0..BASE_CELLS {
            let corners = [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)];
            let is_sea = |&(x, y): &(usize, usize)| {
                let at = DVec2::new(x as f64, y as f64) * BASE_SPACING;
                tile.base(x, y) < 0 && !is_dug(at)
            };
            if corners.iter().any(is_sea) {
                *row |= 1 << x;
            }
        }
    }
    if cells.iter().all(|&row| row == 0) {
        return Vec::new();
    }
    vec![WaterSurface {
        kind: WaterKind::Sea,
        level: 0,
        cells,
    }]
}

fn find_spawn(source: &RegionSource, roads: &[Road]) -> Result<Spawn> {
    let p = source.island.projection().forward(source.spawn.at);
    let (road, n) = roads
        .iter()
        .map(|r| (r, r.nearest_in(r.drawn[0]..r.drawn[1], p)))
        .min_by(|a, b| a.1.distance.total_cmp(&b.1.distance))
        .ok_or("region has no road to start on")?;
    let s = road.at(n.interval, n.t);
    let wanted = source.spawn.heading_deg.to_radians();
    let wanted = DVec2::new(libm::sin(wanted), libm::cos(wanted));
    let sign = if s.forward().dot(wanted) >= 0.0 {
        1.0
    } else {
        -1.0
    };
    let forward = s.forward() * sign;
    // Middle of the left lane.
    let at = s.pos - s.right * sign * (s.half_width / 2.0);
    Ok(Spawn {
        east: at.x,
        north: at.y,
        heading_deg: libm::atan2(forward.x, forward.y)
            .to_degrees()
            .rem_euclid(360.0),
    })
}

fn write_report(
    source: &RegionSource,
    net: &Network,
    roads: &[Road],
    field: &HeightField,
    chunks: usize,
    overrides: &Overrides,
) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "Region: {}", source.name);
    if source.synthetic {
        let _ = writeln!(out, "DATA BUATAN: bukan lokasi asli");
    }
    let gaps = field.stats();
    let _ = writeln!(
        out,
        "Chunk: {}, simpangan: {}, lubang DEM ditambal: {} ({} sel), sel laut: {}",
        chunks,
        net.junctions.len(),
        gaps.filled_holes,
        gaps.filled_cells,
        gaps.sea_cells
    );
    if field.cleared() > 0.0 {
        let _ = writeln!(
            out,
            "Tanah di bawah kota padat: {:.0} km2, perkiraan. Data ketinggian mengukur atap gedung",
            field.cleared() / 1e6
        );
    }
    let points = || roads.iter().flat_map(|r| r.stations.iter().step_by(20));
    if let Some(s) = points().find(|s| !field.is_covered(s.pos)) {
        let without = points().filter(|s| !field.is_covered(s.pos)).count();
        let at = source.island.projection().inverse(s.pos);
        let warning = format!(
            "PERINGATAN: {without} dari {} titik jalan tidak punya data ketinggian dan ada di laut, \
             misalnya {:.5}, {:.5}. Periksa daftar `dem` di region.toml.",
            points().count(),
            at.lat,
            at.lon
        );
        eprintln!("{warning}");
        let _ = writeln!(out, "{warning}");
    }
    for (r, road) in roads.iter().enumerate() {
        let _ = writeln!(out, "\nJalan {r}: {:.0} m", road.length());
        if road.grade_excess > 1.0 {
            let _ = writeln!(
                out,
                "  PERINGATAN: kemiringan harus {:.2}x batas untuk mencapai simpangan",
                road.grade_excess
            );
        }
        let mut start = 0;
        while start < road.intervals.len() {
            let attr = road.intervals[start].0;
            let mut end = start;
            while end < road.intervals.len() && road.intervals[end].0 == attr {
                end += 1;
            }
            let a = &net.attrs[attr];
            let s = &road.stations[start..=end];
            let grade = s
                .windows(2)
                .map(|w| (w[1].up - w[0].up).abs() / (w[1].along - w[0].along))
                .fold(0.0, f64::max);
            let radius = s
                .windows(3)
                .map(|w| {
                    let (a, b) = (w[1].pos - w[0].pos, w[2].pos - w[1].pos);
                    (a.length() + b.length()) / 2.0 / crate::angle_between(a, b).abs().max(1e-9)
                })
                .fold(f64::INFINITY, f64::min);
            let earth = || (start..=end).map(|i| road.stations[i].up - road.ground[i]);
            let _ = writeln!(
                out,
                "  way {}: {}{}, {:.0} m, lebar {:.1} m ({} lajur, bahu {:.1} m{}), naik {:.0} -> {:.0} m, tanjakan maks {:.1}% (batas {:.0}%), radius min {:.0} m, timbunan {:.1} m, galian {:.1} m{}",
                a.way,
                class_name(a.class),
                if a.bridge { " (jembatan)" } else { "" },
                s[s.len() - 1].along - s[0].along,
                a.half_width * 2.0,
                a.lanes,
                a.shoulders[0],
                paved_note(a.paved),
                s[0].up,
                s[s.len() - 1].up,
                grade * 100.0,
                a.max_grade * 100.0,
                radius,
                if a.bridge {
                    0.0
                } else {
                    earth().fold(0.0, f64::max)
                },
                if a.bridge {
                    0.0
                } else {
                    -earth().fold(0.0, f64::min)
                },
                estimate_note(a.estimated),
            );
            if let Some(o) = overrides.ways.get(&a.way.to_string()) {
                let _ = writeln!(out, "    override: {}", o.note);
            }
            if let Some(link) = overrides.link(a.way) {
                let _ = writeln!(out, "    BUATAN, tidak ada di peta: {}", link.note);
            }
            start = end;
        }
    }
    out
}

fn write_crossings(
    out: &mut String,
    net: &Network,
    overpasses: &[Overpass],
    projection: &geo::Mercator,
) {
    if let Some(low) = overpasses.iter().map(|o| o.clearance).reduce(f64::min) {
        let _ = writeln!(
            out,
            "\nPersilangan tidak sebidang: {}, beda tinggi terkecil {low:.1} m",
            overpasses.len()
        );
    }
    for o in overpasses.iter().filter(|o| o.clearance < 6.0) {
        let at = projection.inverse(o.at);
        let _ = writeln!(
            out,
            "PERINGATAN: jalan {} hanya {:.1} m di atas jalan {} di {:.5}, {:.5}",
            o.upper, o.clearance, o.lower, at.lat, at.lon
        );
    }
    for note in &net.notes {
        let _ = writeln!(out, "Catatan: {note}");
    }
}

fn paved_note([outer, inner]: [f64; 2]) -> String {
    if outer.max(inner) > 0.0 {
        format!(", beraspal paling lebar {outer:.2} m di luar dan {inner:.2} m di dalam")
    } else {
        String::new()
    }
}

fn estimate_note(bits: u8) -> String {
    let names: Vec<&str> = [
        (estimated::LANES, "lajur"),
        (estimated::WIDTH, "lebar"),
        (estimated::SURFACE, "permukaan"),
        (estimated::MAXSPEED, "batas kecepatan"),
    ]
    .into_iter()
    .filter(|(bit, _)| bits & bit != 0)
    .map(|(_, name)| name)
    .collect();
    if names.is_empty() {
        String::new()
    } else {
        format!(", perkiraan: {}", names.join(", "))
    }
}

/// Builds a region into a folder. Chunks are written as soon as they are
/// finished, so a long region needs no more memory for them than a short one.
/// The result has everything but the chunks.
pub fn build_into(source_dir: &Path, defaults: &RoadDefaults, out: &Path) -> Result<Built> {
    let begin = || clear(out);
    let built = build(source_dir, defaults, begin, |chunk| {
        write(out, &chunk_file_name(chunk.id), &encode_chunk(&chunk))
    })?;
    write(out, FAR_FILE, &built.far.encode())?;
    if let Some(name) = &built.manifest.skyline {
        write(out, name, &built.skyline.encode())?;
    }
    let atlas = toml::to_string(&built.atlas).map_err(|e| e.to_string())?;
    write(out, ATLAS_FILE, atlas.as_bytes())?;
    write(out, REPORT_FILE, built.report.as_bytes())?;
    let manifest = toml::to_string(&built.manifest).map_err(|e| e.to_string())?;
    // Last, so an interrupted build is not mistaken for a complete one.
    write(out, MANIFEST_FILE, manifest.as_bytes())?;
    clock::mark("written");
    Ok(built)
}

/// Takes away the chunks and the manifest of an earlier build, and nothing else.
fn clear(out: &Path) -> Result<()> {
    let chunk_dir = out.join("chunks");
    in_file(std::fs::create_dir_all(&chunk_dir), &chunk_dir)?;
    let manifest = out.join(MANIFEST_FILE);
    if manifest.exists() {
        in_file(std::fs::remove_file(&manifest), &manifest)?;
    }
    for entry in in_file(std::fs::read_dir(&chunk_dir), &chunk_dir)?.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "lnc") {
            in_file(std::fs::remove_file(&path), &path)?;
        }
    }
    Ok(())
}

fn write(out: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    let path = out.join(name);
    in_file(std::fs::write(&path, bytes), &path)
}

/// Reads the manifest and checks its version.
pub fn read_manifest(dir: &Path) -> Result<RegionManifest> {
    let manifest: RegionManifest = read_toml(&dir.join(MANIFEST_FILE))?;
    if manifest.format_version != FORMAT_VERSION {
        return Err(format!(
            "{}: {}",
            dir.display(),
            FormatError::WrongVersion(manifest.format_version)
        ));
    }
    Ok(manifest)
}

/// Copies a map into a folder where all chunks lie in a few large files, and
/// makes sure that they read back the same. Returns how many files.
pub fn pack(map: &Path, out: &Path, limit: u32) -> Result<u32> {
    let manifest = read_manifest(map)?;
    if out.exists() {
        return Err(format!("{} already exists", out.display()));
    }
    in_file(std::fs::create_dir_all(out), out)?;
    let source = ChunkStore::open(map)?;
    let ids = || {
        let chunks = manifest.chunks.iter();
        chunks.map(|c| ChunkId::new(manifest.island, c[0], c[1]))
    };
    let volumes = pack_chunks(out, limit, ids().map(|id| (id, source.read(id))))?;
    let skyline = manifest.skyline.as_deref();
    for name in [MANIFEST_FILE, ATLAS_FILE, &manifest.far_terrain]
        .into_iter()
        .chain(skyline)
    {
        let (from, to) = (map.join(name), out.join(name));
        in_file(std::fs::copy(&from, &to), &from)?;
    }
    let packed = ChunkStore::open(out)?;
    for id in ids() {
        if packed.read(id)? != source.read(id)? {
            return Err(format!("chunk {id} changed while packing"));
        }
    }
    Ok(volumes)
}

pub fn read_chunk(dir: &Path, id: ChunkId) -> Result<Chunk> {
    let path = dir.join(chunk_file_name(id));
    in_file(decode_chunk(&ChunkStore::open(dir)?.read(id)?), &path)
}
