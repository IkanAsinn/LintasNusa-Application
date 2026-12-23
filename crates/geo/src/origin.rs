use crate::{CHUNK_SIZE, WorldPos};
use glam::{DVec2, Vec3};

/// Distance from the local origin at which the world is shifted.
pub const ORIGIN_SHIFT_DISTANCE: f64 = 2000.0;

/// Keeps engine coordinates small on a map that is a thousand kilometres long.
///
/// Origins are snapped to the chunk grid. Every shift is therefore a multiple
/// of 512 m, which `f32` subtracts without rounding.
#[derive(Clone, Copy, Debug)]
pub struct FloatingOrigin {
    origin: DVec2,
    distance: f64,
}

impl FloatingOrigin {
    pub fn new(near: WorldPos, distance: f64) -> Self {
        Self {
            origin: snap(near.plane()),
            distance,
        }
    }

    pub fn origin(&self) -> DVec2 {
        self.origin
    }

    /// Moves the origin when `focus` is too far from it. Returns the vector to
    /// **add** to every engine-space position, or `None` if nothing changed.
    pub fn update(&mut self, focus: WorldPos) -> Option<Vec3> {
        if focus.plane().distance(self.origin) <= self.distance {
            return None;
        }
        let new = snap(focus.plane());
        let moved = new - self.origin;
        if moved == DVec2::ZERO {
            return None;
        }
        self.origin = new;
        Some(Vec3::new(-moved.x as f32, 0.0, moved.y as f32))
    }
}

fn snap(p: DVec2) -> DVec2 {
    (p / CHUNK_SIZE).round() * CHUNK_SIZE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_put_within_the_threshold() {
        let mut o = FloatingOrigin::new(WorldPos::new(100.0, 100.0, 0.0), 2000.0);
        assert_eq!(o.origin(), DVec2::ZERO);
        assert_eq!(o.update(WorldPos::new(1999.0, 0.0, 0.0)), None);
    }

    #[test]
    fn shift_is_exact_in_f32() {
        // Far corner of Sumatra, where f32 world coordinates would step by 6 cm.
        let start = WorldPos::new(-756_321.0, 612_345.0, 12.0);
        let mut o = FloatingOrigin::new(start, 2000.0);
        let mut p = start;
        let mut shifts = 0;
        for step in 0..20_000 {
            p.east += 0.731;
            p.north -= 0.417;
            let before = p.to_local(o.origin());
            if let Some(shift) = o.update(p) {
                shifts += 1;
                assert_eq!(before + shift, {
                    // The same f32 position, expressed around the new origin.
                    let world = WorldPos::from_local(before, o.origin() - moved(shift));
                    world.to_local(o.origin())
                });
                assert!((before + shift).distance(p.to_local(o.origin())) < 2e-4);
            }
            assert!(p.to_local(o.origin()).length() < 2100.0, "step {step}");
        }
        assert!(shifts > 5);
    }

    fn moved(shift: Vec3) -> DVec2 {
        DVec2::new(-f64::from(shift.x), f64::from(shift.z))
    }

    #[test]
    fn local_axes_follow_the_engine_convention() {
        let o = DVec2::new(1000.0, 2000.0);
        assert_eq!(
            WorldPos::new(1003.0, 2005.0, 7.0).to_local(o),
            Vec3::new(3.0, 7.0, -5.0)
        );
    }
}
