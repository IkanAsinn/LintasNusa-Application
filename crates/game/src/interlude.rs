//! Stretches of time that play by themselves: sleeping in the car, and things
//! done at a stop.

use crate::stops::Activity;
use geo::WorldPos;
use glam::DVec2;

const FADE: f32 = 1.1;

/// Where the camera is and where it looks. Angles in radians, `yaw` clockwise
/// from north.
#[derive(Clone, Copy, Debug)]
pub struct Shot {
    pub eye: WorldPos,
    pub yaw: f32,
    pub pitch: f32,
    pub fov: f32,
}

pub enum Interlude {
    Sleep(Sleep),
    Activity {
        what: Activity,
        /// Feet, and the way to look.
        at: WorldPos,
        yaw: f32,
        time: f32,
    },
}

/// A night, or a nap, seen from high above the car.
pub struct Sleep {
    /// When it began, in days and hours.
    pub day: u32,
    from: f64,
    hours: f64,
    seconds: f32,
    time: f32,
    car: WorldPos,
    ground: f64,
    /// Direction the picture ends in.
    towards: f32,
}

/// Height of the camera above the car.
const ABOVE: f64 = 46.0;

impl Sleep {
    pub fn new(
        (day, from): (u32, f64),
        hours: f64,
        car: WorldPos,
        ground: f64,
        height: impl Fn(DVec2) -> Option<f64>,
    ) -> Self {
        // Ends near the morning or the evening sun, where the land is open.
        let wake = (from + hours).rem_euclid(24.0);
        let sun = if wake < 12.0 { 90.0 } else { 270.0 };
        let eye = ground + ABOVE;
        let skyline = |bearing: f64| {
            let (sin, cos) = bearing.to_radians().sin_cos();
            [300.0, 600.0, 1000.0, 1500.0]
                .into_iter()
                .filter_map(|d| {
                    let h = height(car.plane() + DVec2::new(sin, cos) * d)?;
                    Some((h - eye) / d)
                })
                .fold(-0.1, f64::max)
        };
        let towards = [-20.0, 20.0, -40.0, 40.0, -60.0, 60.0]
            .into_iter()
            .map(|aside: f64| (skyline(sun + aside) + 0.0008 * aside.abs(), sun + aside))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map_or(sun, |best| best.1)
            .to_radians() as f32;
        Self {
            day,
            from,
            hours,
            seconds: (9.0 + 1.3 * hours as f32).clamp(11.0, 22.0),
            time: 0.0,
            car,
            ground,
            towards,
        }
    }

    /// From 0 when the picture appears to 1 when it goes.
    fn share(&self) -> f32 {
        ((self.time - FADE) / (self.seconds - 2.0 * FADE)).clamp(0.0, 1.0)
    }

    /// Time gathers pace and slows down again. Never reaches past the end.
    pub fn hour(&self) -> f64 {
        let t = f64::from(self.share());
        // Even speed in the middle four fifths.
        let r = 0.2;
        let v = 1.0 / (1.0 - r);
        let eased = if t < r {
            v * t * t / (2.0 * r)
        } else if t > 1.0 - r {
            1.0 - v * (1.0 - t).powi(2) / (2.0 * r)
        } else {
            v * (t - r / 2.0)
        };
        self.from + self.hours * eased
    }

    /// How fast clouds race, compared to a calm day.
    pub fn rush(&self) -> f64 {
        let t = self.share();
        let edge = (t.min(1.0 - t) / 0.2).clamp(0.0, 1.0);
        1.0 + 34.0 * f64::from(edge)
    }

    pub fn shot(&self) -> Shot {
        let t = self.share();
        let t = t * t * (3.0 - 2.0 * t);
        let yaw = self.towards - 0.62 * (1.0 - t);
        let back = DVec2::new(f64::from(yaw.sin()), f64::from(yaw.cos())) * -70.0;
        let p = self.car.plane() + back;
        Shot {
            eye: WorldPos::new(p.x, p.y, self.ground + ABOVE + 10.0 * f64::from(t)),
            yaw,
            pitch: 0.075,
            fov: 66.0,
        }
    }

    /// Starts in the middle, for screenshots.
    pub fn at(mut self, share: f32) -> Self {
        self.time = self.seconds * share;
        self
    }

    /// Jumps to the last moments.
    pub fn skip(&mut self) {
        self.time = self.time.max(self.seconds - FADE);
    }
}

impl Interlude {
    /// Advances by a frame. True when it is over.
    pub fn advance(&mut self, dt: f32) -> bool {
        match self {
            Self::Sleep(s) => {
                s.time += dt;
                s.time >= s.seconds
            }
            Self::Activity { what, time, .. } => {
                *time += dt;
                *time >= what.duration().0
            }
        }
    }

    /// Black over the picture, from 0 to 1.
    pub fn dark(&self) -> f32 {
        let (time, seconds, hidden) = match self {
            // Black falls over the cabin first, then the view from above opens.
            Self::Sleep(s) => (s.time - FADE * 0.5, s.seconds - FADE * 0.5, false),
            Self::Activity { what, time, .. } => (*time, what.duration().0, what.is_hidden()),
        };
        if hidden {
            return (time.min(seconds - time) / 0.5).clamp(0.0, 1.0);
        }
        let half = FADE * 0.5;
        let start = 1.0 - time.abs() / half;
        let end = 1.0 - (seconds - time).abs() / half;
        start.max(end).clamp(0.0, 1.0)
    }

    /// Nothing while the start still shows the usual view.
    pub fn shot(&self) -> Option<Shot> {
        match self {
            Self::Sleep(s) => (s.time > FADE * 0.5).then(|| s.shot()),
            Self::Activity {
                what,
                at,
                yaw,
                time,
            } => {
                let t = time / what.duration().0;
                let [from, to] = what.eyes();
                // Down once in the middle.
                let down = ((t - 0.45) / 0.15).clamp(0.0, 1.0);
                let down = down * down * (3.0 - 2.0 * down);
                let height = from + (to - from) * down;
                Some(Shot {
                    eye: WorldPos::new(at.east, at.north, at.up + f64::from(height)),
                    yaw: *yaw,
                    pitch: match what {
                        Activity::Pray(_) => -0.30,
                        Activity::Wudu | Activity::WashHands => -0.55,
                        _ => -0.04,
                    },
                    fov: 66.0,
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_night_runs_smoothly_from_evening_to_the_chosen_hour() {
        let mut night =
            Interlude::Sleep(Sleep::new((1, 21.0), 8.5, WorldPos::default(), 0.0, |_| {
                None
            }));
        let mut before = 21.0;
        let mut fastest = 0.0f64;
        let mut seconds = 0.0;
        loop {
            let over = night.advance(1.0 / 60.0);
            let Interlude::Sleep(s) = &night else {
                unreachable!()
            };
            assert!(s.hour() >= before);
            fastest = fastest.max(s.hour() - before);
            before = s.hour();
            seconds += 1.0 / 60.0;
            if over {
                break;
            }
        }
        assert!((before - 29.5).abs() < 1e-9);
        assert!((10.0..25.0).contains(&seconds));
        // Never a jump: less than three minutes of the night per frame.
        assert!(fastest < 0.05, "{fastest}");
    }

    #[test]
    fn pictures_change_only_behind_black() {
        let mut night =
            Interlude::Sleep(Sleep::new((1, 21.0), 8.5, WorldPos::default(), 0.0, |_| {
                None
            }));
        let mut shown = false;
        while !night.advance(1.0 / 120.0) {
            if night.shot().is_some() != shown {
                shown = true;
                assert!(night.dark() > 0.95, "{}", night.dark());
            }
        }
        assert!(shown && night.dark() > 0.95);
    }
}
