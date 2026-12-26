//! What traffic lights show. The game that draws them and the traffic that
//! obeys them both ask here, so they always agree.

use crate::SignalPlan;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Light {
    Red,
    Yellow,
    Green,
}

impl SignalPlan {
    /// Seconds until the phases start again.
    pub fn cycle(&self) -> f64 {
        let changes = f64::from(self.yellow_s) + f64::from(self.clear_s);
        let greens = self.phases.iter().map(|p| f64::from(p.green_s) + changes);
        greens.sum()
    }

    /// What a group sees at a time on the simulation clock: seconds since any
    /// fixed moment, the same one for everybody who asks.
    pub fn light(&self, group: u8, seconds: f64) -> Light {
        self.light_and_rest(group, seconds).0
    }

    /// Seconds until the light of a group changes: what a countdown shows.
    /// Infinite for a light that never does.
    pub fn seconds_left(&self, group: u8, seconds: f64) -> f64 {
        self.light_and_rest(group, seconds).1
    }

    fn light_and_rest(&self, group: u8, seconds: f64) -> (Light, f64) {
        let cycle = self.cycle();
        if cycle <= 0.0 {
            return (Light::Red, f64::INFINITY);
        }
        let green_in = |phase: usize| {
            let groups = self.phases[phase % self.phases.len()].groups;
            groups.checked_shr(u32::from(group)).unwrap_or(0) & 1 != 0
        };
        // What this group sees, step by step through one cycle.
        let steps = || {
            self.phases.iter().enumerate().flat_map(|(i, phase)| {
                let [green, yellow, clear] =
                    [phase.green_s, self.yellow_s, self.clear_s].map(f64::from);
                // A group with green in the next phase too simply keeps it.
                let lights = match (green_in(i), green_in(i + 1)) {
                    (false, _) => [Light::Red; 3],
                    (true, false) => [Light::Green, Light::Yellow, Light::Red],
                    (true, true) => [Light::Green; 3],
                };
                [(lights[0], green), (lights[1], yellow), (lights[2], clear)]
            })
        };
        // Rounding may turn a tiny negative time into a whole cycle.
        let time = (seconds + f64::from(self.offset_s)).rem_euclid(cycle) % cycle;
        let mut now: Option<Light> = None;
        let mut end = 0.0;
        for (light, length) in steps().chain(steps()) {
            match now {
                Some(shown) if shown != light && length > 0.0 => return (shown, end - time),
                None if end + length > time => now = Some(light),
                _ => {}
            }
            end += length;
        }
        (now.unwrap_or(Light::Red), f64::INFINITY)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{QPoint, SignalPhase};

    fn plan(phases: &[(u8, u8)], offset_s: u8) -> SignalPlan {
        SignalPlan {
            junction: 0,
            middle: QPoint::default(),
            offset_s,
            yellow_s: 3,
            clear_s: 2,
            phases: phases
                .iter()
                .map(|&(groups, green_s)| SignalPhase { groups, green_s })
                .collect(),
            heads: Vec::new(),
        }
    }

    #[test]
    fn a_group_goes_from_green_over_yellow_to_red() {
        let p = plan(&[(0b01, 20), (0b10, 10)], 0);
        assert_eq!(p.cycle(), 40.0);
        for (time, light, left) in [
            (0.0, Light::Green, 20.0),
            (19.5, Light::Green, 0.5),
            (20.0, Light::Yellow, 3.0),
            (23.0, Light::Red, 17.0),
            (39.0, Light::Red, 1.0),
            (40.0, Light::Green, 20.0),
            (-1.0, Light::Red, 1.0),
        ] {
            assert_eq!(p.light(0, time), light, "at {time}");
            assert_eq!(p.seconds_left(0, time), left, "at {time}");
        }
        assert_eq!(p.light(1, 24.9), Light::Red);
        assert_eq!(p.seconds_left(1, 24.0), 1.0);
        assert_eq!(p.light(1, 25.0), Light::Green);
        // Red lasts over the end of the cycle.
        assert_eq!(p.seconds_left(1, 38.0), 27.0);
    }

    #[test]
    fn everything_is_red_between_two_phases() {
        let p = plan(&[(0b001, 20), (0b010, 10), (0b100, 15)], 7);
        for tenth in 0..1200 {
            let time = f64::from(tenth) / 10.0;
            let lights = [0, 1, 2].map(|g| p.light(g, time));
            let moving = lights.iter().filter(|&&l| l != Light::Red).count();
            assert!(moving <= 1, "{lights:?} at {time}");
            // The time left leads exactly to the next change.
            for g in 0..3 {
                let left = p.seconds_left(g, time);
                assert_eq!(p.light(g, time + left * 0.999), p.light(g, time));
                assert_ne!(p.light(g, time + left + 1e-6), p.light(g, time));
            }
        }
    }

    #[test]
    fn the_offset_moves_the_whole_plan() {
        let (a, b) = (plan(&[(1, 20), (2, 10)], 0), plan(&[(1, 20), (2, 10)], 13));
        for time in 0..80 {
            let time = f64::from(time);
            assert_eq!(a.light(0, time + 13.0), b.light(0, time));
        }
    }

    #[test]
    fn green_in_two_phases_running_is_not_interrupted() {
        let p = plan(&[(0b11, 20), (0b01, 10), (0b100, 10)], 0);
        assert_eq!(p.light(0, 21.0), Light::Green);
        assert_eq!(p.seconds_left(0, 0.0), 35.0);
        assert_eq!(p.light(1, 21.0), Light::Yellow);
    }

    #[test]
    fn a_group_without_a_phase_stays_red() {
        let p = plan(&[(0b01, 20)], 0);
        assert_eq!(p.light(5, 3.0), Light::Red);
        assert_eq!(p.light(200, 3.0), Light::Red);
        assert!(p.seconds_left(5, 3.0).is_infinite());
        assert_eq!(plan(&[], 0).light(0, 3.0), Light::Red);
    }
}
