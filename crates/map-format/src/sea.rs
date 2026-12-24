//! The course of a ferry from one berth to another.

use crate::Port;
use glam::DVec2;

/// Ship's middle at the berth, in front of the quay.
pub const BERTH: f64 = 72.0;
/// Straight out of the port and straight in, where nothing is in the way.
const OUT: f64 = 500.0;
const IN: f64 = 900.0;
/// In a port with a channel the first bend is around a point this far out, and
/// the ship has come free of the quay before it turns.
const FIRST_BEND: f64 = 300.0;
const FREE: f64 = 110.0;
/// Widest bend.
const RADIUS: f64 = 3000.0;
/// Length of the pieces a bend is made of.
const PIECE: f64 = 10.0;

/// A quay as seen from the water.
#[derive(Clone, Debug)]
pub struct Quay {
    /// Middle of the quay edge.
    pub at: DVec2,
    /// Out to sea.
    pub ahead: DVec2,
    /// Points the ship passes on its way to the open sea.
    pub channel: Vec<DVec2>,
}

impl From<&Port> for Quay {
    fn from(port: &Port) -> Self {
        let turn = port.heading_deg.to_radians();
        Self {
            at: DVec2::new(port.east, port.north),
            ahead: DVec2::new(turn.sin(), turn.cos()),
            channel: port.channel.iter().map(|&p| p.into()).collect(),
        }
    }
}

impl Quay {
    fn berth(&self) -> DVec2 {
        self.at + self.ahead * BERTH
    }

    /// The same quay in other coordinates that keep directions.
    pub fn mapped(&self, to: impl Fn(DVec2) -> DVec2) -> Self {
        let at = to(self.at);
        Self {
            at,
            ahead: (to(self.at + self.ahead * 100.0) - at).normalize(),
            channel: self.channel.iter().map(|&p| to(p)).collect(),
        }
    }

    fn corners(&self) -> impl DoubleEndedIterator<Item = DVec2> + '_ {
        let berth = self.berth();
        [berth, berth + self.ahead * FIRST_BEND]
            .into_iter()
            .chain(self.channel.iter().copied())
    }
}

/// Points from berth to berth, so near to each other that the way looks round.
pub fn ferry_course(from: &Quay, to: &Quay) -> Vec<DVec2> {
    if from.channel.is_empty() && to.channel.is_empty() {
        return sweep(from, to);
    }
    let corners: Vec<DVec2> = from.corners().chain(to.corners().rev()).collect();
    let last = corners.len() - 1;
    let mut out = vec![corners[0]];
    for i in 1..last {
        let (a, corner, b) = (corners[i - 1], corners[i], corners[i + 1]);
        let (before, after) = (corner - a, b - corner);
        let (u, v) = (before.normalize(), after.normalize());
        let turn = u.angle_to(v);
        // Neighbouring bends share the straight between them.
        let room = |length: f64, at_quay: bool| {
            if at_quay { length - FREE } else { length / 2.0 }
        };
        let room = room(before.length(), i == 1).min(room(after.length(), i + 1 == last));
        let half = (turn.abs() / 2.0).tan();
        if half < 1e-6 {
            out.push(corner);
            continue;
        }
        let radius = (room / half).min(RADIUS);
        let start = corner - u * (radius * half);
        let centre = start + u.perp() * (radius * turn.signum());
        let pieces = (radius * turn.abs() / PIECE).ceil().max(1.0) as usize;
        for k in 0..=pieces {
            let way = DVec2::from_angle(turn * k as f64 / pieces as f64);
            out.push(centre + way.rotate(start - centre));
        }
    }
    out.push(corners[last]);
    out
}

/// One wide sweep over open water.
fn sweep(from: &Quay, to: &Quay) -> Vec<DVec2> {
    let (start, end) = (from.berth(), to.berth());
    let a = start + from.ahead * OUT;
    let d = end + to.ahead * IN;
    let reach = (a.distance(d) * 0.3).min(3500.0);
    let (b, c) = (a + from.ahead * reach, d + to.ahead * reach);
    let mut out = vec![start];
    for i in 0..=400 {
        let t = f64::from(i) / 400.0;
        let u = 1.0 - t;
        out.push(a * (u * u * u) + b * (3.0 * u * u * t) + c * (3.0 * u * t * t) + d * (t * t * t));
    }
    out.push(end);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_channel_leads_around_and_bends_are_wide() {
        let quay = |x: f64, y: f64, degrees: f64, channel: &[[f64; 2]]| Quay {
            at: DVec2::new(x, y),
            ahead: DVec2::from_angle(degrees.to_radians()),
            channel: channel.iter().map(|&p| p.into()).collect(),
        };
        // Looks away from where it has to go.
        let from = quay(0.0, 0.0, 180.0, &[[-300.0, -900.0], [2500.0, -900.0]]);
        let to = quay(20_000.0, 0.0, 150.0, &[]);
        for (a, b) in [(&from, &to), (&to, &from)] {
            let course = ferry_course(a, b);
            assert_eq!(course[0], a.berth());
            assert_eq!(course[course.len() - 1], b.berth());
            // Clear of the quay on both sides before it turns.
            let away = |q: &Quay, p: &DVec2| (*p - q.berth()).perp_dot(q.ahead).abs();
            let near = |q: &Quay, p: &DVec2| p.distance(q.berth()) < FREE - 1.0;
            for q in [a, b] {
                assert!(course.iter().all(|p| !near(q, p) || away(q, p) < 1e-6));
            }
            for w in course.windows(3) {
                let (u, v) = (w[1] - w[0], w[2] - w[1]);
                if u.length() > 1.0 && v.length() > 1.0 {
                    let radius = u.length().min(v.length()) / u.angle_to(v).abs().max(1e-12);
                    // The 190 m before the first corner have room for 175 m.
                    assert!(radius > 170.0, "{radius}");
                }
            }
            // Passes south of the origin.
            assert!(course.iter().any(|p| p.y < -850.0));
        }
    }
}
