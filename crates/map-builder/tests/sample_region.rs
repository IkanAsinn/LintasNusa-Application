//! Checks on the complete sample regions, from source files to encoded chunks.

mod common;

use common::*;
use geo::ChunkId;
use glam::DVec2;
use map_builder::sample::{EAST, WEST};
use map_format::*;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

#[test]
fn sample_covers_the_required_features() {
    let (built, chunks) = (east().built(), &east().chunks);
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
    let (built, chunks) = (west().built(), &west().chunks);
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
    both()
        .into_iter()
        .for_each(|r| assert!(check_neighbours(r) > 10));
}

#[test]
fn drawn_terrain_has_no_open_edge_between_chunks() {
    both().into_iter().for_each(check_triangles);
}

#[test]
fn road_pieces_join_exactly_across_chunks() {
    both()
        .into_iter()
        .for_each(|r| assert!(check_joints(r) > 20));
}

#[test]
fn terrain_never_covers_the_pavement() {
    both()
        .into_iter()
        .for_each(|r| assert!(check_clearance(r, 0.75) > 100_000));
}

#[test]
fn village_things_stay_off_the_pavement() {
    both()
        .into_iter()
        .for_each(|r| assert!(check_village(r) > 1000));
}

#[test]
fn grades_respect_limits_and_the_steep_override_is_kept() {
    both().into_iter().for_each(check_grades);
}

fn check_grades(r: &Region) {
    let built = r.built();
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
    if r.manifest.name == east().manifest.name {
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

#[test]
fn there_is_road_under_every_lane() {
    for region in both() {
        check_lane_steps(region);
        check_lane_ground(region);
        check_lane_buried(region);
        check_lane_walls(region);
    }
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
    let wanted = if r.built().network.junctions.len() == 1 {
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
        for road in &east().built().roads {
            let n = road.nearest_in(0..road.intervals.len(), at.plane());
            let s = road.at(n.interval, n.t);
            assert!(n.distance > s.half_width + s.shoulder(n.lateral).min(0.8));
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
    let built = r.built();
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
    let atlas = &r.atlas;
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
        let (first, second) = (r.built(), build(name));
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
