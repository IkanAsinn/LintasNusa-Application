//! Hands on a turning steering wheel, without the engine.
//!
//! Angles are around the wheel in radians, counterclockwise as the driver sees
//! it. A hand turns with the rim until its arm has gone far enough, then lets
//! go and takes hold again further back. One hand always holds on.

use glam::{Mat3, Quat, Vec3};
use std::f32::consts::{PI, TAU};

/// Seconds a hand needs to take hold somewhere else.
const MOVE: f32 = 0.34;
/// A hand far from home goes back after this many seconds of a still wheel.
const PATIENCE: f32 = 0.7;
/// How far from home a resting hand may stay, radians.
const HOME: f32 = 0.30;
/// A wheel slower than this is still, radians per second.
const STILL: f32 = 0.25;

/// Where one hand is, from where it rests while driving straight.
#[derive(Clone, Copy, Debug, Default)]
pub struct Hand {
    pub angle: f32,
    /// 0 with the hand on the rim, 1 halfway through a move.
    pub lift: f32,
    /// Start and end of the move, and the seconds since it began.
    moving: Option<(f32, f32, f32)>,
}

/// Both hands, left first.
#[derive(Clone, Debug)]
pub struct Hands {
    pub hands: [Hand; 2],
    /// Lowest and highest angle each arm follows to.
    reach: [[f32; 2]; 2],
    wheel: f32,
    still: f32,
}

impl Hands {
    pub fn new(reach: [[f32; 2]; 2]) -> Self {
        Self {
            hands: [Hand::default(); 2],
            reach,
            wheel: 0.0,
            still: 0.0,
        }
    }

    /// `wheel` is the angle of the steering wheel.
    pub fn follow(&mut self, wheel: f32, dt: f32) {
        // The angle may arrive wrapped to one turn.
        let turned = (wheel - self.wheel + PI).rem_euclid(TAU) - PI;
        self.wheel = wheel;
        let quiet = turned.abs() <= STILL * dt;
        self.still = if quiet { self.still + dt } else { 0.0 };
        for i in 0..2 {
            let [low, high] = self.reach[i];
            let other_holds = self.hands[1 - i].moving.is_none();
            let hand = &mut self.hands[i];
            if let Some((from, to, since)) = hand.moving {
                let since = since + dt;
                let share = (since / MOVE).min(1.0);
                hand.angle = from + (to - from) * share * share * (3.0 - 2.0 * share);
                hand.lift = (share * PI).sin().max(0.0);
                hand.moving = (share < 1.0).then_some((from, to, since));
                continue;
            }
            let wanted = hand.angle + turned;
            // Past its reach the rim slides through the hand.
            hand.angle = wanted.clamp(low, high);
            let to = if wanted <= low && turned < 0.0 {
                high * 0.8
            } else if wanted >= high && turned > 0.0 {
                low * 0.8
            } else if self.still > PATIENCE && hand.angle.abs() > HOME {
                0.0
            } else {
                continue;
            };
            if other_holds {
                hand.moving = Some((hand.angle, to, 0.0));
            }
        }
    }
}

/// Joints of an arm while its hand rests on the wheel.
#[derive(Clone, Copy, Debug)]
pub struct Arm {
    pub shoulder: Vec3,
    pub elbow: Vec3,
    pub wrist: Vec3,
}

/// Turns from the resting arm, and where the joints end up.
#[derive(Clone, Copy, Debug)]
pub struct Bent {
    pub upper: Quat,
    pub lower: Quat,
    /// Turn of the hand around the lower arm, which the lower arm shares.
    pub twist: Quat,
    pub elbow: Vec3,
    pub wrist: Vec3,
}

impl Arm {
    /// Brings the wrist to `goal` with the hand turned by `hand`. The elbow
    /// swings by `swing` radians around the line from shoulder to wrist.
    pub fn reach(&self, goal: Vec3, hand: Quat, swing: f32) -> Bent {
        let (long, short) = (
            self.shoulder.distance(self.elbow),
            self.elbow.distance(self.wrist),
        );
        let way = goal - self.shoulder;
        let far = way.length().min((long + short) * 0.998);
        let way = way.normalize();
        let rest_way = (self.wrist - self.shoulder).normalize();
        let bow = (self.elbow - self.shoulder).reject_from_normalized(rest_way);
        // The elbow hangs where it hung, as far as the new line allows.
        let hung = bow.reject_from_normalized(way).normalize();
        let side = Quat::from_axis_angle(way, swing) * hung;
        let along = (far * far + long * long - short * short) / (2.0 * far);
        let elbow =
            self.shoulder + way * along + side * (long * long - along * along).max(0.0).sqrt();
        let wrist = self.shoulder + way * far;
        let upper = aim(
            (self.elbow - self.shoulder, bow),
            (elbow - self.shoulder, side),
        );
        let lower = aim((self.wrist - self.elbow, bow), (wrist - elbow, side));
        let line = (wrist - elbow).normalize();
        let spin = hand * lower.inverse();
        let around = 2.0 * Vec3::new(spin.x, spin.y, spin.z).dot(line).atan2(spin.w);
        let around = (around + PI).rem_euclid(TAU) - PI;
        Bent {
            upper,
            lower,
            twist: Quat::from_axis_angle(line, around),
            elbow,
            wrist,
        }
    }
}

/// The turn that brings one direction and a side of it to another pair.
fn aim(from: (Vec3, Vec3), to: (Vec3, Vec3)) -> Quat {
    let frame = |(way, side): (Vec3, Vec3)| {
        let way = way.normalize();
        let side = side.reject_from_normalized(way).normalize();
        Mat3::from_cols(way, side, way.cross(side))
    };
    Quat::from_mat3(&(frame(to) * frame(from).transpose())).normalize()
}

#[cfg(test)]
mod tests {
    use super::*;

    const REACH: [[f32; 2]; 2] = [[-1.4, 0.61], [-1.4, 0.61]];
    const DT: f32 = 1.0 / 60.0;

    /// Turns the wheel at a speed and checks every step.
    fn drive(hands: &mut Hands, from: f32, to: f32, speed: f32) -> usize {
        let steps = ((to - from).abs() / speed / DT).ceil().max(1.0) as usize;
        let mut moves = 0;
        for n in 1..=steps {
            let before = hands.hands;
            hands.follow(from + (to - from) * n as f32 / steps as f32, DT);
            assert!(
                hands.hands.iter().any(|h| h.moving.is_none()),
                "a hand holds"
            );
            for (i, (a, b)) in before.iter().zip(&hands.hands).enumerate() {
                assert!(b.angle >= REACH[i][0] && b.angle <= REACH[i][1]);
                let most = (speed * DT).max(3.0 * 1.5 * DT / MOVE) + 1e-4;
                assert!((a.angle - b.angle).abs() <= most, "no jump");
                moves += usize::from(a.moving.is_none() && b.moving.is_some());
            }
        }
        moves
    }

    #[test]
    fn small_turns_keep_both_hands_on_the_rim() {
        let mut hands = Hands::new(REACH);
        assert_eq!(drive(&mut hands, 0.0, 0.5, 1.0), 0);
        for hand in hands.hands {
            assert!((hand.angle - 0.5).abs() < 1e-4);
            assert_eq!(hand.lift, 0.0);
        }
        assert_eq!(drive(&mut hands, 0.5, 0.0, 1.0), 0);
        assert!(hands.hands.iter().all(|h| h.angle.abs() < 1e-4));
    }

    #[test]
    fn a_full_turn_passes_the_wheel_from_hand_to_hand() {
        for way in [-1.0, 1.0] {
            // The fastest takes 0.4 seconds: time for one move, and the rim
            // slides through the hand that holds.
            for (speed, least) in [(2.0, 2), (6.0, 2), (20.0, 1)] {
                let mut hands = Hands::new(REACH);
                assert!(drive(&mut hands, 0.0, way * 7.5, speed) >= least);
                drive(&mut hands, way * 7.5, 0.0, speed);
            }
        }
    }

    #[test]
    fn hands_go_home_when_the_wheel_is_still() {
        let mut hands = Hands::new(REACH);
        drive(&mut hands, 0.0, 4.0, 5.0);
        for _ in 0..240 {
            hands.follow(4.0, DT);
        }
        assert!(
            hands
                .hands
                .iter()
                .all(|h| h.angle.abs() <= HOME && h.lift < 1e-3)
        );
    }

    #[test]
    fn a_wrapped_angle_is_no_jump() {
        let mut hands = Hands::new(REACH);
        hands.follow(0.1, DT);
        hands.follow(0.1 - TAU, DT);
        assert!((hands.hands[0].angle - 0.1).abs() < 1e-4);
    }

    fn arm() -> Arm {
        Arm {
            shoulder: Vec3::new(-0.18, 0.45, 0.0),
            elbow: Vec3::new(-0.10, 0.24, -0.18),
            wrist: Vec3::new(-0.16, 0.20, -0.42),
        }
    }

    #[test]
    fn a_resting_arm_does_not_turn() {
        let bent = arm().reach(arm().wrist, Quat::IDENTITY, 0.0);
        for q in [bent.upper, bent.lower, bent.twist] {
            assert!(q.angle_between(Quat::IDENTITY) < 2e-3);
        }
    }

    #[test]
    fn bones_keep_their_length_and_meet() {
        let arm = arm();
        for n in 0..24 {
            let turn = Quat::from_rotation_z(n as f32 * 0.1 - 1.2);
            let goal = turn * (arm.wrist - Vec3::Y * 0.3) + Vec3::Y * 0.3;
            let bent = arm.reach(goal, turn, 0.2);
            let elbow = arm.shoulder + bent.upper * (arm.elbow - arm.shoulder);
            let wrist = elbow + bent.lower * (arm.wrist - arm.elbow);
            assert!(elbow.distance(bent.elbow) < 1e-4);
            assert!(wrist.distance(bent.wrist) < 1e-4);
        }
    }
}
