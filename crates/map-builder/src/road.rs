//! Finished roads: stations with position, height, width and crossfall.

use crate::alignment::{SpanRule, smooth_plan};
use crate::dem::HeightField;
use crate::network::{Chain, Crossing, Network, WayAttrs};
use crate::port::{self, RoadEnd};
use crate::profile::{ProfileInput, solve};
use crate::tolls::Plaza;
use crate::{clock, in_parallel, in_parallel_near};
use glam::DVec2;
use map_format::RoadClass;
use std::collections::{BTreeMap, BTreeSet};

/// Distance between cross-sections.
pub const STATION_SPACING: f64 = 3.0;
/// Normal fall from the centre line to both edges.
const CROWN: f64 = 0.02;
const MAX_SUPERELEVATION: f64 = 0.06;
/// Side roads are kept nearly level where they meet the main road.
const LANDING_LENGTH: f64 = 18.0;
const LANDING_GRADE: f64 = 0.04;
/// From the front bumper to the rear axle of a common truck.
const TRUCK: f64 = 8.0;
/// Extra width per lane that is worth building, and the most there is.
const LEAST_WIDENING: f64 = 0.4;
const MOST_WIDENING: f64 = 2.5;
const WIDENING_BLEND: f64 = 15.0;
/// Pavement slope is continued at most this far past its edge.
const EXTENSION: f64 = 6.0;
/// A road that leaves another at a smaller angle than this (its sine) runs
/// beside it as an extra lane until their pavements part.
const MERGE_SINE: f64 = 0.5;
const LONGEST_MERGE: f64 = 300.0;
/// Up to this length a merge goes on along a bridge, if the two roads do not
/// cross within the second distance behind it.
const SHORT_MERGE: f64 = 90.0;
const AFTER_MERGE: f64 = 60.0;
const AFTER_LONG_MERGE: f64 = 200.0;
/// Past the end of a merge its road takes on its own height and slope over
/// this distance.
const MERGE_BLEND: f64 = 45.0;
/// Where a flyover begins this soon after a joint, the street beside it has no
/// part in its ramp.
const EARLY_DECK: f64 = 45.0;
/// And this many metres up or down per metre at most, on average.
const MERGE_GRADE: f64 = 0.06;
/// Room for the tallest vehicles under a bridge, the deck itself, and the
/// crossfall of both roads, from centre line to centre line.
const CLEARANCE: f64 = 5.1 + 1.1 + 0.3;
/// A bridge that needs more than this starts too close to a junction. Without a
/// limit, bridge and junction would lift each other for ever.
const HIGHEST_LIFT: f64 = 14.0;
/// A viaduct longer than this follows the country below it, as high as `VIADUCT`,
/// and is higher only `HUMP` far on both sides of a crossing that needs it.
/// Straight from end to end, the highest crossing would lift kilometres of it,
/// with every other road that crosses above.
const LONG_DECK: f64 = 1000.0;
const VIADUCT: f64 = 7.0;
const HUMP: f64 = 150.0;
const PILLARS: f64 = 200.0;
/// An underpass is dug this deep at most. If that is not enough, because of
/// a junction close by, the road above rises as well.
const DEEPEST: f64 = 9.0;
/// Junctions up to this far from such a crossing are raised as well.
const MOUND_REACH: f64 = 200.0;
const HIGHEST_MOUND: f64 = 5.0;
/// If all that is not enough, its ramps may be steeper than the class allows.
const STEEPEST: f64 = 1.4;

#[derive(Clone, Copy, Debug)]
pub struct RoadStation {
    pub pos: DVec2,
    pub up: f64,
    pub right: DVec2,
    pub half_width: f64,
    /// Left and right shoulder, and how much of them is asphalt.
    pub shoulders: [f64; 2],
    pub paved: [f64; 2],
    /// Height change per metre away from the centre, on each side.
    pub left_slope: f64,
    pub right_slope: f64,
    pub along: f64,
}

impl RoadStation {
    pub fn forward(&self) -> DVec2 {
        DVec2::new(-self.right.y, self.right.x)
    }

    /// Shoulder on the left (-1) or right (1).
    pub fn shoulder(&self, side: f64) -> f64 {
        self.shoulders[usize::from(side > 0.0)]
    }

    pub fn paved(&self, side: f64) -> f64 {
        self.paved[usize::from(side > 0.0)]
    }

    /// From the centre line to the outer edge of the shoulder.
    pub fn outer(&self, side: f64) -> f64 {
        self.half_width + self.shoulder(side)
    }

    /// Point on the pavement plane, `t` metres right of the centre line.
    pub fn offset(&self, t: f64) -> DVec2 {
        self.pos + self.right * t
    }
}

/// Where a road joins another one at a small angle.
#[derive(Clone, Copy, Debug)]
pub struct Merge {
    pub main: usize,
    /// Station of the main road where both meet.
    pub joint: usize,
    /// First station, counted from the end, whose outer edge is outside the
    /// main road, and the first one where both pavements have parted.
    pub opens: usize,
    pub parts: usize,
    /// 1 if the road leaves to the right of the main road's stations, else -1.
    pub side: f64,
}

/// Part of a main road where another one joins it, and on which side.
#[derive(Clone, Copy, Debug)]
pub struct Opening {
    pub stations: [usize; 2],
    pub side: f64,
}

/// A bridge over another road.
#[derive(Clone, Copy, Debug)]
pub struct Overpass {
    pub at: DVec2,
    pub upper: usize,
    pub lower: usize,
    /// From centre line to centre line.
    pub clearance: f64,
}

#[derive(Clone, Debug)]
pub struct Road {
    pub stations: Vec<RoadStation>,
    /// Attribute index and "against way direction" per interval.
    pub intervals: Vec<(usize, bool)>,
    /// Junction nodes at the ends.
    pub ends: [Option<i64>; 2],
    /// Station of every junction node this road passes through.
    pub passes: BTreeMap<i64, usize>,
    /// First and last station that is drawn as a normal ribbon. The rest of a
    /// side road is covered by the junction patch.
    pub drawn: [usize; 2],
    /// Station ranges inside junctions.
    pub mouths: Vec<Opening>,
    pub openings: Vec<Opening>,
    /// Stations whose left or right edge lies on the deck of another road, which
    /// shares the bridge.
    pub shared: Vec<[bool; 2]>,
    /// Stations of a bridge where a lane leads across the left or right edge.
    pub crossed: BTreeMap<usize, [bool; 2]>,
    /// How this road joins another at its start and end, if at a small angle.
    pub merges: [Option<Merge>; 2],
    /// A ring: its end is its start.
    pub closed: bool,
    /// See [`crate::profile::Profile::grade_excess`].
    pub grade_excess: f64,
    /// Natural ground per station, kept for the report.
    pub ground: Vec<f64>,
    /// May drivers going with and against the stations overtake here? Filled
    /// by [`crate::passing::mark_passing`].
    pub passing: Vec<[bool; 2]>,
    /// Stations where lanes end at traffic lights.
    pub stops: Vec<usize>,
}

/// Closest place on a road's centre line.
#[derive(Clone, Copy, Debug)]
pub struct Nearest {
    pub interval: usize,
    pub t: f64,
    /// Signed distance to the right of the centre line.
    pub lateral: f64,
    pub distance: f64,
}

impl Road {
    pub fn start(&self) -> DVec2 {
        self.stations[0].pos
    }

    pub fn length(&self) -> f64 {
        self.stations.last().map_or(0.0, |s| s.along)
    }

    pub fn nearest_on(&self, interval: usize, p: DVec2) -> Nearest {
        let (a, b) = (&self.stations[interval], &self.stations[interval + 1]);
        let d = b.pos - a.pos;
        let t = ((p - a.pos).dot(d) / d.length_squared()).clamp(0.0, 1.0);
        let off = p - a.pos.lerp(b.pos, t);
        let distance = off.length();
        let side = if off.dot(DVec2::new(d.y, -d.x)) >= 0.0 {
            1.0
        } else {
            -1.0
        };
        Nearest {
            interval,
            t,
            lateral: side * distance,
            distance,
        }
    }

    /// Closest place among a range of intervals.
    pub fn nearest_in(&self, intervals: std::ops::Range<usize>, p: DVec2) -> Nearest {
        intervals
            .map(|i| self.nearest_on(i, p))
            .min_by(|a, b| a.distance.total_cmp(&b.distance))
            .expect("road without intervals")
    }

    /// Station values interpolated inside an interval.
    pub fn at(&self, interval: usize, t: f64) -> RoadStation {
        let (a, b) = (&self.stations[interval], &self.stations[interval + 1]);
        let mix = |x: f64, y: f64| x + (y - x) * t;
        RoadStation {
            pos: a.pos.lerp(b.pos, t),
            up: mix(a.up, b.up),
            right: a.right.lerp(b.right, t).normalize_or(a.right),
            half_width: mix(a.half_width, b.half_width),
            shoulders: [0, 1].map(|k| mix(a.shoulders[k], b.shoulders[k])),
            paved: [0, 1].map(|k| mix(a.paved[k], b.paved[k])),
            left_slope: mix(a.left_slope, b.left_slope),
            right_slope: mix(a.right_slope, b.right_slope),
            along: mix(a.along, b.along),
        }
    }

    /// The same as [`Road::at`], for the half width alone.
    pub fn half_width(&self, n: &Nearest) -> f64 {
        self.between(n, |s| s.half_width)
    }

    /// The same as [`Road::at`], for one value.
    pub fn between(&self, n: &Nearest, value: impl Fn(&RoadStation) -> f64) -> f64 {
        let [a, b] = [n.interval, n.interval + 1].map(|i| value(&self.stations[i]));
        a + (b - a) * n.t
    }

    /// Interval and position in it for a distance along the road.
    pub fn locate(&self, along: f64) -> (usize, f64) {
        let along = along.clamp(0.0, self.length());
        let i = self
            .stations
            .partition_point(|s| s.along <= along)
            .clamp(1, self.stations.len() - 1)
            - 1;
        let (a, b) = (self.stations[i].along, self.stations[i + 1].along);
        (i, (along - a) / (b - a))
    }

    /// Height of the pavement plane, continued a little past the edges.
    pub fn surface(&self, n: &Nearest) -> f64 {
        let t = n.lateral.abs().min(self.half_width(n) + EXTENSION);
        let slope = |s: &RoadStation| {
            if n.lateral < 0.0 {
                s.left_slope
            } else {
                s.right_slope
            }
        };
        self.between(n, |s| s.up) + t * self.between(n, slope)
    }

    /// First and last station of the junction around a station on a through road.
    pub fn mouth_around(&self, at: usize) -> [usize; 2] {
        let all = self.mouths.iter().chain(&self.openings).map(|o| o.stations);
        let around = all.filter(|m| m[0] <= at && at <= m[1]);
        around.fold([at; 2], |[low, high], m| [low.min(m[0]), high.max(m[1])])
    }

    /// Is this station inside a junction or where another road runs into it?
    pub fn in_junction(&self, i: usize) -> bool {
        let mut all = self.mouths.iter().chain(&self.openings);
        all.any(|o| (o.stations[0]..=o.stations[1]).contains(&i))
    }

    /// Station `k` counted from the start (`end` 0) or the end (1).
    pub fn from_end(&self, end: usize, k: usize) -> usize {
        if end == 0 {
            k
        } else {
            self.stations.len() - 1 - k
        }
    }

    pub fn is_drawn(&self, interval: usize) -> bool {
        interval >= self.drawn[0] && interval < self.drawn[1]
    }

    /// Whether a station still lies on the main road that one of the ends joins.
    /// It has its height from there, so raising this road does nothing for it.
    fn is_merged(&self, station: usize) -> bool {
        let last = self.stations.len() - 1;
        let mut ends = self.merges.iter().zip([station, last - station]);
        ends.any(|(m, k)| m.is_some_and(|m| k <= m.parts))
    }

    pub fn attrs<'a>(&self, interval: usize, attrs: &'a [WayAttrs]) -> &'a WayAttrs {
        &attrs[self.intervals[interval].0]
    }
}

/// `ports` are the road ends whose height and direction a ferry port decides.
pub fn build_roads(
    net: &Network,
    field: &HeightField,
    ports: &[RoadEnd],
) -> (Vec<Road>, Vec<Overpass>) {
    let at_port =
        |chain: usize| [0, 1].map(|end| ports.iter().any(|p| (p.chain, p.end) == (chain, end)));
    let mut aside = BTreeMap::new();
    let plan = settle_roads(net, field, &aside, at_port);
    let ports: Vec<_> = (0..net.chains.len()).map(at_port).collect();
    aside = crate::spread::spread(&plan.0, net, &ports);
    clock::mark("room beside ramps");
    let (mut roads, overpasses) = if aside.is_empty() {
        plan
    } else {
        drop(plan);
        settle_roads(net, field, &aside, at_port)
    };
    narrow_shoulders(&mut roads);
    (roads, overpasses)
}

/// Roads with their heights. `aside` is how far the stations of some are moved.
fn settle_roads(
    net: &Network,
    field: &HeightField,
    aside: &BTreeMap<usize, Vec<DVec2>>,
    at_port: impl Fn(usize) -> [bool; 2] + Sync,
) -> (Vec<Road>, Vec<Overpass>) {
    let chains: Vec<usize> = (0..net.chains.len()).collect();
    let start = |&c: &usize| net.chains[c].points[0];
    let mut roads = in_parallel_near(&chains, start, |&c| {
        lay_out(net, c, field, aside.get(&c), at_port(c))
    });
    find_merges(net, &mut roads);
    clock::mark("road plans");

    let mut overpasses: Vec<Lift> = net
        .crossings
        .iter()
        .map(|c| Lift::new(c, &roads, &net.attrs))
        .collect();
    let mut lifted: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut dug: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, o) in overpasses.iter().enumerate() {
        lifted.entry(o.upper).or_default().push(i);
        if o.dug {
            dug.entry(o.lower).or_default().push(i);
        }
    }

    let companions = find_companions(&roads, &net.attrs, &overpasses);
    clock::mark("roads beside each other");
    let mut pulled: Vec<Vec<f64>> = roads.iter().map(|r| vec![0.0; r.stations.len()]).collect();

    // Side roads end at the height of the road they join. That road may itself
    // end on another one, and bridges follow the roads below them, so repeat
    // until nothing moves.
    let mut joint_height: BTreeMap<i64, f64> = BTreeMap::new();
    // Junctions raised for a flyover that starts right behind them.
    let mut mounds: BTreeMap<i64, f64> = BTreeMap::new();
    let mut solved: Vec<Option<HeightInput>> = vec![None; roads.len()];
    let levels = in_levels(&roads);
    for round in 0..60 {
        for level in &levels {
            // All of them look before any of them moves.
            let found = in_parallel(level, |&c| {
                let ends = roads[c]
                    .ends
                    .map(|e| e.and_then(|n| joint_height.get(&n).copied()));
                let natural = roads[c].ground.iter().zip(&pulled[c]);
                let mut ground: Vec<f64> = natural.map(|(g, p)| g + p).collect();
                for &i in lifted.get(&c).into_iter().flatten() {
                    overpasses[i].raise(&roads[c], &mut ground);
                }
                if let Some(below) = dug.get(&c) {
                    let mut hole = vec![0.0; ground.len()];
                    for &i in below {
                        overpasses[i].dig(&roads[c], &mut hole);
                    }
                    for (g, deep) in ground.iter_mut().zip(hole) {
                        *g -= deep;
                    }
                }
                for (node, &at) in &roads[c].passes {
                    if let Some(&height) = mounds.get(node) {
                        let grade =
                            roads[c].attrs(at.min(roads[c].intervals.len() - 1), &net.attrs);
                        raise(
                            &roads[c],
                            &roads[c].ground,
                            &mut ground,
                            [at; 2],
                            height,
                            grade.max_grade,
                        );
                    }
                }
                let own = || {
                    lifted
                        .get(&c)
                        .into_iter()
                        .flatten()
                        .map(|&i| &overpasses[i])
                };
                let mut steeper = vec![1.0f64; roads[c].intervals.len()];
                own().for_each(|o| o.steepen(&roads[c], &mut steeper));
                let supports: BTreeSet<usize> = own().flat_map(|o| o.supports(&roads[c])).collect();
                let beside = if round == 0 {
                    [Vec::new(), Vec::new()]
                } else {
                    [0, 1].map(|end| beside_main(&roads, c, end))
                };
                let input = HeightInput {
                    ground,
                    ends,
                    beside,
                    steeper,
                    supports,
                };
                // Most roads settle long before the last ones do.
                let changed = solved[c].as_ref() != Some(&input);
                changed.then(|| {
                    let (mut heights, excess) =
                        solve_heights(&roads[c], &input, at_port(c), &net.attrs);
                    level_turn(&roads[c], &mut heights, &net.attrs);
                    (input, (heights, excess))
                })
            });
            for (&c, found) in level.iter().zip(found) {
                let Some((input, (heights, grade_excess))) = found else {
                    continue;
                };
                for (s, h) in roads[c].stations.iter_mut().zip(heights) {
                    s.up = h;
                }
                roads[c].grade_excess = grade_excess;
                solved[c] = Some(input);
            }
        }
        let mut moved = 0.0f64;
        for (&node, junction) in &net.junctions {
            let height = match (junction.through, junction.arms.first()) {
                (Some((c, _)), _) => roads[c].stations[roads[c].passes[&node]].up,
                (None, Some(&(c, end))) => {
                    let points = &net.chains[c].points;
                    let raised = mounds.get(&node).unwrap_or(&0.0);
                    field.sample(points[end * (points.len() - 1)]) + raised
                }
                (None, None) => continue,
            };
            let before = joint_height.insert(node, height).unwrap_or(f64::INFINITY);
            moved = moved.max((height - before).abs());
        }
        for o in &mut overpasses {
            let missing = CLEARANCE - o.clearance(&roads);
            // What was needed while the road below was still higher.
            if EASE_ROUNDS.contains(&round) && missing < -SPARE && o.lift > 0.0 {
                o.lift = (o.lift + missing + SPARE).max(0.0);
                moved = moved.max(-missing);
                continue;
            }
            if missing > 0.0 {
                if o.dug && o.depth < DEEPEST {
                    o.depth = (o.depth + missing * 1.1).min(DEEPEST);
                    moved = moved.max(missing);
                    continue;
                }
                if roads[o.upper].is_merged(o.station[0]) {
                    continue;
                }
                if o.lift < HIGHEST_LIFT {
                    o.lift = (o.lift + missing * 1.1).min(HIGHEST_LIFT);
                    moved = moved.max(missing);
                    continue;
                }
                if !o.arched {
                    (o.arched, o.lift) = (true, 0.0);
                    moved = moved.max(missing);
                    continue;
                }
                if o.steeper < STEEPEST {
                    o.steeper = (o.steeper + 0.1).min(STEEPEST);
                    moved = moved.max(missing);
                }
                let road = &roads[o.upper];
                let along = road.stations[o.station[0]].along;
                for (node, away) in road.ends.into_iter().zip([along, road.length() - along]) {
                    if let Some(node) = node.filter(|_| away < MOUND_REACH) {
                        let height = mounds.entry(node).or_default();
                        if *height < HIGHEST_MOUND {
                            *height = (*height + 0.5 * missing).min(HIGHEST_MOUND);
                            moved = moved.max(missing);
                        }
                    }
                }
            }
        }
        for (c, list) in companions.iter().enumerate() {
            for (pull, s) in pulled[c].iter_mut().zip(list) {
                let up = roads[c].stations[s.station].up;
                let gap = s.height(&roads) - up;
                let followed = up - roads[c].ground[s.station];
                *pull = pull_on(*pull + s.pull * gap, followed);
                if s.only_up {
                    *pull = pull.max(0.0);
                }
            }
        }
        if moved < 1e-3 && round >= LEAST_ROUNDS {
            break;
        }
    }
    clock::mark("heights agree");
    let found = |roads: &[Road]| -> Vec<Overpass> {
        let of = |o: &Lift| Overpass {
            at: o.at,
            upper: o.upper,
            lower: o.lower,
            clearance: o.clearance(roads),
        };
        overpasses.iter().map(of).collect()
    };
    let before = found(&roads);
    let at: Vec<[usize; 2]> = overpasses.iter().map(|o| o.station).collect();
    crate::stack::make_room(&mut roads, net, &before, &at, at_port);
    clock::mark("room in interchanges");
    let overpasses = found(&roads);
    (roads, overpasses)
}

/// Groups of roads whose heights can be worked out at the same time, with the
/// same result as one road after the other: a road that joins another one sees
/// it as it is after its turn if it has the lower number, and before otherwise.
fn in_levels(roads: &[Road]) -> Vec<Vec<usize>> {
    let mut level = vec![0; roads.len()];
    let mut levels: Vec<Vec<usize>> = Vec::new();
    for c in 0..roads.len() {
        let mains = roads[c].merges.iter().flatten().map(|m| m.main);
        for main in mains.clone().filter(|&m| m < c) {
            level[c] = level[c].max(level[main] + 1);
        }
        for main in mains.filter(|&m| m > c) {
            level[main] = level[main].max(level[c]);
        }
        if levels.len() <= level[c] {
            levels.resize(level[c] + 1, Vec::new());
        }
        levels[level[c]].push(c);
    }
    levels
}

/// Where two roads at slightly different heights run closely beside each other,
/// their shoulders share the gap. Otherwise the shoulder of the higher one
/// would be a kerb on the pavement of the other, or a bridge too low above it.
fn narrow_shoulders(roads: &mut [Road]) {
    const LEAST: f64 = 0.15;
    /// Less than this is no kerb, more leaves room below.
    const KERB: std::ops::Range<f64> = 0.2..5.5;
    /// Roads that meet at a junction are not beside each other.
    const PARALLEL: f64 = 0.94;
    let nearby = Nearby::new(roads);
    let room = |c: usize, i: usize| {
        let s = &roads[c].stations[i];
        let sides = [(-1.0, s.left_slope), (1.0, s.right_slope)];
        sides.map(|(side, slope)| {
            let edge = s.offset(side * s.half_width);
            let up = s.up + slope * s.half_width;
            nearby
                .around(edge)
                .filter(|&(r, k)| is_other(c, i, r, k))
                .filter_map(|(r, k)| {
                    let n = roads[r].nearest_on(k, edge);
                    let o = roads[r].at(k, n.t);
                    let gap = n.distance - o.half_width;
                    let step = (roads[r].surface(&n) - up).abs();
                    let beside = s.forward().dot(o.forward()).abs() > PARALLEL;
                    let close = beside && gap < s.shoulder(side) + o.shoulder(n.lateral);
                    (close && KERB.contains(&step)).then_some(gap / 2.0)
                })
                .fold(f64::INFINITY, f64::min)
        })
    };
    let all: Vec<Vec<[f64; 2]>> = per_station(roads, room);
    for (road, room) in roads.iter_mut().zip(all) {
        for (i, s) in road.stations.iter_mut().enumerate() {
            // The stations around it as well: it is straight between them.
            let around = &room[i.saturating_sub(1)..(i + 2).min(room.len())];
            for (side, shoulder) in s.shoulders.iter_mut().enumerate() {
                let room = around.iter().map(|r| r[side]).fold(f64::INFINITY, f64::min);
                *shoulder = shoulder.min(room.max(LEAST));
            }
        }
    }
}

/// Where a carriageway turns back beside itself, both sides share one pavement
/// before and in the turn. Gives them one height there. A hairpin on a slope is
/// not a carriageway and keeps its heights.
fn level_turn(road: &Road, heights: &mut [f64], attrs: &[WayAttrs]) {
    /// Stations from one side to the other, around the turn.
    const AROUND: std::ops::RangeInclusive<usize> = 5..=70;
    /// Cosine of the angle between both directions.
    const OPPOSITE: f64 = -0.5;
    const GAP: f64 = 1.5;
    /// Metres on which the road comes back to its own height.
    const BACK: f64 = 60.0;
    let count = road.intervals.len();
    let oneway = |i: usize| road.attrs(i.min(count - 1), attrs).oneway != 0;
    let to_other_side = |i: usize| {
        let s = &road.stations[i];
        let before = i.saturating_sub(*AROUND.end())..i.saturating_sub(*AROUND.start());
        let after = i + AROUND.start()..(i + AROUND.end()).min(count);
        before
            .chain(after)
            .filter(|&k| road.stations[k].forward().dot(s.forward()) < OPPOSITE && oneway(k))
            .map(|k| (k, road.nearest_on(k, s.pos)))
            .filter(|(k, n)| n.distance < s.half_width + road.stations[*k].half_width + GAP)
            .min_by(|a, b| a.1.distance.total_cmp(&b.1.distance))
            .map(|(k, n)| heights[k] + (heights[k + 1] - heights[k]) * n.t - heights[i])
    };
    let moves: Vec<(usize, f64)> = (0..road.stations.len())
        .filter(|&i| oneway(i))
        .filter_map(|i| Some((i, to_other_side(i)? / 2.0)))
        .collect();
    if moves.is_empty() {
        return;
    }
    let along = |i: usize| road.stations[i].along;
    for (i, height) in heights.iter_mut().enumerate() {
        let next = moves.partition_point(|m| m.0 < i);
        let away = |m: &(usize, f64)| (along(m.0) - along(i)).abs();
        let share = |m: &(usize, f64)| m.1 * (1.0 - away(m) / BACK).max(0.0);
        let (a, b) = (next.checked_sub(1).map(|k| &moves[k]), moves.get(next));
        let shift = match (a, b) {
            (Some(a), Some(b)) if away(a) + away(b) < 2.0 * BACK => {
                (a.1 * away(b) + b.1 * away(a)) / (away(a) + away(b))
            }
            _ => a.map_or(0.0, share) + b.map_or(0.0, share),
        };
        let to_end = along(i).min(road.length() - along(i));
        *height += shift * (to_end / BACK).min(1.0);
    }
}

/// Rounds for roads beside each other to agree on a height.
const LEAST_ROUNDS: usize = 45;
/// In these rounds bridges that are higher than they have to be come down.
const EASE_ROUNDS: [usize; 3] = [12, 22, 32];
/// This much more room than needed is left alone.
const SPARE: f64 = 0.2;

/// Roads beside each other are not moved further than this from the ground.
const FURTHEST_PULL: f64 = 15.0;

/// How much further a road may be pulled than it has moved. Where something else
/// holds it, pulling on makes waves, in which both roads end up further apart.
const FUTILE_PULL: f64 = 3.0;

/// How far a road is pulled up that has `followed` the pull so far.
fn pull_on(wanted: f64, followed: f64) -> f64 {
    let low = (followed.min(0.0) - FUTILE_PULL).max(-FURTHEST_PULL);
    let high = (followed.max(0.0) + FUTILE_PULL).min(FURTHEST_PULL);
    wanted.clamp(low, high)
}

/// Where a road runs closely beside another one that it should not tower over.
#[derive(Clone, Copy)]
struct Companion {
    station: usize,
    other: usize,
    interval: usize,
    t: f64,
    /// How much of the difference in height this road gives up per round.
    pull: f64,
    /// A viaduct comes up to a ramp beside it, but does not go down to it.
    only_up: bool,
}

impl Companion {
    fn height(&self, roads: &[Road]) -> f64 {
        let s = &roads[self.other].stations;
        s[self.interval].up + (s[self.interval + 1].up - s[self.interval].up) * self.t
    }
}

const CELL: f64 = 40.0;

/// Is interval `k` of road `r` another road, seen from station `i` of road `c`?
/// Both carriageways of a street may be one road that turns back at its end.
pub(crate) fn is_other(c: usize, i: usize, r: usize, k: usize) -> bool {
    const FURTHER_ON: usize = 40;
    r != c || k.abs_diff(i) > FURTHER_ON
}

/// Intervals of all roads by where they start.
pub(crate) struct Nearby(BTreeMap<(i32, i32), Vec<(u32, u32)>>);

impl Nearby {
    pub fn new(roads: &[Road]) -> Self {
        let mut cells: BTreeMap<(i32, i32), Vec<(u32, u32)>> = BTreeMap::new();
        for (r, road) in roads.iter().enumerate() {
            for i in 0..road.intervals.len() {
                let list = cells.entry(Self::cell(road.stations[i].pos)).or_default();
                list.push((r as u32, i as u32));
            }
        }
        Self(cells)
    }

    fn cell(p: DVec2) -> (i32, i32) {
        let c = (p / CELL).floor();
        (c.x as i32, c.y as i32)
    }

    /// Road and interval of everything within [`CELL`] metres, and more.
    pub fn around(&self, p: DVec2) -> impl Iterator<Item = (usize, usize)> {
        let (x, y) = Self::cell(p);
        (x - 1..=x + 1)
            .flat_map(move |x| (y - 1..=y + 1).map(move |y| (x, y)))
            .filter_map(|k| self.0.get(&k))
            .flatten()
            .map(|&(r, i)| (r as usize, i as usize))
    }
}

/// Between two pavements closer than this no slope fits.
const SLOPE_ROOM: f64 = 3.0;
/// Horizontal length per metre of height of the slopes between two roads.
const SLOPE_LENGTH: f64 = 1.4;
/// A shorter stretch than this between two bridges, if high, is one as well.
const SHORT_GAP: f64 = 60.0;
/// Up to this difference in height the side of the road is a wall.
const HIGHEST_WALL: f64 = 2.5;

/// Makes bridges longer where the end of an embankment would stand on another
/// road, and turns a road high beside another one, or touching a high bridge,
/// into a viaduct.
pub fn extend_bridges(roads: &mut [Road], attrs: &mut Vec<WayAttrs>) {
    let nearby = Nearby::new(roads);
    let towers = |c: usize, i: usize| {
        let road = &roads[c];
        let s = road.at(i, 0.5);
        nearby.around(s.pos).any(|(r, k)| {
            if r == c && k.abs_diff(i) < 30 {
                return false;
            }
            let n = roads[r].nearest_on(k, s.pos);
            let o = roads[r].at(k, n.t);
            let side = (o.pos - s.pos).dot(s.right);
            let paved = s.outer(side) + o.outer(n.lateral);
            if roads[r].attrs(k, attrs).bridge && (s.up - o.up).abs() < HIGHEST_WALL {
                // An embankment touching a deck would come up through it.
                let high = o.up - roads[r].ground[k] > HIGHEST_WALL;
                return high && n.distance < paved;
            }
            let drop = s.up - o.up;
            // Only what was heaped up needs room for its slope. In the mountains
            // the slope between two roads was there before.
            let heaped = s.up - road.ground[i] > HIGHEST_WALL;
            let foot = if heaped { SLOPE_LENGTH * drop } else { 0.0 };
            n.distance < paved + foot.max(SLOPE_ROOM) && drop > HIGHEST_WALL
        })
    };
    let mut raised: Vec<(usize, usize)> = Vec::new();
    let all = per_station(roads, |c, i| i < roads[c].intervals.len() && towers(c, i));
    for ((c, road), high) in roads.iter().enumerate().zip(all) {
        let count = road.intervals.len();
        let high = &high[..count];
        for i in 0..count {
            // One more on each side, so that the ground can rise to the deck.
            let near = &high[i.saturating_sub(1)..(i + 2).min(count)];
            if near.contains(&true) && !road.attrs(i, attrs).bridge {
                raised.push((c, i));
            }
        }
        let is_deck = |i: usize| road.attrs(i, attrs).bridge || high[i];
        let mut from = None;
        for i in 0..count {
            if !is_deck(i) {
                continue;
            }
            let gap = from.map_or(i..i, |f: usize| f + 1..i);
            from = Some(i);
            if gap.is_empty() {
                continue;
            }
            let long = road.stations[gap.end].along - road.stations[gap.start].along;
            let up = |i: usize| road.stations[i].up - road.ground[i];
            if long < SHORT_GAP && gap.clone().map(up).fold(0.0, f64::max) > HIGHEST_WALL {
                raised.extend(gap.map(|i| (c, i)));
            }
        }
    }
    let mut decks: BTreeMap<usize, usize> = BTreeMap::new();
    raised.sort_unstable();
    raised.dedup();
    for (c, i) in raised {
        let interval = &mut roads[c].intervals[i];
        interval.0 = *decks.entry(interval.0).or_insert_with(|| {
            let deck = WayAttrs {
                bridge: true,
                ..attrs[interval.0].clone()
            };
            attrs.push(deck);
            attrs.len() - 1
        });
    }
}

/// Finds where the edge of a bridge lies on the road beside it, where a railing
/// would stand in the way.
pub fn find_shared_decks(roads: &mut [Road], attrs: &[WayAttrs]) {
    let nearby = Nearby::new(roads);
    let on_other = |c: usize, i: usize, side: f64| {
        let road = &roads[c];
        let mut touching = i.saturating_sub(1)..=i.min(road.intervals.len() - 1);
        if !touching.any(|k| road.attrs(k, attrs).bridge) {
            return false;
        }
        let s = &road.stations[i];
        let edge = s.offset(side * s.outer(side));
        nearby.around(edge).any(|(r, k)| {
            let n = roads[r].nearest_on(k, edge);
            let o = roads[r].at(k, n.t);
            // One of two bridges often begins a little before the other.
            is_other(c, i, r, k) && n.distance < o.outer(n.lateral) && (o.up - s.up).abs() < 1.0
        })
    };
    let all = per_station(roads, |c, i| [-1.0, 1.0].map(|side| on_other(c, i, side)));
    for (road, shared) in roads.iter_mut().zip(all) {
        road.shared = shared;
    }
}

/// For every station the nearest road that runs beside it, if any. Both
/// carriageways of a motorway and its ramps belong together over a wider gap
/// than roads that only happen to be neighbours. A flyover and the street below
/// it do not.
fn find_companions(roads: &[Road], attrs: &[WayAttrs], lifts: &[Lift]) -> Vec<Vec<Companion>> {
    const PARALLEL: f64 = 0.94;
    /// The ramps are this long, or a little less.
    const RAMP: f64 = 170.0;
    /// Roads that cross need different heights at least this far around.
    const CROSSING: f64 = 250.0;
    // Which of three levels every station is on.
    let mut flyover: Vec<Vec<i8>> = roads.iter().map(|r| vec![0; r.stations.len()]).collect();
    let mut viaducts: Vec<Vec<[usize; 2]>> = vec![Vec::new(); roads.len()];
    for lift in lifts {
        if lift.dug {
            let stations = &roads[lift.lower].stations;
            let at = stations[lift.station[1]].along;
            for (s, level) in stations.iter().zip(&mut flyover[lift.lower]) {
                if (s.along - at).abs() < RAMP {
                    *level = -1;
                }
            }
            continue;
        }
        if lift.is_long(&roads[lift.upper]) {
            viaducts[lift.upper].push(lift.deck);
        }
        let stations = &roads[lift.upper].stations;
        let [first, last] = lift.deck.map(|i| stations[i].along);
        for (s, level) in stations.iter().zip(&mut flyover[lift.upper]) {
            if (first - RAMP..=last + RAMP).contains(&s.along) {
                *level = 1;
            }
        }
    }
    let mut crossings: BTreeMap<[usize; 2], Vec<DVec2>> = BTreeMap::new();
    for l in lifts {
        let pair = [l.upper.min(l.lower), l.upper.max(l.lower)];
        crossings.entry(pair).or_default().push(l.at);
    }
    let nearby = Nearby::new(roads);
    let find = |c: usize, i: usize| {
        let road = &roads[c];
        let s = &road.stations[i];
        let own = road.attrs(i.min(road.intervals.len() - 1), attrs);
        nearby
            .around(s.pos)
            .filter_map(|(other, k)| {
                // Merging roads already share their height where they touch.
                let joined = |a: usize, at: usize, b: usize| {
                    let away = [
                        at,
                        roads[a].intervals.len() - at.min(roads[a].intervals.len()),
                    ];
                    let mut merges = roads[a].merges.iter().zip(away);
                    merges.any(|(m, away)| m.is_some_and(|m| m.main == b && away <= m.parts))
                };
                if !is_other(c, i, other, k) || joined(c, i, other) || joined(other, k, c) {
                    return None;
                }
                if flyover[c][i] != flyover[other][k] {
                    return None;
                }
                let mut crossed = crossings
                    .get(&[c.min(other), c.max(other)])
                    .into_iter()
                    .flatten();
                if crossed.any(|at| at.distance(s.pos) < CROSSING) {
                    return None;
                }
                let n = roads[other].nearest_on(k, s.pos);
                let o = roads[other].at(k, n.t);
                if o.forward().dot(s.forward()).abs() < PARALLEL {
                    return None;
                }
                let theirs = roads[other].attrs(k, attrs);
                // One passes below the other, or comes down to the ground beside it.
                if own.layer != theirs.layer {
                    return None;
                }
                let family = own.oneway != 0 && theirs.oneway != 0;
                let [full, none] = if family { [7.0, 18.0] } else { [1.0, 5.0] };
                let gap = n.distance - o.half_width - s.half_width;
                let weight = ((none - gap) / (none - full)).clamp(0.0, 1.0);
                let rank = |a: &WayAttrs| (a.link, a.class as u8);
                let above = rank(own) < rank(theirs);
                let on_viaduct = || viaducts[c].iter().any(|d| (d[0]..=d[1]).contains(&i));
                let share = match rank(own).cmp(&rank(theirs)) {
                    std::cmp::Ordering::Less if on_viaduct() => 0.4,
                    std::cmp::Ordering::Less => 0.0,
                    std::cmp::Ordering::Equal => 0.4,
                    std::cmp::Ordering::Greater => 0.8,
                };
                let found = Companion {
                    station: i,
                    other,
                    interval: k,
                    t: n.t,
                    pull: weight * share,
                    only_up: above,
                };
                Some((gap, found))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|f| f.1)
    };
    per_station(roads, |c, station| {
        find(c, station).unwrap_or(Companion {
            station,
            other: c,
            interval: 0,
            t: 0.0,
            pull: 0.0,
            only_up: false,
        })
    })
}

/// Asks something about every station of every road, on all cores.
pub(crate) fn per_station<R: Send>(
    roads: &[Road],
    f: impl Fn(usize, usize) -> R + Sync,
) -> Vec<Vec<R>> {
    let all: Vec<usize> = (0..roads.len()).collect();
    in_parallel(&all, |&c| {
        (0..roads[c].stations.len()).map(|i| f(c, i)).collect()
    })
}

/// How much a bridge and the ground before it are raised, or the road below it
/// is dug into the ground.
struct Lift {
    at: DVec2,
    upper: usize,
    lower: usize,
    station: [usize; 2],
    /// First and last station of the bridge.
    deck: [usize; 2],
    lift: f64,
    /// Steepest slope of the ramps on both sides.
    slope: f64,
    /// The same for the lower road, if that is the one to make room.
    dug: bool,
    depth: f64,
    descent: f64,
    /// Rises to the crossing and falls behind it, instead of straight from end
    /// to end. For long bridges of which one end has to stay low.
    arched: bool,
    /// How far the ramps may exceed the grade limit of the road.
    steeper: f64,
}

impl Lift {
    fn new(c: &Crossing, roads: &[Road], attrs: &[WayAttrs]) -> Self {
        // A loop crosses its own road: not to look for both at the same place.
        let apart = if c.upper == c.lower {
            (c.along[0] - c.along[1]).abs() / 2.0
        } else {
            f64::INFINITY
        };
        let station = [(c.upper, c.along[0]), (c.lower, c.along[1])].map(|(r, along)| {
            // Smoothing changes the length a little.
            let slack = (20.0 + 0.02 * along).min(apart);
            let window = roads[r].locate(along - slack).0..roads[r].locate(along + slack).0 + 1;
            let n = roads[r].nearest_in(window, c.at);
            n.interval + usize::from(n.t > 0.5)
        });
        let road = &roads[c.upper];
        let is_deck = |i: usize| road.attrs(i, attrs).bridge;
        let mut deck = [station[0]; 2];
        while deck[0] > 0 && is_deck(deck[0] - 1) {
            deck[0] -= 1;
        }
        while deck[1] < road.intervals.len() && is_deck(deck[1]) {
            deck[1] += 1;
        }
        let near = station[0].min(road.intervals.len() - 1);
        Self {
            at: c.at,
            upper: c.upper,
            lower: c.lower,
            station,
            deck,
            lift: 0.0,
            slope: 0.6 * road.attrs(near, attrs).max_grade,
            dug: c.dug,
            depth: 0.0,
            descent: {
                let below = &roads[c.lower];
                let near = station[1].min(below.intervals.len() - 1);
                0.9 * below.attrs(near, attrs).max_grade
            },
            arched: false,
            steeper: 1.0,
        }
    }

    fn clearance(&self, roads: &[Road]) -> f64 {
        roads[self.upper].stations[self.station[0]].up
            - roads[self.lower].stations[self.station[1]].up
    }

    fn is_long(&self, road: &Road) -> bool {
        let [first, last] = self.deck.map(|i| road.stations[i].along);
        last - first > LONG_DECK
    }

    /// Where the bridge is held up at its height above the ground.
    fn supports(&self, road: &Road) -> Vec<usize> {
        if self.lift == 0.0 {
            return Vec::new();
        }
        let mut found = Vec::new();
        if self.is_long(road) {
            let [first, last] = self.deck.map(|i| road.stations[i].along);
            let pillars = (1..).map(|k| first + PILLARS * f64::from(k));
            let pillars = pillars.take_while(|a| *a < last);
            found.extend(pillars.map(|a| road.locate(a).0));
        }
        if self.arched {
            found.push(self.station[0]);
        }
        found
    }

    fn raise(&self, road: &Road, ground: &mut [f64]) {
        if self.lift > 0.0 {
            let long = self.is_long(road);
            let mut natural = road.ground.clone();
            if long {
                let deck = self.deck[0]..=self.deck[1];
                natural[deck.clone()].copy_from_slice(&even_ground(road)[deck]);
                raise(road, &natural, ground, self.deck, VIADUCT, self.slope);
            }
            let top = if self.arched {
                [self.station[0]; 2]
            } else if long {
                let at = road.stations[self.station[0]].along;
                let near = [at - HUMP, at + HUMP].map(|a| road.locate(a).0);
                [self.deck[0].max(near[0]), self.deck[1].min(near[1] + 1)]
            } else {
                self.deck
            };
            raise(road, &natural, ground, top, self.lift, self.slope);
        }
    }

    /// `hole` is how deep the ground of the lower road is dug already.
    fn dig(&self, road: &Road, hole: &mut [f64]) {
        if self.depth > 0.0 {
            let at = road.stations[self.station[1]].along;
            let ramp = self.depth * std::f64::consts::FRAC_PI_2 / self.descent;
            for (deep, s) in hole.iter_mut().zip(&road.stations) {
                let away = (s.along - at).abs();
                if away < ramp {
                    let share = 0.5 + 0.5 * libm::cos(std::f64::consts::PI * away / ramp);
                    *deep = deep.max(self.depth * share);
                }
            }
        }
    }

    fn steepen(&self, road: &Road, steeper: &mut [f64]) {
        let at = road.stations[self.station[0]].along;
        for (s, more) in road.stations.iter().zip(steeper) {
            if (s.along - at).abs() < MOUND_REACH {
                *more = more.max(self.steeper);
            }
        }
    }
}

/// The ground without its small bumps, so that two viaducts side by side are
/// equally high.
fn even_ground(road: &Road) -> Vec<f64> {
    let stations = &road.stations;
    let mut sums = vec![0.0];
    for h in &road.ground {
        sums.push(sums[sums.len() - 1] + h);
    }
    let (mut from, mut to) = (0, 0);
    let around = stations.iter().map(|s| {
        while stations[from].along < s.along - 1.5 * PILLARS {
            from += 1;
        }
        while to < stations.len() && stations[to].along <= s.along + 1.5 * PILLARS {
            to += 1;
        }
        (sums[to] - sums[from]) / (to - from) as f64
    });
    around.collect()
}

/// Raises the ground between two stations, with ramps on both sides.
fn raise(
    road: &Road,
    natural: &[f64],
    ground: &mut [f64],
    top: [usize; 2],
    height: f64,
    slope: f64,
) {
    let along = |i: usize| road.stations[i].along;
    let ramp = height * std::f64::consts::FRAC_PI_2 / slope;
    for i in 0..ground.len() {
        let away = (along(top[0]) - along(i))
            .max(along(i) - along(top[1]))
            .max(0.0);
        if away < ramp {
            let share = 0.5 + 0.5 * libm::cos(std::f64::consts::PI * away / ramp);
            // Two bridges in a row share the ground between them.
            ground[i] = ground[i].max(natural[i] + height * share);
        }
    }
}

/// Plan and cross-sections of a road. Heights are still missing.
fn lay_out(
    net: &Network,
    c: usize,
    field: &HeightField,
    aside: Option<&Vec<DVec2>>,
    at_port: [bool; 2],
) -> Road {
    let chain = &net.chains[c];
    let last = chain.nodes.len() - 1;
    let joint: Vec<bool> = chain
        .nodes
        .iter()
        .map(|n| net.junctions.contains_key(n))
        .collect();
    let key: Vec<bool> = (0..=last)
        .map(|i| i == 0 || i == last || chain.spans[i - 1] != chain.spans[i])
        .collect();
    let rules: Vec<SpanRule> = chain
        .spans
        .iter()
        .map(|&(a, _)| SpanRule {
            smoothing: net.attrs[a].curve_smoothing,
            max_shift: net.attrs[a].max_shift,
        })
        .collect();
    // Short links between two junctions still need room for both mouths.
    let length: f64 = chain.points.windows(2).map(|w| w[0].distance(w[1])).sum();
    let spacing = STATION_SPACING.min(length / FEWEST_INTERVALS);
    let plan = smooth_plan(&chain.points, &rules, &joint, &key, spacing);
    let intervals: Vec<_> = plan.interval_span.iter().map(|&s| chain.spans[s]).collect();
    let passes = (1..last)
        .filter(|&i| joint[i])
        .map(|i| (chain.nodes[i], plan.node_point[i].expect("joints are keys")))
        .collect();
    let mut points = plan.points;
    let fixed: Vec<usize> = (0..=last)
        .filter(|&i| joint[i] || i == 0 || i == last)
        .filter_map(|i| plan.node_point[i])
        .collect();
    let widened = widen_turns(&mut points, &intervals, &fixed, &net.attrs);
    let plazas = Plaza::lay_out(&net.gates, c, &mut points, &intervals);
    for (p, by) in points.iter_mut().zip(aside.into_iter().flatten()) {
        *p += *by;
    }
    let ground = points.iter().map(|&p| field.sample(p)).collect();
    let mut road = cross_sections(
        points, &widened, intervals, ground, passes, chain, at_port, &net.attrs,
    );
    for (plaza, s) in plazas.iter().zip(&mut road.stations) {
        plaza.apply(s);
    }
    road
}

/// So far before and after a junction a road stays nearly level.
const LEVEL_AT_JOINT: f64 = 20.0;

/// A road is never cut into fewer pieces than this.
const FEWEST_INTERVALS: f64 = 6.0;

/// Finds roads that leave another one at a small angle, and gives them the
/// slope of its pavement for as long as they touch.
fn find_merges(net: &Network, roads: &mut [Road]) {
    for (&node, junction) in &net.junctions {
        let Some((main, _)) = junction.through else {
            continue;
        };
        for &(arm, end) in &junction.arms {
            if arm == main {
                continue;
            }
            let Some(mut merge) = find_merge(&roads[main], main, &roads[arm], end, node) else {
                continue;
            };
            // Where one is on a bridge and the other goes below, they have parted,
            // also if they lie on top of each other on the map.
            let same_level = |k: usize| {
                let i = roads[arm].from_end(end, k);
                let place = roads[arm].stations[i].pos;
                let n = roads[main].nearest_in(near(&roads[main], merge.joint, k), place);
                let own = roads[arm].attrs(i.min(roads[arm].intervals.len() - 1), &net.attrs);
                own.bridge == roads[main].attrs(n.interval, &net.attrs).bridge
            };
            let parted = (1..merge.parts).find(|&k| !same_level(k));
            let parted =
                parted.filter(|&k| !parts_early(net, &roads[arm], arm, main, end, &merge, k));
            merge.parts = parted.unwrap_or(merge.parts);
            merge.opens = merge.opens.min(merge.parts);
            if let Some(other) = roads[arm].merges[1 - end] {
                let room = roads[arm].intervals.len() - 1;
                merge.parts = merge.parts.min(room.saturating_sub(other.parts)).max(1);
                merge.opens = merge.opens.min(merge.parts);
            }
            let mut stations = std::mem::take(&mut roads[arm].stations);
            let last = stations.len() - 1;
            let mut from = None;
            for k in 0..=last {
                let i = if end == 0 { k } else { last - k };
                let own = [stations[i].left_slope, stations[i].right_slope];
                if k <= merge.parts {
                    let n =
                        roads[main].nearest_in(near(&roads[main], merge.joint, k), stations[i].pos);
                    let m = roads[main].at(n.interval, n.t);
                    // Away from the main road the plane goes on as it does there.
                    let away = if merge.side > 0.0 {
                        m.right_slope
                    } else {
                        m.left_slope
                    };
                    let same_way = stations[i].right.dot(m.right) >= 0.0;
                    let plane = if (merge.side > 0.0) == same_way {
                        [-away, away]
                    } else {
                        [away, -away]
                    };
                    [stations[i].left_slope, stations[i].right_slope] = plane;
                    from = Some((plane, stations[i].along));
                } else if let Some((plane, start)) = from {
                    let t = ((stations[i].along - start).abs() / MERGE_BLEND).min(1.0);
                    let t = t * t * (3.0 - 2.0 * t);
                    stations[i].left_slope = plane[0] + (own[0] - plane[0]) * t;
                    stations[i].right_slope = plane[1] + (own[1] - plane[1]) * t;
                }
            }
            roads[arm].stations = stations;
            roads[arm].merges[end] = Some(merge);
        }
    }
}

/// Does a road part from the one it joins well before it crosses anything? Then
/// both keep one height until then, also if one of them is a bridge already.
/// `deck` is the first interval where only one of them is.
fn parts_early(
    net: &Network,
    road: &Road,
    arm: usize,
    main: usize,
    end: usize,
    merge: &Merge,
    deck: usize,
) -> bool {
    let from_joint = |along: f64| (along - road.stations[road.from_end(end, 0)].along).abs();
    let parts = from_joint(road.stations[road.from_end(end, merge.parts)].along);
    // Where this road needs a height of its own: over any other road, and below
    // the one it joins.
    let under_main = |lower: usize| {
        let mut both = net.crossings.iter();
        both.any(|c| (c.upper, c.lower) == (main, lower))
    };
    let mut crossed = net.crossings.iter().filter_map(|c| {
        if c.upper == arm {
            // What passes below both of them asks nothing of this one alone.
            (!under_main(c.lower)).then_some(c.along[0])
        } else {
            ((c.upper, c.lower) == (main, arm)).then_some(c.along[1])
        }
    });
    // It also meets roads that pass below the other one, and has to come down to
    // them: the street beside a flyover. If that begins only further on, the two
    // share its ramp, and there is no room for a second one beside it.
    let beside = from_joint(road.stations[road.from_end(end, deck)].along) < EARLY_DECK;
    let ends = [0, 1].map(|e| road.ends[e].map(|node| (node, road.from_end(e, 0))));
    let nodes = road.passes.iter().map(|(&node, &station)| (node, station));
    let mut met = nodes.chain(ends.into_iter().flatten()).filter(|(node, _)| {
        net.junctions.get(node).is_some_and(|j| {
            let through = j.through.iter().map(|t| t.0);
            let mut there = through.chain(j.arms.iter().map(|a| a.0));
            there.any(|r| r != arm && under_main(r))
        })
    });
    // A long one may only do so where nothing is crossed for a good while. Those
    // that never part are two roads side by side.
    let room = match parts {
        p if p < SHORT_MERGE => AFTER_MERGE,
        p if p < 0.95 * LONGEST_MERGE => AFTER_LONG_MERGE,
        _ => return false,
    };
    let far = |along: f64| from_joint(along) > parts + room;
    crossed.all(far) && (!beside || met.all(|(_, station)| far(road.stations[station].along)))
}

/// Intervals of the main road that station `k` of a merging road can touch.
pub(crate) fn near(main: &Road, joint: usize, k: usize) -> std::ops::Range<usize> {
    let reach = k + 12;
    joint.saturating_sub(reach)..(joint + reach).min(main.intervals.len())
}

fn find_merge(m: &Road, main: usize, a: &Road, end: usize, node: i64) -> Option<Merge> {
    let joint = m.passes[&node];
    // The other end of the road needs room as well.
    let limit = a.intervals.len().saturating_sub(3).max(1);
    let outside = |k: usize, side: f64| -> [bool; 2] {
        let s = &a.stations[a.from_end(end, k)];
        let n = m.nearest_in(near(m, joint, k), s.pos);
        let right = m.at(n.interval, n.t).right;
        let outward = if s.right.dot(right) * side >= 0.0 {
            1.0
        } else {
            -1.0
        };
        [outward, -outward].map(|t| {
            let n = m.nearest_in(near(m, joint, k), s.offset(t * s.half_width));
            let wide = m.at(n.interval, n.t).half_width;
            // Beyond the end of the main road there is nothing to touch.
            let (first, last) = (n.interval == 0, n.interval + 1 == m.intervals.len());
            let past = (first && n.t <= 0.0) || (last && n.t >= 1.0);
            n.lateral * side >= wide || (past && n.distance > wide)
        })
    };
    // The side is clear once the road has moved away a little.
    let probe = limit.min(8);
    let side = m
        .nearest_in(
            near(m, joint, probe),
            a.stations[a.from_end(end, probe)].pos,
        )
        .lateral
        .signum();
    let along = |k: usize| {
        (a.stations[a.from_end(end, k)].along - a.stations[a.from_end(end, 0)].along).abs()
    };
    let parts =
        (1..=limit).find(|&k| outside(k, side) == [true, true] || along(k) > LONGEST_MERGE)?;
    let opens = (0..parts).find(|&k| outside(k, side)[0]).unwrap_or(parts);
    let s = &a.stations[a.from_end(end, parts)];
    let n = m.nearest_in(near(m, joint, parts), s.pos);
    let sine = s.forward().dot(m.at(n.interval, n.t).right).abs();
    (sine < MERGE_SINE).then_some(Merge {
        main,
        joint,
        opens,
        parts,
        side,
    })
}

/// Heights at one end of a road while it runs beside the road it joins.
fn beside_main(roads: &[Road], c: usize, end: usize) -> Vec<f64> {
    let road = &roads[c];
    let Some(merge) = road.merges[end] else {
        return Vec::new();
    };
    let main = &roads[merge.main];
    (0..=merge.parts)
        .map(|k| {
            let p = road.stations[road.from_end(end, k)].pos;
            main.surface(&main.nearest_in(near(main, merge.joint, k), p))
        })
        .collect()
}

/// What the heights of a road follow from.
#[derive(Clone, PartialEq)]
struct HeightInput {
    ground: Vec<f64>,
    /// Heights of the junctions at the ends.
    ends: [Option<f64>; 2],
    /// Heights at the ends while the road runs beside the one it joins.
    beside: [Vec<f64>; 2],
    /// Per interval, how far the grade limit may be exceeded.
    steeper: Vec<f64>,
    /// See [`ProfileInput::supports`].
    supports: BTreeSet<usize>,
}

/// A short link runs beside one road at its start and beside another at its end.
/// Where those are too far apart in height for what is left between them, it
/// leaves the higher one earlier. It would drop down a step otherwise, and its
/// side would stand in the lanes of the lower one.
fn leave_early(road: &Road, beside: &mut [Vec<f64>; 2]) {
    const STEEPEST: f64 = 0.12;
    loop {
        let [Some(first), Some(last)] = [0, 1].map(|end| {
            let k = beside[end].len().checked_sub(1)?;
            Some((beside[end][k], road.stations[road.from_end(end, k)].along))
        }) else {
            return;
        };
        let higher = usize::from(last.0 > first.0);
        let fits = (last.0 - first.0).abs() <= STEEPEST * (last.1 - first.1);
        if fits || beside[higher].len() < 2 {
            return;
        }
        beside[higher].pop();
    }
}

/// A link between two roads that are too far apart in height for its length.
pub struct SteepLink {
    pub chain: usize,
    /// Metres between the two roads, up and along the link.
    pub rise: f64,
    pub length: f64,
}

impl SteepLink {
    pub fn note(&self, net: &Network, projection: &geo::Mercator) -> String {
        let chain = &net.chains[self.chain];
        let at = projection.inverse(chain.points[0]);
        format!(
            "Penghubung terlalu curam dan tidak dibuat: way {} di {:.6}, {:.6}, naik {:.1} m \
             sepanjang {:.1} m",
            net.attrs[chain.spans[0].0].way, at.lat, at.lon, self.rise, self.length
        )
    }
}

/// Short links that no car could drive up or down. The map joins the ramp of a
/// flyover to the street beside it where the ramp has hardly begun. Here ramps
/// are longer, and the link would be a cliff with its foot in the lanes of the
/// street. Both roads go on past it, so only a way to change over is lost.
pub fn steep_links(net: &Network, roads: &[Road]) -> Vec<SteepLink> {
    const STEEPEST: f64 = 0.18;
    /// For those that run beside the lower road first: their side stands in its
    /// lanes much earlier.
    const STEEPEST_BESIDE: f64 = 0.15;
    /// It can climb on the pavement of the main roads as well.
    const LEAST_LENGTH: f64 = 3.0;
    const LEAST_RISE: f64 = 0.75;
    let mut found = Vec::new();
    for (c, road) in roads.iter().enumerate() {
        if road.closed || road.intervals.iter().any(|i| net.attrs[i.0].bridge) {
            continue;
        }
        let [Some(a), Some(b)] = [0, 1].map(|end| {
            let (through, _) = net.junctions.get(&road.ends[end]?)?.through?;
            let main = &roads[through];
            let at = &main.stations[*main.passes.get(&road.ends[end]?)?];
            // On the lower road it has to be level until it has left the pavement.
            let beside = road.merges[end].map(|m| {
                let [joint, parts] =
                    [0, m.parts].map(|k| road.stations[road.from_end(end, k)].along);
                (parts - joint).abs()
            });
            Some((through, at.up, at.half_width, beside))
        }) else {
            continue;
        };
        if a.0 == b.0 {
            continue;
        }
        let rise = (b.1 - a.1).abs();
        let (low, high) = if a.1 < b.1 { (a, b) } else { (b, a) };
        let across = road.length() - low.2 - high.2;
        let slanting = low.3.map_or(across, |beside| road.length() - beside);
        let steepest = if slanting < across {
            STEEPEST_BESIDE
        } else {
            STEEPEST
        };
        let length = across.min(slanting).max(LEAST_LENGTH);
        if rise > LEAST_RISE.max(steepest * length) {
            found.push(SteepLink {
                chain: c,
                rise,
                length: road.length(),
            });
        }
    }
    found
}

/// The heights of all stations, and [`Road::grade_excess`].
fn solve_heights(
    road: &Road,
    input: &HeightInput,
    at_port: [bool; 2],
    attrs: &[WayAttrs],
) -> (Vec<f64>, f64) {
    let HeightInput {
        mut ground,
        mut ends,
        mut beside,
        steeper,
        supports,
    } = input.clone();
    let last = road.stations.len() - 1;
    leave_early(road, &mut beside);
    for (height, _) in ends.iter_mut().zip(at_port).filter(|e| e.1) {
        *height = Some(port::LEVEL);
    }
    for (end, heights) in beside.iter().enumerate() {
        for (k, h) in heights.iter().enumerate() {
            ground[road.from_end(end, k)] = *h;
        }
    }
    let length: Vec<f64> = road
        .stations
        .windows(2)
        .map(|w| w[1].along - w[0].along)
        .collect();
    let per_interval = |f: &dyn Fn(&WayAttrs) -> f64| -> Vec<f64> {
        road.intervals.iter().map(|&(a, _)| f(&attrs[a])).collect()
    };
    let mut max_grade = per_interval(&|a| a.max_grade);
    for (grade, more) in max_grade.iter_mut().zip(steeper) {
        *grade *= more;
    }
    for end in 0..2 {
        // Whoever merges keeps the speed, so there is no landing.
        if ends[end].is_none() || road.merges[end].is_some() {
            continue;
        }
        let (stretch, grade) = if at_port[end] {
            (port::LEVEL_STRETCH, 0.0)
        } else {
            (LANDING_LENGTH, LANDING_GRADE)
        };
        let mut walked = 0.0;
        for k in 0..last {
            let i = if end == 0 { k } else { last - 1 - k };
            if walked >= stretch {
                break;
            }
            max_grade[i] = max_grade[i].min(grade);
            walked += length[i];
        }
    }
    let mut structure: Vec<bool> = road
        .intervals
        .iter()
        .map(|&(a, _)| attrs[a].bridge || attrs[a].tunnel)
        .collect();
    let cuts: Vec<bool> = road
        .intervals
        .iter()
        .map(|&(a, _)| attrs[a].cutting)
        .collect();
    cut_hills(&mut structure, &cuts, &ground, &length);
    let solved = |ends| {
        solve(&ProfileInput {
            ground: &ground,
            length: &length,
            structure: &structure,
            supports: &supports,
            max_grade: &max_grade,
            smoothing: &per_interval(&|a| a.profile_smoothing),
            ends,
        })
    };
    let mut profile = solved(ends);
    if road.closed {
        // Both ends of a ring are the same place.
        let middle = (profile.heights[0] + profile.heights[last]) / 2.0;
        profile = solved([Some(middle); 2]);
    }
    let mut heights = profile.heights;
    // Stations that belong to this road alone, between two merges.
    let free = beside[0].len()..(last + 1).saturating_sub(beside[1].len());
    let own = |i: usize| road.stations[i].along;
    let room = if free.is_empty() {
        0.0
    } else {
        own(free.end - 1) - own(free.start) + 2.0 * STATION_SPACING
    };
    for (end, beside) in beside.iter().enumerate() {
        let Some(k) = beside.len().checked_sub(1) else {
            continue;
        };
        let cut = road.from_end(end, k);
        let gap = beside[k] - heights[cut];
        let reach = (gap.abs() / MERGE_GRADE).max(MERGE_BLEND).min(room);
        for i in free.clone() {
            let away = (own(i) - own(cut)).abs();
            if away < reach {
                let t = away / reach;
                heights[i] += gap * (1.0 - t * t * (3.0 - 2.0 * t));
            }
        }
        for (k, h) in beside.iter().enumerate() {
            heights[road.from_end(end, k)] = *h;
        }
    }
    raise_decks(&mut heights, road, attrs);
    (heights, profile.grade_excess)
}

/// Long bridges rise to their high middle with an even curve on both sides.
fn raise_decks(heights: &mut [f64], road: &Road, attrs: &[WayAttrs]) {
    const GRADE: f64 = 0.03;
    let mut start = 0;
    while start < road.intervals.len() {
        let deck_of = |i: usize| Some(&attrs[road.intervals[i].0]).filter(|a| a.bridge)?.deck;
        let same = |i: &usize| deck_of(*i) == deck_of(start);
        let end = (start..road.intervals.len()).take_while(same).count() + start;
        if let Some(deck) = deck_of(start) {
            let away = |i: usize| road.stations[i].pos.distance_squared(deck.at);
            let middle = (start..=end).min_by(|a, b| away(*a).total_cmp(&away(*b)));
            let middle = middle.expect("a way has stations");
            let along = |i: usize| road.stations[i].along;
            let rise = deck.up - heights[middle];
            for side in [start, end] {
                let room = (along(side) - along(middle)).abs() - deck.level / 2.0;
                let slope = (1.5 * rise.abs() / GRADE).min(room).max(1.0);
                for i in side.min(middle)..=side.max(middle) {
                    if i == middle && side == end {
                        continue;
                    }
                    let out = (along(i) - along(middle)).abs() - deck.level / 2.0;
                    let t = (out / slope).clamp(0.0, 1.0);
                    let high = 1.0 - t * t * (3.0 - 2.0 * t);
                    heights[i] += (deck.up - heights[i]) * high;
                }
            }
        }
        start = end;
    }
}

/// Cuttings go straight through where there is a hill. In flat country they are
/// underpasses, which may dip like any other road.
fn cut_hills(structure: &mut [bool], cuts: &[bool], ground: &[f64], length: &[f64]) {
    const HILL: f64 = 4.0;
    let mut i = 0;
    while i < cuts.len() {
        let end = (i..cuts.len()).find(|&k| cuts[k] != cuts[i]);
        let end = end.unwrap_or(cuts.len());
        if cuts[i] {
            let whole: f64 = length[i..end].iter().sum();
            let mut along = 0.0;
            let hill = (i..end).any(|k| {
                let straight = ground[i] + (ground[end] - ground[i]) * along / whole;
                along += length[k];
                ground[k] - straight > HILL
            });
            if hill {
                structure[i..end].fill(true);
            }
        }
        i = end;
    }
}

#[allow(clippy::too_many_arguments)]
fn cross_sections(
    points: Vec<DVec2>,
    widened: &[f64],
    intervals: Vec<(usize, bool)>,
    ground: Vec<f64>,
    passes: BTreeMap<i64, usize>,
    chain: &Chain,
    at_port: [bool; 2],
    attrs: &[WayAttrs],
) -> Road {
    let ends = chain.ends;
    let n = points.len();
    let along = lengths(&points);
    // Neighbours of a station; a ring goes on past its seam.
    let around = |i: usize| match i {
        0 if chain.closed => (n - 2, 1),
        i if i == n - 1 && chain.closed => (n - 2, 1),
        i => (i.saturating_sub(1), (i + 1).min(n - 1)),
    };
    let forward: Vec<DVec2> = (0..n)
        .map(|i| {
            let (a, b) = around(i);
            (points[b] - points[a]).normalize()
        })
        .collect();
    let bend = bends(&points, &along);
    let per_station = |f: &dyn Fn(&WayAttrs) -> f64| -> Vec<f64> {
        let raw: Vec<f64> = (0..n)
            .map(|i| f(&attrs[intervals[i.min(n - 2)].0]))
            .collect();
        average(&raw, &along, 12.0)
    };
    let half_width: Vec<f64> = per_station(&|a| a.half_width)
        .iter()
        .zip(widened)
        .map(|(usual, more)| usual + more)
        .collect();
    // Left and right depend on the way the interval was drawn.
    let per_side = |f: &dyn Fn(&WayAttrs) -> [f64; 2]| -> [Vec<f64>; 2] {
        [0, 1].map(|side| {
            let raw: Vec<f64> = (0..n)
                .map(|i| {
                    let (a, reversed) = intervals[i.min(n - 2)];
                    attrs[a].sides(f(&attrs[a]), reversed)[side]
                })
                .collect();
            average(&raw, &along, 12.0)
        })
    };
    let shoulders = per_side(&|a| a.shoulders);
    let paved = per_side(&|a| a.paved);
    let speed = per_station(&|a| f64::from(a.speed_kmh) / 3.6);

    // A third of what would balance the turn at the speed limit. It comes and
    // goes over some length: a road that leans within one step is a hump.
    // Where streets meet, a road stays nearly level, or the others would have to
    // climb to its edge. Only toll roads lean there too.
    let meets = |i: usize| {
        let toll = attrs[intervals[i.min(n - 2)].0].class == RoadClass::Motorway;
        !toll
            && passes
                .values()
                .any(|&k| (along[k] - along[i]).abs() < LEVEL_AT_JOINT)
    };
    let lean: Vec<f64> = (0..n)
        .map(|i| {
            let most = if meets(i) { CROWN } else { MAX_SUPERELEVATION };
            (speed[i] * speed[i] * bend[i] / (3.0 * 9.81)).clamp(-most, most)
        })
        .collect();
    let lean = average(&average(&lean, &along, 12.0), &along, 12.0);

    let stations = (0..n)
        .map(|i| {
            let mut bank = lean[i];
            for (end, at) in [(0, along[i]), (1, along[n - 1] - along[i])] {
                if ends[end].is_some() || at_port[end] {
                    bank *= ((at - LANDING_LENGTH) / 20.0).clamp(0.0, 1.0);
                }
            }
            // The outer half turns from falling to rising; the inner half only gets steeper.
            let outer = -CROWN + (bank.abs() / CROWN).min(1.0) * (bank.abs() + CROWN);
            let inner = -CROWN.max(bank.abs());
            let (left_slope, right_slope) = if bank > 0.0 {
                (outer, inner)
            } else {
                (inner, outer)
            };
            // The yard of a port has no crown.
            let crown = [(0, along[i]), (1, along[n - 1] - along[i])]
                .into_iter()
                .filter(|&(end, _)| at_port[end])
                .map(|(_, at)| ((at - STATION_SPACING) / LANDING_LENGTH).clamp(0.0, 1.0))
                .fold(1.0, f64::min);
            RoadStation {
                pos: points[i],
                up: 0.0,
                right: DVec2::new(forward[i].y, -forward[i].x),
                half_width: half_width[i],
                shoulders: [0, 1].map(|k| shoulders[k][i]),
                paved: [0, 1].map(|k| paved[k][i]),
                left_slope: left_slope * crown,
                right_slope: right_slope * crown,
                along: along[i],
            }
        })
        .collect();
    Road {
        stations,
        intervals,
        ends,
        passes,
        drawn: [0, n - 1],
        mouths: Vec::new(),
        openings: Vec::new(),
        shared: Vec::new(),
        crossed: BTreeMap::new(),
        merges: [None; 2],
        closed: chain.closed,
        grade_excess: 1.0,
        ground,
        passing: vec![[false; 2]; n],
        stops: Vec::new(),
    }
}

/// Metres from the first point.
pub(crate) fn lengths(points: &[DVec2]) -> Vec<f64> {
    let mut along = vec![0.0; points.len()];
    for i in 1..points.len() {
        along[i] = along[i - 1] + points[i].distance(points[i - 1]);
    }
    along
}

/// One over the radius at every point. Positive when turning right.
fn bends(points: &[DVec2], along: &[f64]) -> Vec<f64> {
    let last = points.len() - 1;
    let bend: Vec<f64> = (0..=last)
        .map(|i| {
            if i == 0 || i == last {
                return 0.0;
            }
            let a = (points[i] - points[i - 1]).normalize();
            let b = (points[i + 1] - points[i]).normalize();
            -a.perp_dot(b) / (0.5 * (along[i + 1] - along[i - 1]))
        })
        .collect();
    average(&bend, along, 12.0)
}

/// The rear wheels of long vehicles cut the corner, so main roads are wider in
/// sharp turns. The map only knows the usual width. The inner edge stays where
/// it is and the centre line moves outward. Returns what to add to each side.
fn widen_turns(
    points: &mut [DVec2],
    intervals: &[(usize, bool)],
    fixed: &[usize],
    attrs: &[WayAttrs],
) -> Vec<f64> {
    let last = points.len() - 1;
    let along = lengths(points);
    let extra: Vec<f64> = bends(points, &along)
        .iter()
        .enumerate()
        .map(|(i, &bend)| {
            let a = &attrs[intervals[i.min(last - 1)].0];
            // Nothing moves at places that other roads or bridges hold on to.
            let near = fixed.iter().map(|&f| (along[f] - along[i]).abs());
            let free = near.fold(f64::INFINITY, f64::min) - WIDENING_BLEND;
            widening(bend, a).copysign(bend) / 2.0 * (free / WIDENING_BLEND).clamp(0.0, 1.0)
        })
        .collect();
    let size: Vec<f64> = extra.iter().map(|e| e.abs()).collect();
    let outward = average(&extra, &along, WIDENING_BLEND);
    let before = points.to_vec();
    for i in 1..last {
        let forward = (before[i + 1] - before[i - 1]).normalize();
        points[i] -= DVec2::new(forward.y, -forward.x) * outward[i];
    }
    average(&size, &along, WIDENING_BLEND)
}

/// How much wider than usual the pavement is in a turn of this curvature: what
/// a truck needs in every lane, `length² / 2 radius`.
fn widening(bend: f64, a: &WayAttrs) -> f64 {
    let built_to_standard = matches!(
        a.class,
        RoadClass::Trunk | RoadClass::Primary | RoadClass::Secondary
    );
    if !built_to_standard || a.link || a.roundabout || a.lanes < 2 || a.bridge {
        return 0.0;
    }
    let lane = TRUCK * TRUCK * bend.abs() / 2.0;
    // Gentle turns are not widened at all.
    if lane < LEAST_WIDENING {
        return 0.0;
    }
    // Trucks in four lanes do not all turn at once.
    lane.min(MOST_WIDENING) * f64::from(a.lanes.min(2))
}

/// Plain average within `reach` metres.
fn average(values: &[f64], along: &[f64], reach: f64) -> Vec<f64> {
    let mut first = 0;
    let mut end = 0;
    (0..values.len())
        .map(|i| {
            while along[first] < along[i] - reach {
                first += 1;
            }
            while end < values.len() && along[end] <= along[i] + reach {
                end += 1;
            }
            values[first..end].iter().sum::<f64>() / (end - first) as f64
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Overrides, RoadDefaults};
    use crate::network::{Selection, build_network};
    use crate::osm::{OsmData, Way};
    use geo::{Island, LatLon};

    /// A road with a slight corner where another leaves it, and stays in place.
    fn corner_with_a_side_road(class: &str) -> Vec<RoadStation> {
        let projection = Island::Java.projection();
        let mut osm = OsmData::default();
        let nodes = [
            (1, -600.0, 0.0),
            (2, 0.0, 0.0),
            (3, 600.0, 200.0),
            (4, 300.0, -200.0),
        ];
        for (id, x, y) in nodes {
            osm.nodes.insert(id, projection.inverse(DVec2::new(x, y)));
        }
        let link = format!("{class}_link");
        let ways: [(i64, &[i64], &str); 2] = [(1, &[1, 2, 3], class), (2, &[2, 4], &link)];
        for (id, nodes, class) in ways {
            let tags = [("highway", class), ("oneway", "yes"), ("maxspeed", "100")];
            osm.ways.push(Way {
                id,
                nodes: nodes.to_vec(),
                tags: tags.map(|(k, v)| (k.to_string(), v.to_string())).into(),
            });
        }
        let defaults = RoadDefaults::load(None).unwrap();
        let (none, all) = (Overrides::default(), Selection::default());
        let net = build_network(&osm, &projection, &defaults, &none, &all).unwrap();
        let far = DVec2::splat(900.0);
        let field = HeightField::from_fn(-far, far, 0, |_| Some(5.0));
        let (roads, _) = build_roads(&net, &field, &[]);
        let longest = |a: &Road, b: &Road| a.length().total_cmp(&b.length());
        roads.into_iter().max_by(longest).unwrap().stations
    }

    #[test]
    fn a_long_bridge_rises_to_its_high_middle() {
        let projection = Island::Java.projection();
        let mut osm = OsmData::default();
        for (id, x) in [(1, -3000.0), (2, -2500.0), (3, 2500.0), (4, 3000.0)] {
            osm.nodes.insert(id, projection.inverse(DVec2::new(x, 0.0)));
        }
        for (id, bridge) in [(1, "no"), (2, "yes"), (3, "no")] {
            let tags = [("highway", "trunk"), ("bridge", bridge)];
            osm.ways.push(Way {
                id,
                nodes: vec![id, id + 1],
                tags: tags.map(|(k, v)| (k.to_string(), v.to_string())).into(),
            });
        }
        let defaults = RoadDefaults::load(None).unwrap();
        let mut overrides = Overrides::default();
        let deck = crate::config::Deck {
            at: projection.inverse(DVec2::new(0.0, 15.0)),
            up_m: 37.0,
            level_m: 400.0,
        };
        let fix = crate::config::WayOverride {
            deck: Some(deck),
            ..Default::default()
        };
        overrides.ways.insert("2".into(), fix);
        let all = Selection::default();
        let net = build_network(&osm, &projection, &defaults, &overrides, &all).unwrap();
        let far = DVec2::splat(4000.0);
        let field = HeightField::from_fn(-far, far, 0, |_| Some(5.0));
        let (roads, _) = build_roads(&net, &field, &[]);
        assert_eq!(roads.len(), 1);
        for w in roads[0].stations.windows(2) {
            let (x, up) = (w[0].pos.x.abs(), w[0].up);
            assert!(x > 190.0 || (up - 37.0).abs() < 0.01, "{up} at {x}");
            assert!(x < 2500.0 || (up - 5.0).abs() < 0.6, "{up} at {x}");
            let grade = (w[1].up - up).abs() / (w[1].along - w[0].along);
            assert!(grade < 0.031, "{grade} at {x}");
        }
    }

    #[test]
    fn a_link_leaves_the_higher_road_early_enough() {
        let (_, roads) = crate::clear::tests::two_bridges(60.0, 0.0);
        let mut road = roads[0].clone();
        road.stations.truncate(19);
        road.intervals.truncate(18);
        let along = |i: usize| road.stations[i].along;
        // Nine stations beside a road that climbs, then nine beside a level one.
        let climbing: Vec<f64> = (0..9).map(|k| 22.0 + 0.2 * f64::from(k)).collect();
        let mut beside = [climbing.clone(), vec![20.0; 9]];
        leave_early(&road, &mut beside);
        assert_eq!(beside[1].len(), 9);
        let k = beside[0].len() - 1;
        assert!(k < 8);
        assert!(beside[0][k] - 20.0 <= 0.12 * (along(10) - along(k)));
        // The same from the other end, and nothing where both are level.
        let mut beside = [vec![20.0; 9], climbing];
        leave_early(&road, &mut beside);
        assert_eq!(beside[0].len(), 9);
        assert!(beside[1].len() < 9);
        let mut beside = [vec![20.0; 9], vec![20.2; 9]];
        leave_early(&road, &mut beside);
        assert_eq!(beside.map(|b| b.len()), [9, 9]);
    }

    #[test]
    fn a_road_begins_to_lean_gently() {
        let stations = corner_with_a_side_road("motorway");
        let leans = |s: &RoadStation| s.left_slope.max(s.right_slope) > 0.01;
        assert!(stations.iter().any(leans));
        for w in stations.windows(2) {
            let step = w[1].along - w[0].along;
            let change = (w[1].left_slope - w[0].left_slope).abs();
            let climb = change * w[0].half_width / step;
            assert!(climb < 0.02, "{climb} at {}", w[0].pos);
        }
    }

    /// Others have to get across a street there, and across its median.
    #[test]
    fn a_street_is_nearly_level_at_a_junction() {
        let stations = corner_with_a_side_road("primary");
        for s in stations.iter().filter(|s| s.pos.length() < 10.0) {
            let steepest = s.left_slope.abs().max(s.right_slope.abs());
            assert!(steepest < 0.025, "{steepest} at {}", s.pos);
        }
    }

    /// Two carriageways that meet at the end of a street on a slope: where they
    /// lie on each other, a wheel must not hit an edge.
    #[test]
    fn both_sides_of_a_turn_have_one_height() {
        let projection = Island::Java.projection();
        let mut osm = OsmData::default();
        let nodes = [
            (1, -500.0, 3.0),
            (2, -20.0, 3.0),
            (3, 0.0, 0.0),
            (4, -20.0, -3.0),
            (5, -500.0, -3.0),
        ];
        for (id, x, y) in nodes {
            osm.nodes.insert(id, projection.inverse(DVec2::new(x, y)));
        }
        for (id, nodes) in [(1, [1, 2, 3]), (2, [3, 4, 5])] {
            let tags = [("highway", "secondary"), ("oneway", "yes"), ("lanes", "2")];
            osm.ways.push(Way {
                id,
                nodes: nodes.to_vec(),
                tags: tags.map(|(k, v)| (k.to_string(), v.to_string())).into(),
            });
        }
        let defaults = RoadDefaults::load(None).unwrap();
        let (none, all) = (Overrides::default(), Selection::default());
        let net = build_network(&osm, &projection, &defaults, &none, &all).unwrap();
        let far = DVec2::splat(900.0);
        let field = HeightField::from_fn(-far, far, 0, |p| Some(40.0 + 0.1 * p.y - 0.03 * p.x));
        let (roads, _) = build_roads(&net, &field, &[]);
        let [road] = &roads[..] else {
            panic!("{} roads", roads.len())
        };
        let middle = road.length() / 2.0;
        let mut pairs = 0;
        for s in road.stations.iter().filter(|s| s.along < middle - 25.0) {
            let other = road.locate(middle).0..road.intervals.len();
            let n = road.nearest_in(other, s.pos);
            if n.distance < 2.0 * s.half_width && s.along > middle - 100.0 {
                let gap = road.at(n.interval, n.t).up - s.up;
                assert!(gap.abs() < 0.1, "{gap} at {}", s.pos);
                pairs += 1;
            }
        }
        assert!(pairs > 10, "{pairs}");
    }

    #[test]
    fn a_road_that_does_not_follow_is_not_pulled_further() {
        // It comes along, and may be pulled all the way.
        let mut pull = 0.0;
        for _ in 0..60 {
            pull = pull_on(pull + 1.0, pull);
        }
        assert_eq!(pull, FURTHEST_PULL);
        // It is held, or goes the other way.
        for followed in [0.0, -4.0] {
            assert_eq!(pull_on(9.0, followed), FUTILE_PULL);
            assert_eq!(pull_on(-9.0, -followed), -FUTILE_PULL);
        }
    }

    /// A street leaves a flyover at a small angle, and meets the road below it.
    #[test]
    fn a_street_beside_a_flyover_comes_down_to_the_road_below() {
        let projection = Island::Java.projection();
        let mut osm = OsmData::default();
        let nodes = [
            (1, -600.0, 0.0),
            (2, -260.0, 0.0),
            (3, -240.0, 0.0),
            (4, 240.0, 0.0),
            (5, 600.0, 0.0),
            (6, -50.0, -6.0),
            (7, 0.0, -12.0),
            (8, 300.0, -40.0),
            (9, 0.0, -500.0),
            (10, 0.0, 500.0),
        ];
        for (id, x, y) in nodes {
            osm.nodes.insert(id, projection.inverse(DVec2::new(x, y)));
        }
        let ways = [
            (1, &[1, 2, 3][..], "0"),
            (2, &[3, 4], "1"),
            (3, &[4, 5], "0"),
            (4, &[2, 6, 7, 8], "0"),
            (5, &[9, 7, 10], "0"),
        ];
        for (id, nodes, layer) in ways {
            let bridge = if layer == "0" { "no" } else { "yes" };
            let class = if id == 4 { "tertiary" } else { "secondary" };
            let tags = [("highway", class), ("bridge", bridge), ("layer", layer)];
            osm.ways.push(Way {
                id,
                nodes: nodes.to_vec(),
                tags: tags.map(|(k, v)| (k.to_string(), v.to_string())).into(),
            });
        }
        let defaults = RoadDefaults::load(None).unwrap();
        let (none, all) = (Overrides::default(), Selection::default());
        let net = build_network(&osm, &projection, &defaults, &none, &all).unwrap();
        let far = DVec2::splat(900.0);
        let field = HeightField::from_fn(-far, far, 0, |_| Some(20.0));
        let (roads, overpasses) = build_roads(&net, &field, &[]);
        assert!(overpasses.iter().all(|o| o.clearance > 6.0));
        // The flyover and the street, each where it passes the road below.
        let up = |p: DVec2, id: i64| {
            let heights = roads.iter().filter_map(|r| {
                let n = r.nearest_in(0..r.intervals.len(), p);
                let same = r.attrs(n.interval, &net.attrs).way == id;
                (same && n.distance < 1.0).then(|| r.at(n.interval, n.t).up)
            });
            heights.fold(f64::NAN, f64::max)
        };
        // Already before the road below, where the two still touch.
        for (x, y) in [(-60.0, -5.71), (0.0, -12.0), (20.0, -13.87)] {
            let [over, beside] = [up(DVec2::new(x, 0.0), 2), up(DVec2::new(x, y), 4)];
            assert!(over - beside > 4.0, "{over} beside {beside} at {x}");
        }
        let steepest = roads.iter().map(|r| r.grade_excess).fold(0.0, f64::max);
        assert!(steepest < 1.3, "{steepest} times the steepest grade");
    }

    /// The same place, but the flyover is a bridge only from well after the joint
    /// on, so both roads use its ramp.
    #[test]
    fn a_street_shares_the_ramp_of_a_flyover_that_begins_later() {
        let projection = Island::Java.projection();
        let mut osm = OsmData::default();
        let nodes = [
            (1, -600.0, 0.0),
            (2, -260.0, 0.0),
            (3, -200.0, 0.0),
            (4, 340.0, 0.0),
            (5, 700.0, 0.0),
            (6, -120.0, -7.0),
            (7, 30.0, -20.0),
            (8, 30.0, -500.0),
            (9, 30.0, 500.0),
        ];
        for (id, x, y) in nodes {
            osm.nodes.insert(id, projection.inverse(DVec2::new(x, y)));
        }
        let ways = [
            (1, &[1, 2, 3][..], "0"),
            (2, &[3, 4], "1"),
            (3, &[4, 5], "0"),
            (4, &[2, 6, 7], "0"),
            (5, &[8, 7, 9], "0"),
        ];
        for (id, nodes, layer) in ways {
            let bridge = if layer == "0" { "no" } else { "yes" };
            let class = if id == 4 { "tertiary" } else { "secondary" };
            let oneway = if id == 5 { "no" } else { "yes" };
            let tags = [
                ("highway", class),
                ("bridge", bridge),
                ("layer", layer),
                ("oneway", oneway),
            ];
            osm.ways.push(Way {
                id,
                nodes: nodes.to_vec(),
                tags: tags.map(|(k, v)| (k.to_string(), v.to_string())).into(),
            });
        }
        let defaults = RoadDefaults::load(None).unwrap();
        let (none, all) = (Overrides::default(), Selection::default());
        let net = build_network(&osm, &projection, &defaults, &none, &all).unwrap();
        let far = DVec2::splat(900.0);
        let field = HeightField::from_fn(-far, far, 0, |_| Some(20.0));
        let (roads, _) = build_roads(&net, &field, &[]);
        // One pavement until there is room for two.
        let street = roads.iter().find(|r| r.merges[0].is_some()).unwrap();
        let parts = street.stations[street.merges[0].unwrap().parts].along;
        assert!(parts > 90.0, "parted after {parts} m");
        // It comes down to the road below all the same.
        let up = |s: &RoadStation| s.up;
        assert!(street.stations.last().map(up).unwrap() < 21.0);
        assert!(street.grade_excess < 1.3, "{}", street.grade_excess);
    }

    /// A viaduct of 6 km that crosses a flyover at one end, which crosses a street.
    #[test]
    fn a_long_viaduct_is_high_only_where_it_has_to_be() {
        let projection = Island::Java.projection();
        let mut osm = OsmData::default();
        let ways = [
            (1, [(-900.0, 0.0), (-500.0, 0.0)], "0"),
            (2, [(-500.0, 0.0), (5500.0, 0.0)], "2"),
            (3, [(5500.0, 0.0), (5900.0, 0.0)], "0"),
            (4, [(0.0, -900.0), (0.0, -150.0)], "0"),
            (5, [(0.0, -150.0), (0.0, 150.0)], "1"),
            (6, [(0.0, 150.0), (0.0, 900.0)], "0"),
            (7, [(-300.0, 60.0), (300.0, 60.0)], "0"),
        ];
        let mut ids: BTreeMap<[i64; 2], i64> = BTreeMap::new();
        for (id, line, layer) in ways {
            let nodes = line.map(|(x, y)| {
                let next = ids.len() as i64 + 1;
                let node = *ids.entry([x as i64, y as i64]).or_insert(next);
                osm.nodes.insert(node, projection.inverse(DVec2::new(x, y)));
                node
            });
            let bridge = if layer == "0" { "no" } else { "yes" };
            let tags = [("highway", "trunk"), ("bridge", bridge), ("layer", layer)];
            osm.ways.push(Way {
                id,
                nodes: nodes.to_vec(),
                tags: tags.map(|(k, v)| (k.to_string(), v.to_string())).into(),
            });
        }
        let defaults = RoadDefaults::load(None).unwrap();
        let (none, all) = (Overrides::default(), Selection::default());
        let net = build_network(&osm, &projection, &defaults, &none, &all).unwrap();
        let far = DVec2::new(6000.0, 1000.0);
        let field = HeightField::from_fn(-far, far, 0, |_| Some(20.0));
        let (roads, overpasses) = build_roads(&net, &field, &[]);
        assert_eq!(overpasses.len(), 2);
        for o in &overpasses {
            assert!(o.clearance > 6.0, "{} at {}", o.clearance, o.at);
        }
        let viaduct = roads
            .iter()
            .max_by(|a, b| a.length().total_cmp(&b.length()));
        let height = |x: f64| {
            let stations = &viaduct.unwrap().stations;
            let near = |s: &&RoadStation| (s.pos.x - x).abs();
            let s = stations.iter().min_by(|a, b| near(a).total_cmp(&near(b)));
            s.unwrap().up - 20.0
        };
        assert!(height(0.0) > 12.0, "{}", height(0.0));
        for x in [1500.0, 3000.0, 4500.0] {
            assert!((height(x) - VIADUCT).abs() < 0.5, "{} at {x}", height(x));
        }
    }

    /// Its ramp may be held up by something else. If it stayed below, the edge of
    /// the ramp would hang over its lanes.
    #[test]
    fn a_long_viaduct_comes_up_to_its_ramp() {
        let main_gives_way = |length: f64| {
            let projection = Island::Java.projection();
            let mut osm = OsmData::default();
            let ways = [
                ("motorway", "yes", [(-length, 0.0), (length, 0.0)]),
                ("motorway_link", "yes", [(-200.0, -13.0), (200.0, -13.0)]),
                ("primary", "no", [(0.0, -300.0), (0.0, 300.0)]),
            ];
            for (id, (class, bridge, line)) in (1..).zip(ways) {
                let nodes = [10 * id, 10 * id + 1];
                for (node, (x, y)) in nodes.into_iter().zip(line) {
                    osm.nodes.insert(node, projection.inverse(DVec2::new(x, y)));
                }
                let layer = if bridge == "yes" { "1" } else { "0" };
                let tags = [("highway", class), ("bridge", bridge), ("layer", layer)];
                let oneway = [("oneway", if bridge == "yes" { "yes" } else { "no" })];
                let tags = tags.into_iter().chain(oneway);
                osm.ways.push(Way {
                    id,
                    nodes: nodes.to_vec(),
                    tags: tags.map(|(k, v)| (k.to_string(), v.to_string())).collect(),
                });
            }
            let defaults = RoadDefaults::load(None).unwrap();
            let (none, all) = (Overrides::default(), Selection::default());
            let net = build_network(&osm, &projection, &defaults, &none, &all).unwrap();
            let far = DVec2::new(length + 100.0, 400.0);
            let field = HeightField::from_fn(-far, far, 0, |_| Some(20.0));
            let (roads, _) = build_roads(&net, &field, &[]);
            let lifts: Vec<Lift> = net
                .crossings
                .iter()
                .map(|c| Lift::new(c, &roads, &net.attrs))
                .collect();
            assert_eq!(lifts.len(), 2);
            let found = find_companions(&roads, &net.attrs, &lifts);
            let main = (0..roads.len()).max_by(|&a, &b| {
                let long = |c: usize| roads[c].length();
                long(a).total_cmp(&long(b))
            });
            let list = &found[main.unwrap()];
            let pulls = list.iter().filter(|c| c.pull > 0.0);
            pulls.inspect(|c| assert!(c.only_up)).count() > 0
        };
        assert!(main_gives_way(900.0));
        assert!(!main_gives_way(400.0), "a short bridge is straight");
    }

    /// A long road that turns three times to the right and then crosses itself.
    #[test]
    fn a_loop_clears_its_own_road() {
        let projection = Island::Java.projection();
        let mut osm = OsmData::default();
        let nodes = [
            (1, -40_000.0, 0.0),
            (2, 100.0, 0.0),
            (3, 200.0, -100.0),
            (4, 100.0, -200.0),
            (5, 0.0, -100.0),
            (6, 0.0, 600.0),
        ];
        for (id, x, y) in nodes {
            osm.nodes.insert(id, projection.inverse(DVec2::new(x, y)));
        }
        let bridge = [("bridge", "yes"), ("layer", "1")];
        for (id, nodes, more) in [(1, &[1, 2, 3, 4, 5][..], &[][..]), (2, &[5, 6], &bridge)] {
            let tags = [("highway", "motorway_link"), ("oneway", "yes")];
            osm.ways.push(Way {
                id,
                nodes: nodes.to_vec(),
                tags: tags
                    .iter()
                    .chain(more)
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect(),
            });
        }
        let defaults = RoadDefaults::load(None).unwrap();
        let (none, all) = (Overrides::default(), Selection::default());
        let net = build_network(&osm, &projection, &defaults, &none, &all).unwrap();
        let far = DVec2::new(41_000.0, 1500.0);
        let field = HeightField::from_fn(-far, far, 0, |_| Some(20.0));
        let (roads, overpasses) = build_roads(&net, &field, &[]);
        assert_eq!((roads.len(), overpasses.len()), (1, 1));
        assert_eq!(overpasses[0].upper, overpasses[0].lower);
        assert!(overpasses[0].clearance > 6.0, "{}", overpasses[0].clearance);
    }

    /// A street with a flyover in its middle that starts 50 m from the crossing.
    /// The street itself goes on right below the flyover.
    #[test]
    fn a_cutting_is_straight_only_through_a_hill() {
        let cuts = [false, true, true, true, false];
        let length = [50.0; 5];
        let through = |ground: [f64; 6]| {
            let mut structure = vec![false; 5];
            cut_hills(&mut structure, &cuts, &ground, &length);
            structure
        };
        assert_eq!(through([5.0, 5.0, 20.0, 18.0, 6.0, 5.0]), cuts);
        assert_eq!(through([5.0, 5.0, 6.0, 6.0, 6.0, 5.0]), [false; 5]);
    }

    #[test]
    fn a_bridge_does_not_reach_low_over_the_road_beside_it() {
        // How far the shoulder of the upper bridge reaches over the lower one.
        let over = |above: f64| {
            let (_, mut roads) = crate::clear::tests::two_bridges(9.0, above);
            let middle = roads[1].stations.len() / 2;
            for road in &mut roads {
                for s in &mut road.stations {
                    s.shoulders = [3.5; 2];
                }
            }
            narrow_shoulders(&mut roads);
            let [low, high] = [&roads[0].stations[middle], &roads[1].stations[middle]];
            low.pos.y + low.half_width - (high.pos.y - high.outer(1.0))
        };
        assert!(over(2.6) <= 0.0, "{:.2} m with 1.5 m below it", over(2.6));
        assert!(over(6.5) > 0.5, "{:.2} m with room below", over(6.5));
    }

    /// A main road below a street with a junction 60 m from the crossing.
    #[test]
    fn an_underpass_is_dug_and_the_street_above_stays() {
        let mut osm = OsmData::default();
        for (id, x, y) in [
            (1, -900.0, 0.0),
            (2, -30.0, 0.0),
            (3, 30.0, 0.0),
            (4, 900.0, 0.0),
            (5, 0.0, -600.0),
            (6, 0.0, 60.0),
            (7, 0.0, 600.0),
            (8, 500.0, 62.0),
        ] {
            let at = LatLon::new(-7.0 + y / 110_600.0, 110.0 + x / 110_500.0);
            osm.nodes.insert(id, at);
        }
        let mut way = |id: i64, nodes: &[i64], tags: &[(&str, &str)]| {
            let tags = tags.iter().map(|(k, v)| (k.to_string(), v.to_string()));
            osm.ways.push(Way {
                id,
                nodes: nodes.to_vec(),
                tags: tags.collect(),
            });
        };
        let below = [("highway", "primary"), ("tunnel", "yes"), ("layer", "-1")];
        way(1, &[1, 2], &[("highway", "primary")]);
        way(2, &[2, 3], &below);
        way(3, &[3, 4], &[("highway", "primary")]);
        way(4, &[5, 6, 7], &[("highway", "secondary")]);
        way(5, &[6, 8], &[("highway", "secondary")]);
        let projection = Island::Java.projection();
        let net = build_network(
            &osm,
            &projection,
            &RoadDefaults::load(None).unwrap(),
            &Overrides::default(),
            &Selection::default(),
        )
        .unwrap();
        let middle = projection.forward(LatLon::new(-7.0, 110.0));
        let far = DVec2::splat(1500.0);
        let field = HeightField::from_fn(middle - far, middle + far, 0, |_| Some(10.0));
        let (roads, overpasses) = build_roads(&net, &field, &[]);

        assert_eq!(overpasses.len(), 1);
        let o = &overpasses[0];
        assert!(o.clearance > 6.0, "{:.2} m of room", o.clearance);
        for s in &roads[o.upper].stations {
            assert!((s.up - 10.0).abs() < 0.3, "the street is at {:.1}", s.up);
        }
    }

    #[test]
    fn a_short_flyover_clears_the_street_without_lifting_it() {
        let mut osm = OsmData::default();
        // Metres to the east and to the north.
        for (id, x, y) in [
            (1, -900.0, 0.0),
            (2, -50.0, 0.0),
            (3, -35.0, 0.0),
            (4, 200.0, 0.0),
            (5, 215.0, 0.0),
            (6, 900.0, 0.0),
            (7, -40.0, 1.0),
            (8, 0.0, 1.5),
            (9, 205.0, 1.0),
            (10, 0.0, -600.0),
            (11, 0.0, 600.0),
        ] {
            let at = LatLon::new(-7.0 + y / 110_600.0, 110.0 + x / 110_500.0);
            osm.nodes.insert(id, at);
        }
        let mut way = |id: i64, nodes: &[i64], tags: &[(&str, &str)]| {
            let tags = tags.iter().map(|(k, v)| (k.to_string(), v.to_string()));
            osm.ways.push(Way {
                id,
                nodes: nodes.to_vec(),
                tags: tags.collect(),
            });
        };
        way(1, &[1, 2], &[("highway", "trunk")]);
        way(2, &[2, 3], &[("highway", "primary")]);
        way(
            3,
            &[3, 4],
            &[("highway", "primary"), ("bridge", "yes"), ("layer", "1")],
        );
        way(4, &[4, 5], &[("highway", "primary")]);
        way(5, &[5, 6], &[("highway", "trunk")]);
        way(6, &[2, 7, 8, 9, 5], &[("highway", "trunk")]);
        way(7, &[10, 8, 11], &[("highway", "primary")]);
        let projection = Island::Java.projection();
        let net = build_network(
            &osm,
            &projection,
            &RoadDefaults::load(None).unwrap(),
            &Overrides::default(),
            &Selection::default(),
        )
        .unwrap();
        let middle = projection.forward(LatLon::new(-7.0, 110.0));
        let far = DVec2::splat(1500.0);
        let field = HeightField::from_fn(middle - far, middle + far, 0, |_| Some(10.0));
        let (roads, overpasses) = build_roads(&net, &field, &[]);

        assert!(!overpasses.is_empty());
        for o in &overpasses {
            assert!(o.clearance > 6.0, "{:.2} m of room", o.clearance);
        }
        for road in &roads {
            for (i, s) in road.stations.iter().enumerate() {
                let above = s.up - 10.0;
                assert!((-1.0..16.0).contains(&above), "{above:.1} m above ground");
                let near = i.min(road.intervals.len() - 1);
                if s.pos.distance(middle) < 8.0 && !road.attrs(near, &net.attrs).bridge {
                    assert!(above < 3.0, "the street is {above:.1} m above ground");
                }
            }
        }
    }

    /// The map joins the ramp to the street beside it just before the bridge.
    #[test]
    fn a_link_from_a_ramp_to_the_street_beside_it_is_left_out() {
        let mut osm = OsmData::default();
        for (id, x, y) in [
            (1, -900.0, 0.0),
            (2, -100.0, 0.0),
            (3, -60.0, 0.0),
            (4, 60.0, 0.0),
            (5, 900.0, 0.0),
            (6, -900.0, 15.0),
            (7, -100.0, 15.0),
            (8, 0.0, 15.0),
            (9, 900.0, 15.0),
            (10, 0.0, -600.0),
            (11, 0.0, 600.0),
            // Far from the bridge, where both are on the ground.
            (12, -700.0, 0.0),
            (13, -700.0, 15.0),
        ] {
            let at = LatLon::new(-7.0 + y / 110_600.0, 110.0 + x / 110_500.0);
            osm.nodes.insert(id, at);
        }
        let mut way = |id: i64, nodes: &[i64], more: &[(&str, &str)]| {
            let tags = [("highway", "primary"), ("oneway", "yes")];
            let tags = tags.iter().chain(more);
            osm.ways.push(Way {
                id,
                nodes: nodes.to_vec(),
                tags: tags.map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            });
        };
        way(1, &[1, 12, 2, 3], &[]);
        way(2, &[3, 4], &[("bridge", "yes"), ("layer", "1")]);
        way(3, &[4, 5], &[]);
        way(4, &[6, 13, 7, 8, 9], &[]);
        way(5, &[10, 8, 11], &[]);
        way(6, &[2, 7], &[]);
        way(7, &[12, 13], &[]);
        let projection = Island::Java.projection();
        let defaults = RoadDefaults::load(None).unwrap();
        let middle = projection.forward(LatLon::new(-7.0, 110.0));
        let far = DVec2::splat(1500.0);
        let field = HeightField::from_fn(middle - far, middle + far, 0, |_| Some(10.0));
        let steep = |without: BTreeSet<[i64; 2]>| {
            let selection = Selection {
                without,
                ..Selection::default()
            };
            let none = Overrides::default();
            let net = build_network(&osm, &projection, &defaults, &none, &selection).unwrap();
            let (roads, _) = build_roads(&net, &field, &[]);
            let found = steep_links(&net, &roads).into_iter();
            let ways = found.map(|l| net.attrs[net.chains[l.chain].spans[0].0].way);
            (ways.collect::<Vec<_>>(), net.chains.len())
        };
        let (found, before) = steep(BTreeSet::new());
        assert_eq!(found, [6]);
        let (found, after) = steep(BTreeSet::from([[2, 7]]));
        assert!(found.is_empty());
        assert_eq!(after, before - 1, "nothing else is lost");
    }

    /// Two roads side by side with a metre and a half between them.
    #[test]
    fn the_shoulder_of_a_higher_road_ends_before_the_next_pavement() {
        let mut osm = OsmData::default();
        let projection = Island::Java.projection();
        let apart = 7.8;
        let ends = [(1, -300.0, 0.0), (2, 300.0, 0.0)];
        for (id, x, y) in ends {
            let place = |y: f64| projection.inverse(DVec2::new(x, y));
            osm.nodes.insert(id, place(y));
            osm.nodes.insert(id + 2, place(y + apart));
        }
        for (id, nodes) in [(1, vec![1, 2]), (2, vec![3, 4])] {
            let tags = [("highway", "secondary"), ("oneway", "yes")];
            let tags = tags.map(|(k, v)| (k.to_string(), v.to_string()));
            osm.ways.push(Way {
                id,
                nodes,
                tags: tags.into(),
            });
        }
        let net = build_network(
            &osm,
            &projection,
            &RoadDefaults::load(None).unwrap(),
            &Overrides::default(),
            &Selection::default(),
        )
        .unwrap();
        let far = DVec2::splat(600.0);
        let field = HeightField::from_fn(-far, far, 0, |_| Some(10.0));
        let (level, _) = build_roads(&net, &field, &[]);
        let middle = |roads: &[Road]| [0, 1].map(|r| roads[r].stations[100]);
        let wide = middle(&level);
        let gap = apart - wide[0].half_width - wide[1].half_width;
        // The second road is on the left of the first one.
        let facing = |s: &[RoadStation; 2]| s[0].shoulder(-1.0) + s[1].shoulder(1.0);
        assert!(gap > 0.3 && gap < facing(&wide), "{gap}");

        let mut stepped = level.clone();
        for s in &mut stepped[1].stations {
            s.up += 0.5;
        }
        narrow_shoulders(&mut stepped);
        let narrow = middle(&stepped);
        assert!(facing(&narrow) < gap + 0.01);
        // At the same height the shoulders may meet.
        let before = middle(&level).map(|s| s.shoulders);
        let mut again = level;
        narrow_shoulders(&mut again);
        assert_eq!(middle(&again).map(|s| s.shoulders), before);
    }
}
