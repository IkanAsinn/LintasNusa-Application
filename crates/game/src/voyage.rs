//! The way of a ferry between two ports, and how its time passes: all of it,
//! or only the beginning, some pictures and the end.

use geo::WorldPos;
use glam::{DVec2, Quat, Vec3};

/// Ship's middle at the berth, in front of the quay.
pub const BERTH: f64 = 72.0;
/// Nine knots.
const CRUISE: f64 = 4.6;
const GATHER: f64 = 0.03;
const SLOW: f64 = 0.015;
/// Straight out of the port and straight in.
const OUT: f64 = 500.0;
const IN: f64 = 900.0;
const POINT_EVERY: f64 = 20.0;

/// The short version: seconds as they are at both ends, pictures between.
const LEAD: f64 = 80.0;
const TAIL: f64 = 100.0;
const FILM: f64 = 16.0;
/// Where along the way each picture begins.
const FILMS: [f64; 3] = [0.10, 0.52, 0.90];
/// The sea passes faster in the pictures.
const RATE: f64 = 7.0;
const FADE: f64 = 0.7;

/// Place and direction of something that carries its own coordinates: right,
/// up and back, like the models.
#[derive(Clone, Copy, Debug, Default)]
pub struct Frame {
    pub at: WorldPos,
    /// Clockwise from north.
    pub yaw: f64,
}

impl Frame {
    pub fn to_world(self, p: Vec3) -> WorldPos {
        let (sin, cos) = self.yaw.sin_cos();
        let (right, front) = (f64::from(p.x), -f64::from(p.z));
        WorldPos::new(
            self.at.east + right * cos + front * sin,
            self.at.north - right * sin + front * cos,
            self.at.up + f64::from(p.y),
        )
    }

    pub fn to_local(self, p: WorldPos) -> Vec3 {
        let (sin, cos) = self.yaw.sin_cos();
        let d = p.plane() - self.at.plane();
        Vec3::new(
            (d.x * cos - d.y * sin) as f32,
            (p.up - self.at.up) as f32,
            -(d.x * sin + d.y * cos) as f32,
        )
    }

    pub fn turn(self) -> Quat {
        Quat::from_rotation_y(-self.yaw as f32)
    }

    pub fn ahead(self) -> DVec2 {
        let (sin, cos) = self.yaw.sin_cos();
        DVec2::new(sin, cos)
    }

    /// The ship at its berth, looking out to sea, for the frame of a port.
    pub fn berth(self) -> Self {
        Self {
            at: self.to_world(Vec3::new(0.0, 0.0, -BERTH as f32)),
            yaw: self.yaw,
        }
    }

    pub fn reversed(self) -> Self {
        Self {
            at: self.at,
            yaw: self.yaw + std::f64::consts::PI,
        }
    }

    pub fn mix(self, to: Self, t: f64) -> Self {
        let turn = (to.yaw - self.yaw + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
            - std::f64::consts::PI;
        let (a, b) = (self.at, to.at);
        Self {
            at: WorldPos::new(
                a.east + (b.east - a.east) * t,
                a.north + (b.north - a.north) * t,
                a.up + (b.up - a.up) * t,
            ),
            yaw: self.yaw + turn * t,
        }
    }
}

/// Points at equal distances from berth to berth.
#[derive(Clone, Debug)]
pub struct Route {
    points: Vec<DVec2>,
    pub length: f64,
}

impl Route {
    /// `from` and `to` are the ports, both looking out to sea.
    pub fn new(from: Frame, to: Frame) -> Self {
        let start = from.berth().at.plane();
        let end = to.berth().at.plane();
        let a = start + from.ahead() * OUT;
        let d = end + to.ahead() * IN;
        let reach = (a.distance(d) * 0.3).min(3500.0);
        let (b, c) = (a + from.ahead() * reach, d + to.ahead() * reach);
        let mut rough = vec![start];
        for i in 0..=400 {
            let t = f64::from(i) / 400.0;
            let u = 1.0 - t;
            rough.push(
                a * (u * u * u) + b * (3.0 * u * u * t) + c * (3.0 * u * t * t) + d * (t * t * t),
            );
        }
        rough.push(end);
        let length: f64 = rough.windows(2).map(|w| w[0].distance(w[1])).sum();
        let count = (length / POINT_EVERY).ceil().max(1.0) as usize;
        let mut points = Vec::with_capacity(count + 1);
        let (mut i, mut before) = (0, 0.0);
        for k in 0..count {
            let s = length * k as f64 / count as f64;
            while before + rough[i].distance(rough[i + 1]) < s {
                before += rough[i].distance(rough[i + 1]);
                i += 1;
            }
            let t = (s - before) / rough[i].distance(rough[i + 1]);
            points.push(rough[i].lerp(rough[i + 1], t));
        }
        points.push(end);
        Self { points, length }
    }

    /// The same way in other coordinates. Both planes are Mercator maps, so it
    /// keeps its shape; distances along it stay those of the first plane.
    pub fn mapped(&self, to: impl Fn(DVec2) -> DVec2) -> Self {
        Self {
            points: self.points.iter().map(|p| to(*p)).collect(),
            length: self.length,
        }
    }

    #[cfg(test)]
    pub fn points(&self) -> &[DVec2] {
        &self.points
    }

    fn direction(&self, i: isize) -> DVec2 {
        let last = self.points.len() as isize - 1;
        let at = |i: isize| self.points[i.clamp(0, last) as usize];
        // Over a ship's length, so that it turns as a whole.
        (at(i + 3) - at(i - 3)).normalize_or(DVec2::Y)
    }

    pub fn at(&self, s: f64) -> Frame {
        let last = self.points.len() - 1;
        let u = (s / self.length).clamp(0.0, 1.0) * last as f64;
        let i = (u as usize).min(last - 1);
        let t = u - i as f64;
        let p = self.points[i].lerp(self.points[i + 1], t);
        let way = self
            .direction(i as isize)
            .lerp(self.direction(i as isize + 1), t);
        Frame {
            at: WorldPos::new(p.x, p.y, 0.0),
            yaw: way.x.atan2(way.y),
        }
    }
}

/// Distance and speed after so many seconds under way, and how long it takes.
#[derive(Clone, Copy, Debug)]
struct Sail {
    length: f64,
    top: f64,
    total: f64,
}

impl Sail {
    fn new(length: f64) -> Self {
        // A short way leaves no time for full speed.
        let top = CRUISE.min((2.0 * length / (1.0 / GATHER + 1.0 / SLOW)).sqrt());
        let slopes = top * top / 2.0 * (1.0 / GATHER + 1.0 / SLOW);
        Self {
            length,
            top,
            total: (length - slopes) / top + top / GATHER + top / SLOW,
        }
    }

    fn distance(&self, t: f64) -> f64 {
        let t = t.clamp(0.0, self.total);
        let left = self.total - t;
        if t < self.top / GATHER {
            GATHER * t * t / 2.0
        } else if left < self.top / SLOW {
            self.length - SLOW * left * left / 2.0
        } else {
            let start = self.top / GATHER;
            self.top * (t - start / 2.0)
        }
    }

    fn speed(&self, t: f64) -> f64 {
        let left = self.total - t;
        (GATHER * t).min(SLOW * left).clamp(0.0, self.top)
    }

    /// When it has come so far.
    fn when(&self, distance: f64) -> f64 {
        let (mut low, mut high) = (0.0, self.total);
        for _ in 0..60 {
            let middle = (low + high) / 2.0;
            if self.distance(middle) < distance {
                low = middle;
            } else {
                high = middle;
            }
        }
        high
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pace {
    Short,
    Real,
}

/// One crossing under way.
#[derive(Clone, Debug)]
pub struct Voyage {
    route: Route,
    sail: Sail,
    pub pace: Pace,
    /// Seconds the player has spent, and those at which the hour was read.
    time: f64,
    read: f64,
    /// The second half lies in the coordinates of the other port.
    pub handed_over: bool,
}

impl Voyage {
    pub fn new(route: Route, pace: Pace) -> Self {
        let sail = Sail::new(route.length);
        // Too near for pictures: just go.
        let short = pace == Pace::Short && sail.total > LEAD + TAIL + 600.0;
        Self {
            route,
            sail,
            pace: if short { Pace::Short } else { Pace::Real },
            time: 0.0,
            read: 0.0,
            handed_over: false,
        }
    }

    /// Hours a crossing takes, whatever the player sees of it.
    pub fn hours(route: &Route) -> f64 {
        Sail::new(route.length).total / 3600.0
    }

    /// Minutes the player spends on the short version.
    pub fn short_minutes() -> f64 {
        (LEAD + FILM * FILMS.len() as f64 + TAIL) / 60.0
    }

    fn duration(&self) -> f64 {
        match self.pace {
            Pace::Real => self.sail.total,
            Pace::Short => LEAD + FILM * FILMS.len() as f64 + TAIL,
        }
    }

    /// The picture that is shown, and how much of it is over.
    fn film(&self, time: f64) -> Option<(usize, f64)> {
        let t = (time - LEAD) / FILM;
        (self.pace == Pace::Short && (0.0..FILMS.len() as f64).contains(&t))
            .then(|| (t as usize, t.fract()))
    }

    /// Seconds at sea that the ship is seen at.
    fn at_sea(&self, time: f64) -> f64 {
        match (self.pace, self.film(time)) {
            (Pace::Real, _) => time,
            (_, Some((i, share))) => {
                self.sail.when(self.sail.length * FILMS[i]) + share * FILM * RATE
            }
            _ if time < LEAD => time,
            _ => self.sail.total - (self.duration() - time),
        }
    }

    /// Seconds that have gone by on the clock.
    fn on_the_clock(&self, time: f64) -> f64 {
        if self.pace == Pace::Real || time < LEAD {
            return time;
        }
        let films = FILM * FILMS.len() as f64;
        let share = ((time - LEAD) / films).min(1.0);
        let between = self.sail.total - LEAD - TAIL;
        LEAD + between * share + (time - LEAD - films).max(0.0)
    }

    /// Goes on for `dt` seconds. Returns the hours that pass on the clock.
    pub fn advance(&mut self, dt: f64) -> f64 {
        self.time = (self.time + dt).min(self.duration());
        let now = self.on_the_clock(self.time);
        let hours = (now - self.read) / 3600.0;
        self.read = now;
        hours
    }

    /// To the next part of the short version, or in the long one to where the
    /// other port comes near.
    pub fn skip(&mut self) {
        let to = match self.pace {
            Pace::Real => self.sail.total - TAIL,
            Pace::Short => LEAD + FILM * FILMS.len() as f64 - FADE,
        };
        self.time = self.time.max(to);
    }

    pub fn is_over(&self) -> bool {
        self.time >= self.duration()
    }

    pub fn frame(&self) -> Frame {
        self.route.at(self.sail.distance(self.at_sea(self.time)))
    }

    /// Metres per second through the water.
    pub fn speed(&self) -> f64 {
        self.sail.speed(self.at_sea(self.time))
    }

    /// Share of the way that lies behind.
    pub fn share(&self) -> f64 {
        self.sail.distance(self.at_sea(self.time)) / self.sail.length
    }

    /// Seconds on the clock until the ramp comes down.
    pub fn left(&self) -> f64 {
        self.sail.total - self.on_the_clock(self.time)
    }

    /// Seconds since the ropes were let go, and until they are fast again.
    pub fn ends(&self) -> [f64; 2] {
        [self.time, self.duration() - self.time]
    }

    pub fn wants_other_plane(&self) -> bool {
        !self.handed_over && self.share() > 0.5
    }

    pub fn hand_over(&mut self, to: impl Fn(DVec2) -> DVec2) {
        self.route = self.route.mapped(to);
        self.handed_over = true;
    }

    pub fn is_film(&self) -> bool {
        self.film(self.time).is_some()
    }

    /// Black over the picture, from 0 to 1, around every cut.
    pub fn dark(&self) -> f32 {
        if self.pace == Pace::Real {
            return 0.0;
        }
        (0..=FILMS.len())
            .map(|i| (self.time - LEAD - FILM * i as f64).abs())
            .map(|away| 1.0 - away / FADE)
            .fold(0.0, f64::max) as f32
    }

    /// How fast clouds race, compared to a calm day.
    pub fn rush(&self) -> f64 {
        if self.is_film() { 30.0 } else { 1.0 }
    }

    /// Eye and what it looks at in the pictures, in the coordinates of the ship.
    pub fn camera(&self) -> Option<(Vec3, Vec3)> {
        let (i, share) = self.film(self.time)?;
        let t = share as f32;
        Some(match i {
            // High behind the stern, coming round.
            0 => {
                let turn = 0.5 + 0.35 * t;
                let away = 170.0;
                (
                    Vec3::new(-away * turn.sin(), 48.0 - 8.0 * t, away * turn.cos()),
                    Vec3::new(0.0, 6.0, -10.0),
                )
            }
            // Low over the waves, while the ship goes by.
            1 => (
                Vec3::new(62.0, 5.0, -95.0 + 75.0 * t),
                Vec3::new(0.0, 9.0, -8.0 + 10.0 * t),
            ),
            // Over the bow towards the land ahead.
            _ => (
                Vec3::new(24.0 - 10.0 * t, 30.0 + 4.0 * t, 105.0 - 20.0 * t),
                Vec3::new(0.0, 12.0, -160.0),
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geo::Island;

    fn ports() -> (Frame, Frame) {
        let port = |east, north, degrees: f64| Frame {
            at: WorldPos::new(east, north, 0.0),
            yaw: degrees.to_radians(),
        };
        (port(0.0, 0.0, 180.0), port(-28_000.0, 1500.0, 95.0))
    }

    #[test]
    fn frames_turn_there_and_back() {
        let frame = Frame {
            at: WorldPos::new(-496_153.4, -142_934.5, 0.0),
            yaw: 2.2,
        };
        for p in [Vec3::new(3.0, 8.9, -40.0), Vec3::new(-7.0, 0.0, 51.0)] {
            assert!(frame.to_local(frame.to_world(p)).distance(p) < 1e-4);
        }
        let north = Frame::default();
        let ahead = north.to_world(Vec3::new(1.0, 2.0, -5.0));
        assert_eq!((ahead.east, ahead.north, ahead.up), (1.0, 5.0, 2.0));
        // The engine turns the same way.
        let by_engine = frame.turn() * Vec3::new(3.0, 0.0, -40.0);
        let here = frame.to_world(Vec3::new(3.0, 0.0, -40.0));
        assert!((here.east - frame.at.east - f64::from(by_engine.x)).abs() < 1e-4);
        assert!((here.north - frame.at.north + f64::from(by_engine.z)).abs() < 1e-4);
    }

    #[test]
    fn the_way_leaves_and_enters_ports_straight() {
        let (from, to) = ports();
        let route = Route::new(from, to);
        for s in [0.0, 50.0, 150.0, 300.0] {
            let here = from.to_local(route.at(s).at);
            assert!(here.x.abs() < 0.5, "{here} after {s} m");
            assert!((f64::from(-here.z) - BERTH - s).abs() < 0.5);
            let there = to.to_local(route.at(route.length - s).at);
            assert!(there.x.abs() < 0.5, "{there} {s} m before the end");
        }
        let turned =
            |f: Frame, yaw: f64| (f.yaw - yaw).sin().abs() < 1e-3 && (f.yaw - yaw).cos() > 0.0;
        assert!(turned(route.at(0.0), from.yaw));
        // Ends first with its bow.
        assert!(turned(route.at(route.length), to.reversed().yaw));
        // No ship turns tighter than this.
        for w in route.points().windows(3) {
            let (a, b) = (w[1] - w[0], w[2] - w[1]);
            let radius = a.length() / a.angle_to(b).abs().max(1e-12);
            assert!(radius > 500.0, "{radius}");
        }
    }

    #[test]
    fn the_same_way_on_both_islands() {
        let java = Island::Java.projection();
        let sumatra = Island::Sumatra.projection();
        let (mut from, mut to) = ports();
        let middle = java.forward(geo::LatLon::new(-5.9, 105.9));
        for f in [&mut from, &mut to] {
            f.at.east += middle.x;
            f.at.north += middle.y;
        }
        let mut voyage = Voyage::new(Route::new(from, to), Pace::Real);
        while !voyage.wants_other_plane() {
            voyage.advance(1.0);
        }
        let before = voyage.frame();
        voyage.hand_over(|p| sumatra.forward(java.inverse(p)));
        let after = voyage.frame();
        assert!((before.yaw - after.yaw).abs() < 1e-6);
        let there = java.forward(sumatra.inverse(after.at.plane()));
        assert!(there.distance(before.at.plane()) < 1e-3);
        assert!(!voyage.wants_other_plane());
    }

    #[test]
    fn real_time_is_about_two_hours_and_never_jumps() {
        let (from, to) = ports();
        let mut voyage = Voyage::new(Route::new(from, to), Pace::Real);
        let mut before = voyage.frame();
        let (mut hours, mut seconds) = (0.0, 0.0);
        while !voyage.is_over() {
            hours += voyage.advance(1.0);
            seconds += 1.0;
            let now = voyage.frame();
            assert!(now.at.plane().distance(before.at.plane()) < CRUISE + 0.1);
            before = now;
        }
        assert!((hours - seconds / 3600.0).abs() < 1e-3);
        assert!((1.5..2.3).contains(&hours), "{hours}");
        let berth = to.berth().at.plane();
        assert!(before.at.plane().distance(berth) < 0.01);
        assert!(voyage.speed() < 0.05);
    }

    #[test]
    fn the_short_version_takes_minutes_but_the_same_hours() {
        let (from, to) = ports();
        let route = Route::new(from, to);
        let whole = Voyage::hours(&route);
        let mut voyage = Voyage::new(route, Pace::Short);
        let dt = 1.0 / 60.0;
        let mut before = voyage.frame();
        let (mut hours, mut seconds) = (0.0, 0.0);
        let mut cuts = 0;
        while !voyage.is_over() {
            let black = voyage.dark() > 0.95;
            hours += voyage.advance(dt);
            seconds += dt;
            let now = voyage.frame();
            if now.at.plane().distance(before.at.plane()) > 2.0 {
                cuts += 1;
                assert!(black && voyage.dark() > 0.95, "cut in sight at {seconds}");
            }
            before = now;
        }
        assert!((3.0..5.0).contains(&(seconds / 60.0)), "{seconds}");
        assert_eq!(cuts, FILMS.len() + 1);
        assert!((hours - whole).abs() < 1e-6);
        // Both halves are seen, and the change between planes hides in a cut.
        const { assert!(FILMS[0] < 0.4 && FILMS[1] > 0.5) };
    }

    #[test]
    fn skipping_ends_near_the_other_port() {
        let (from, to) = ports();
        for pace in [Pace::Short, Pace::Real] {
            let route = Route::new(from, to);
            let whole = Voyage::hours(&route);
            let mut voyage = Voyage::new(route, pace);
            let mut hours = voyage.advance(30.0);
            voyage.skip();
            hours += voyage.advance(2.0);
            assert!(voyage.share() > 0.9 && !voyage.is_over());
            hours += voyage.advance(TAIL);
            assert!(voyage.is_over() && (hours - whole).abs() < 1e-6);
        }
    }
}
