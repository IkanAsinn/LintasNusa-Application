//! Checks on the complete sample regions, from source files to encoded chunks.

mod common;

use common::*;
use geo::ChunkId;
use glam::{DVec2, Vec3};
use map_builder::sample::{EAST, WEST};
use map_format::*;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

type Key = (i64, i64, i64);

/// Exact key of a vertex in island-wide storage units, split in four.
fn world_key(id: ChunkId, p: Vec3) -> Key {
    let o = id.origin();
    let units = |v: f64| {
        let scaled = v * 4096.0;
        assert_eq!(scaled, scaled.round(), "vertex is off the storage grid");
        scaled as i64
    };
    (
        units(o.x + f64::from(p.x)),
        units(o.y - f64::from(p.z)),
        units(f64::from(p.y)),
    )
}

#[test]
fn sample_covers_the_required_features() {
    let Region { built, chunks } = east();
    assert_eq!(chunks.len(), 100);
    assert!(built.manifest.synthetic && chunks.values().all(|c| c.synthetic));
    assert!(built.manifest.attribution.contains("buatan"));
    assert_eq!(built.network.junctions.len(), 2);
    let bridges = built.network.attrs.iter().filter(|a| a.bridge).count();
    assert_eq!(bridges, 1);
    assert!(chunks.values().any(|c| !c.water.is_empty()));
    assert!(built.roads[0].length() > 10_000.0);
}

#[test]
fn the_western_island_is_smaller_lower_and_has_a_ring_road() {
    let Region { built, chunks } = west();
    assert_eq!(chunks.len(), 64);
    assert!(built.manifest.synthetic && chunks.values().all(|c| c.synthetic));
    assert_eq!(built.manifest.island, geo::Island::Sumatra);
    assert!(built.manifest.attribution.contains("buatan"));
    assert_eq!(built.network.junctions.len(), 1);
    assert!(chunks.values().all(|c| c.signals.is_empty()));
    // Whoever comes down from the hills gives way to the road from the port.
    let mut controls: Vec<_> = chunks
        .values()
        .flat_map(|c| &c.lanes)
        .filter(|l| l.junction != NO_JUNCTION && l.kind == LaneKind::Drive)
        .map(|l| l.control)
        .collect();
    controls.sort_by_key(|&c| c == LaneControl::GiveWay);
    use LaneControl::{Free, GiveWay};
    assert_eq!(controls, [Free, Free, GiveWay]);
    // One road: from the port and once around.
    assert_eq!(built.roads.len(), 1);
    let node = built.roads[0].passes.values().next().unwrap();
    let to_port = built.roads[0].stations[*node].along;
    let long = built.roads[0].length() - to_port;
    let long = long.max(to_port);
    assert!((8_000.0..10_000.0).contains(&long), "{long} m");
    let heights = chunks.values().flat_map(|c| &c.terrain.heights);
    let top = f64::from(*heights.max().unwrap()) / 1024.0;
    println!("ring road {long:.0} m, highest ground {top:.0} m");
    assert!((80.0..125.0).contains(&top));
}

#[test]
fn terrain_edges_of_neighbouring_chunks_are_identical() {
    both().into_iter().for_each(check_neighbours);
}

fn check_neighbours(r: &Region) {
    let mut checked = 0;
    for (id, a) in &r.chunks {
        for (dx, dy) in [(1, 0), (0, 1)] {
            let Some(b) = r.chunks.get(&id.offset(dx, dy)) else {
                continue;
            };
            let n = BASE_CELLS;
            for i in 0..BASE_VERTS {
                let (pa, pb) = if dx == 1 {
                    ((n, i), (0, i))
                } else {
                    ((i, n), (i, 0))
                };
                let index = |p: (usize, usize)| p.1 * BASE_VERTS + p.0;
                assert_eq!(a.terrain.heights[index(pa)], b.terrain.heights[index(pb)]);
                assert_eq!(a.terrain.normals[index(pa)], b.terrain.normals[index(pb)]);
                assert_eq!(a.terrain.classes[index(pa)], b.terrain.classes[index(pb)]);
            }
            checked += 1;
        }
    }
    // Neighbours in a square of chunks.
    let side = r.chunks.len().isqrt();
    assert_eq!(checked, 2 * side * (side - 1));
}

#[test]
fn drawn_terrain_has_no_open_edge_between_chunks() {
    both().into_iter().for_each(check_triangles);
}

fn check_triangles(r: &Region) {
    // Every edge of every triangle in the region needs a partner running the
    // other way, except on the outer border of the region.
    let mut open: HashSet<(Key, Key)> = HashSet::new();
    for (id, chunk) in &r.chunks {
        for t in terrain_mesh(&chunk.terrain).triangles() {
            let k = t.map(|p| world_key(*id, p));
            for i in 0..3 {
                let (a, b) = (k[i], k[(i + 1) % 3]);
                if !open.remove(&(b, a)) {
                    assert!(open.insert((a, b)), "edge used twice in one direction");
                }
            }
        }
    }
    let ids = || r.chunks.keys();
    let side = |v: i32| i64::from(v) * 512 * 4096;
    let (x0, x1) = (
        side(ids().map(|c| c.x).min().unwrap()),
        side(ids().map(|c| c.x).max().unwrap() + 1),
    );
    let (y0, y1) = (
        side(ids().map(|c| c.y).min().unwrap()),
        side(ids().map(|c| c.y).max().unwrap() + 1),
    );
    for (a, b) in open {
        let border =
            (a.0 == b.0 && (a.0 == x0 || a.0 == x1)) || (a.1 == b.1 && (a.1 == y0 || a.1 == y1));
        assert!(border, "crack between {a:?} and {b:?}");
    }
}

#[test]
fn road_pieces_join_exactly_across_chunks() {
    both().into_iter().for_each(check_joints);
}

fn check_joints(r: &Region) {
    // Every drawn interval is stored once, and the cross-section shared by two
    // pieces has identical vertices in both chunks.
    let mut intervals: BTreeSet<(u32, u32)> = BTreeSet::new();
    let mut sections: HashMap<(u32, u32), Vec<Key>> = HashMap::new();
    let mut shared = 0;
    for (id, chunk) in &r.chunks {
        for strip in &chunk.roads {
            let mesh = road_mesh(strip);
            let per_station = mesh.positions.len() / strip.stations.len();
            for i in 0..strip.stations.len() as u32 {
                let station = strip.first_station + i;
                if i + 1 < strip.stations.len() as u32 {
                    assert!(intervals.insert((strip.road, station)), "stored twice");
                }
                let from = i as usize * per_station;
                let keys: Vec<_> = mesh.positions[from..from + per_station]
                    .iter()
                    .map(|&p| world_key(*id, p))
                    .collect();
                if let Some(other) = sections.insert((strip.road, station), keys.clone()) {
                    assert_eq!(other, keys, "road {} station {station}", strip.road);
                    shared += 1;
                }
            }
        }
    }
    for (r, road) in r.built.roads.iter().enumerate() {
        for i in road.drawn[0]..road.drawn[1] {
            assert!(intervals.contains(&(r as u32, i as u32)), "gap in road {r}");
        }
    }
    assert!(shared > 20, "the road should cross many chunk borders");
}

#[test]
fn terrain_never_covers_the_pavement() {
    both().into_iter().for_each(check_clearance);
}

fn check_clearance(r: &Region) {
    let mut points = 0;
    let mut smallest = f64::INFINITY;
    let mut largest: f64 = 0.0;
    let mut largest_at = DVec2::ZERO;
    for (id, chunk) in &r.chunks {
        let mut check = |t: [Vec3; 3], bridge: bool| {
            // A grid of points on the triangle, corners included.
            for i in 0..=6 {
                for j in 0..=6 - i {
                    let (u, v) = (i as f32 / 6.0, j as f32 / 6.0);
                    let p = t[0] + (t[1] - t[0]) * u + (t[2] - t[0]) * v;
                    let world = id.origin() + DVec2::new(f64::from(p.x), -f64::from(p.z));
                    let gap = f64::from(p.y) - r.ground_at(world);
                    points += 1;
                    smallest = smallest.min(gap);
                    if !bridge && gap > largest {
                        (largest, largest_at) = (gap, world);
                    }
                    assert!(gap > 0.0, "ground {:.3} m above road at {world}", -gap);
                }
            }
        };
        for strip in &chunk.roads {
            let mesh = road_mesh(strip);
            for (n, t) in mesh.triangles().enumerate() {
                // Six bands per interval; the two in the middle are pavement.
                if (2..4).contains(&(n / 2 % 6)) {
                    let i = n / 12;
                    let bridge = strip.stations[i..=i + 1]
                        .iter()
                        .any(|s| s.has(station_flags::BRIDGE));
                    check(t, bridge);
                }
            }
        }
        for patch in &chunk.junctions {
            let mesh = junction_mesh(patch);
            for (n, t) in mesh.triangles().enumerate() {
                let first = patch.indices[n * 3] as usize;
                if patch.vertices[first].1 == PatchPart::Pavement {
                    check(t, false);
                }
            }
        }
    }
    println!("{points} points, clearance {smallest:.3} to {largest:.3} m");
    assert!(points > 100_000);
    assert!(
        largest < 0.75,
        "road floats {largest} m above the ground at {largest_at}"
    );
}

/// Half the width, then the reach to the back and front, in metres.
fn outline(o: &ObjectPlacement) -> Option<[f64; 3]> {
    use ObjectKind::*;
    Some(match o.kind {
        HouseGable | HouseHip => [5.1, 4.5, 4.9],
        HouseModern => [5.0, 4.6, 4.0],
        HouseStilts => [4.2, 3.8, 5.4],
        Shophouse => [4.8, 5.2, 4.8],
        Workshop => [3.8, 3.0, 3.9],
        Warung => [2.5, 1.8, 2.7],
        Kiosk => [1.5, 0.9, 2.4],
        GuardPost => [1.2, 0.9, 1.2],
        FenceWall | FenceWood => [5.0, 0.2, 0.2],
        Banner | Bench => [0.9, 0.3, 0.3],
        // The pole; the arm hangs over the road on purpose.
        StreetLamp => [0.2, 0.2, 0.2],
        Paving => {
            let [wide, _, long] = o.size_cm.map(|v| f64::from(v) / 200.0);
            [wide, long, long]
        }
        _ => return None,
    })
}

#[test]
fn village_things_stay_off_the_pavement() {
    both().into_iter().for_each(check_village);
}

fn check_village(r: &Region) {
    let mut roads = Vec::new();
    for (id, chunk) in &r.chunks {
        for strip in &chunk.roads {
            for pair in strip.stations.windows(2) {
                let [a, b] = [0, 1].map(|i| pair[i].center.to_world(id.origin()).plane());
                let width = pair[0].half_width_m().max(pair[1].half_width_m());
                roads.push((a, b - a, width));
            }
        }
    }
    let (mut things, mut closest, mut on_road) = (0, f64::INFINITY, Vec::new());
    for (id, chunk) in &r.chunks {
        for o in &chunk.objects {
            let Some([half, back, front]) = outline(o) else {
                continue;
            };
            things += 1;
            let at = o.position.to_world(id.origin()).plane();
            let turn = f64::from(o.yaw) / 65536.0 * std::f64::consts::TAU;
            let ahead = DVec2::new(turn.sin(), turn.cos());
            let right = DVec2::new(ahead.y, -ahead.x);
            let near: Vec<_> = roads.iter().filter(|r| r.0.distance(at) < 60.0).collect();
            let mut gap = f64::INFINITY;
            for i in 0..=8 {
                for j in 0..=8 {
                    let (x, y) = (f64::from(i) / 4.0 - 1.0, f64::from(j) / 8.0);
                    let p = at + right * half * x + ahead * (y * (back + front) - back);
                    for (start, along, width) in &near {
                        let t = (p - start).dot(*along) / along.length_squared().max(1e-9);
                        let nearest = start + along * t.clamp(0.0, 1.0);
                        gap = gap.min(nearest.distance(p) - width);
                    }
                }
            }
            closest = closest.min(gap);
            if gap < 0.0 {
                on_road.push(format!("{:?} at {at} by {:.2} m", o.kind, -gap));
            }
        }
    }
    println!("{things} things, closest {closest:.2} m from the pavement");
    assert!(things > 1000);
    assert!(
        on_road.is_empty(),
        "{} on a road: {on_road:#?}",
        on_road.len()
    );
}

#[test]
fn grades_respect_limits_and_the_steep_override_is_kept() {
    both().into_iter().for_each(check_grades);
}

fn check_grades(r: &Region) {
    let built = &r.built;
    let mut steepest = BTreeMap::new();
    for road in &built.roads {
        assert_eq!(road.grade_excess, 1.0);
        for (i, w) in road.stations.windows(2).enumerate() {
            let grade = (w[1].up - w[0].up).abs() / (w[1].along - w[0].along);
            // Where two limits meet, the transition is rounded over some metres.
            let limit = (i.saturating_sub(12)..(i + 12).min(road.intervals.len()))
                .map(|k| road.attrs(k, &built.network.attrs).max_grade)
                .fold(0.0, f64::max);
            assert!(grade <= limit + 1e-6, "{grade} over {limit} at {i}");
            let way = road.attrs(i, &built.network.attrs).way;
            let entry = steepest.entry(way).or_insert(0.0f64);
            *entry = entry.max(grade);
        }
    }
    if r.built.manifest.name == east().built.manifest.name {
        assert!(steepest[&-7] > 0.15, "steep section was flattened");
    }
}

#[test]
fn bridge_deck_stays_above_the_flooded_valley() {
    let mut lowest = f64::INFINITY;
    let mut deepest: f64 = 0.0;
    for (id, chunk) in &east().chunks {
        for s in chunk.roads.iter().flat_map(|r| &r.stations) {
            if s.has(station_flags::BRIDGE) {
                let p = s.center.to_world(id.origin());
                lowest = lowest.min(p.up);
                deepest = deepest.max(p.up - east().ground_at(p.plane()));
            }
        }
    }
    assert!(lowest > 6.0, "deck at {lowest} m");
    assert!(
        deepest > 8.0,
        "valley under the bridge is only {deepest} m deep"
    );
}

#[test]
fn lane_graph_is_connected_and_drives_on_the_left() {
    both().into_iter().for_each(check_lanes);
}

fn check_lanes(r: &Region) {
    let mut pieces: HashMap<LaneRef, (ChunkId, &LanePiece)> = HashMap::new();
    for (id, chunk) in &r.chunks {
        for l in &chunk.lanes {
            let key = LaneRef {
                chunk: (id.x, id.y),
                lane: l.lane,
                piece: l.piece,
            };
            assert!(pieces.insert(key, (*id, l)).is_none());
        }
    }
    let world = |id: ChunkId, p: QPoint| {
        let p = p.to_world(id.origin());
        (p.east, p.north, p.up)
    };
    for (id, piece) in pieces.values() {
        assert!(piece.points.len() >= 2);
        for next in &piece.next {
            let (other_id, other) = pieces.get(next).expect("dangling lane reference");
            assert_eq!(
                world(*id, *piece.points.last().unwrap()),
                world(*other_id, other.points[0])
            );
        }
        if piece.next.is_empty() {
            assert_eq!(piece.kind, LaneKind::Drive, "connector leads nowhere");
        }
    }

    // Driving direction must have the road's centre on its right-hand side.
    let mut compared = 0;
    for (id, piece) in pieces.values().filter(|p| p.1.kind == LaneKind::Drive) {
        let middle = piece.points.len() / 2;
        let (a, b) = (piece.points[middle - 1], piece.points[middle]);
        let direction = DVec2::new(f64::from(b.east - a.east), f64::from(b.north - a.north));
        let p = b.to_world(id.origin()).plane();
        let nearest = r.chunks[id]
            .roads
            .iter()
            .filter(|r| r.road == piece.road)
            .flat_map(|r| &r.stations)
            .map(|s| s.center.to_world(id.origin()).plane())
            .min_by(|x, y| x.distance(p).total_cmp(&y.distance(p)));
        let Some(center) = nearest else { continue };
        assert!(
            direction.perp_dot(center - p) < 0.0,
            "lane on the right side"
        );
        compared += 1;
    }
    assert!(compared > 40);

    // The loop can be driven in both directions: the connectors through the
    // two junctions and those where the road narrows lead back to themselves.
    // The others start from or end at a dead-end road.
    let returns = |start: LaneRef| {
        let mut seen = HashSet::new();
        let mut open = vec![start];
        while let Some(k) = open.pop() {
            for n in &pieces[&k].1.next {
                if *n == start {
                    return true;
                }
                if seen.insert(*n) {
                    open.push(*n);
                }
            }
        }
        false
    };
    let mut loops: Vec<u32> = pieces
        .iter()
        .filter(|(k, (_, l))| l.kind == LaneKind::Connector && returns(**k))
        .map(|(k, _)| k.lane)
        .collect();
    loops.sort_unstable();
    loops.dedup();
    // The eastern loop has two junctions and a change of width.
    let wanted = if r.built.network.junctions.len() == 1 {
        2
    } else {
        6
    };
    assert_eq!(loops.len(), wanted, "the loop must be closed both ways");
}

/// The lights of the sample, with the chunk they are stored in.
fn sample_lights() -> (ChunkId, &'static SignalPlan) {
    let mut plans = east()
        .chunks
        .iter()
        .flat_map(|(id, c)| c.signals.iter().map(|s| (*id, s)));
    let only = plans.next().expect("the sample has traffic lights");
    assert!(plans.next().is_none());
    only
}

#[test]
fn junction_lanes_obey_lights_or_signs() {
    let (id, plan) = sample_lights();
    let middle = plan.middle.to_world(id.origin()).plane();
    let mut groups = BTreeSet::new();
    let mut numbers = BTreeSet::new();
    let (mut free, mut giving_way) = (0, 0);
    let (mut painted, mut stops) = (BTreeSet::new(), 0);
    for (id, chunk) in &east().chunks {
        for lane in &chunk.lanes {
            assert_eq!(lane.passing.len() + 1, lane.points.len());
            if lane.junction == NO_JUNCTION {
                assert_eq!(lane.control, LaneControl::Free);
                continue;
            }
            numbers.insert(lane.junction);
            assert!(lane.passing.iter().all(|p| !p) || lane.kind == LaneKind::Drive);
            if lane.kind == LaneKind::Connector {
                assert_eq!(lane.control, LaneControl::Free);
                continue;
            }
            let end = lane.points[lane.points.len() - 1].to_world(id.origin());
            match lane.control {
                LaneControl::Signal(group) => {
                    assert_eq!(lane.junction, plan.junction);
                    assert!(end.plane().distance(middle) < 20.0);
                    assert!(groups.insert(group), "one lane per approach here");
                    // Two poles, seen by drivers who arrive here.
                    let b = lane.points[lane.points.len() - 2].to_world(id.origin());
                    let ahead = (end.plane() - b.plane()).normalize();
                    let own = plan.heads.iter().filter(|h| h.group == group);
                    let mut heads = 0;
                    for h in own {
                        let turn = f64::from(h.yaw) / 65536.0 * std::f64::consts::TAU;
                        assert!(DVec2::new(turn.sin(), turn.cos()).dot(ahead) > 0.95);
                        heads += 1;
                    }
                    assert_eq!(heads, 2);
                }
                LaneControl::GiveWay => giving_way += 1,
                LaneControl::Free => free += 1,
            }
        }
        for strip in &chunk.roads {
            for (i, s) in strip.stations.iter().enumerate() {
                if s.has(station_flags::STOP_LINE) {
                    painted.insert((strip.road, strip.first_station + i as u32));
                    stops += 1;
                }
            }
        }
    }
    assert_eq!(numbers.len(), 2);
    assert_eq!(groups, BTreeSet::from([0, 1, 2]));
    assert_eq!((free, giving_way), (2, 1));
    assert!(painted.len() == 3 && stops >= 3);
    // One approach after the other.
    let open: Vec<u8> = plan.phases.iter().map(|p| p.groups).collect();
    assert_eq!(open, [1, 2, 4]);
}

#[test]
fn signal_poles_stand_on_the_ground_beside_the_road() {
    let (id, plan) = sample_lights();
    for h in &plan.heads {
        let at = h.position.to_world(id.origin());
        let gap = at.up - east().ground_at(at.plane());
        assert!(
            (-0.35..0.05).contains(&gap),
            "foot {gap} m above the ground"
        );
        for road in &east().built.roads {
            let n = road.nearest_in(0..road.intervals.len(), at.plane());
            let s = road.at(n.interval, n.t);
            assert!(n.distance > s.half_width + s.shoulder.min(0.8));
        }
        for o in east().chunks.values().flat_map(|c| {
            let origin = c.id.origin();
            c.objects
                .iter()
                .map(move |o| (o.kind, o.position.to_world(origin)))
        }) {
            let distance = o.1.plane().distance(at.plane());
            assert!(distance > 1.0, "{:?} stands {distance} m from a light", o.0);
        }
    }
}

#[test]
fn passing_marks_agree_with_the_lanes() {
    both().into_iter().for_each(check_passing);
}

fn check_passing(r: &Region) {
    // The painted line and the lanes of both directions tell the same story.
    let built = &r.built;
    let mut flags: HashMap<(u32, u32), u8> = HashMap::new();
    for strip in r.chunks.values().flat_map(|c| &c.roads) {
        for (i, s) in strip.stations.iter().enumerate() {
            let old = flags.insert((strip.road, strip.first_station + i as u32), s.flags);
            assert!(old.is_none_or(|o| o == s.flags));
        }
    }
    let (mut open, mut closed) = (0.0, 0.0);
    for (id, chunk) in &r.chunks {
        for lane in chunk.lanes.iter().filter(|l| l.kind == LaneKind::Drive) {
            let road = &built.roads[lane.road as usize];
            for (pair, &allowed) in lane.points.windows(2).zip(&lane.passing) {
                let [a, b] = [0, 1].map(|i| pair[i].to_world(id.origin()).plane());
                let i = road
                    .nearest_in(0..road.intervals.len(), (a + b) / 2.0)
                    .interval;
                let with = road.stations[i].forward().dot(b - a) > 0.0;
                let may = [i, i + 1].iter().all(|&i| {
                    let f = flags[&(lane.road, i as u32)];
                    let own = if with {
                        station_flags::PASSING_WITH
                    } else {
                        station_flags::PASSING_AGAINST
                    };
                    f & station_flags::NO_PASSING == 0 || f & own != 0
                });
                assert_eq!(allowed, may, "road {} station {i}", lane.road);
                let a = road.attrs(i, &built.network.attrs);
                if allowed {
                    assert!(a.lanes == 2 && !a.bridge && a.half_width * 2.0 > 5.4);
                    open += pair[0].to_local().distance(pair[1].to_local());
                } else {
                    closed += pair[0].to_local().distance(pair[1].to_local());
                }
            }
        }
    }
    println!("may overtake on {open:.0} m, not on {closed:.0} m");
    assert!(open > 2000.0 && closed > 2000.0);
}

#[test]
fn the_atlas_follows_every_road() {
    both().into_iter().for_each(check_atlas);
}

fn check_atlas(r: &Region) {
    let atlas = &r.built.atlas;
    let at = |p: [i32; 2]| DVec2::new(f64::from(p[0]), f64::from(p[1]));
    let segments: Vec<[DVec2; 2]> = atlas
        .roads
        .iter()
        .flat_map(|r| r.points.windows(2).map(|w| [at(w[0]), at(w[1])]))
        .collect();
    for chunk in r.chunks.values() {
        for s in chunk.roads.iter().flat_map(|r| &r.stations) {
            let p = s.center.to_world(chunk.id.origin()).plane();
            let near = segments.iter().any(|[a, b]| {
                let t = ((p - *a).dot(*b - *a) / (*b - *a).length_squared()).clamp(0.0, 1.0);
                // One metre from simplifying, and less than one from rounding.
                (p - *a - (*b - *a) * t).length() < 2.0
            });
            assert!(near, "{p} is not on the atlas");
        }
    }
    assert!(atlas.roads.iter().all(|r| !r.name.is_empty()));
    // Four from the fuel station and the mapped prayer room, three at the port.
    assert_eq!(atlas.places.len(), 7);
}

#[test]
fn building_twice_gives_identical_files() {
    for (r, name) in both().into_iter().zip([EAST, WEST]) {
        let (first, second) = (&r.built, build(name));
        assert_eq!(first.report, second.report);
        assert_eq!(first.atlas, second.atlas);
        assert_eq!(first.far.encode(), second.far.encode());
        for (a, b) in first.chunks.iter().zip(&second.chunks) {
            assert_eq!(encode_chunk(a), encode_chunk(b), "chunk {}", a.id);
        }
    }
}

#[test]
fn committed_samples_match_the_generator() {
    let dir = std::env::temp_dir().join(format!("lintas-nusa-sample-{}", std::process::id()));
    map_builder::sample::write_samples(&dir).unwrap();
    for name in [EAST, WEST] {
        let committed = source_dir(name);
        for entry in std::fs::read_dir(dir.join(name)).unwrap() {
            let file = entry.unwrap().file_name();
            let fresh = std::fs::read(dir.join(name).join(&file)).unwrap();
            assert!(
                fresh == std::fs::read(committed.join(&file)).unwrap(),
                "{name}/{file:?} differs; run `map-builder sample`"
            );
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn glb_export_is_well_formed() {
    let some: Vec<Chunk> = east().chunks.values().take(3).cloned().collect();
    let glb = map_builder::glb::export(&some).unwrap();
    assert_eq!(&glb[0..4], b"glTF");
    let word = |at: usize| u32::from_le_bytes(glb[at..at + 4].try_into().unwrap()) as usize;
    assert_eq!(word(8), glb.len());
    let json_length = word(12);
    let doc: serde_json::Value = serde_json::from_slice(&glb[20..20 + json_length]).unwrap();
    let binary = word(20 + json_length);
    assert_eq!(doc["buffers"][0]["byteLength"], binary);
    assert_eq!(20 + json_length + 8 + binary, glb.len());
    for view in doc["bufferViews"].as_array().unwrap() {
        let end = view["byteOffset"].as_u64().unwrap() + view["byteLength"].as_u64().unwrap();
        assert!(end as usize <= binary);
        assert_eq!(view["byteOffset"].as_u64().unwrap() % 4, 0);
    }
}
