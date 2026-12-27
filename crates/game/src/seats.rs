//! Seats the extras of the garage on a car. They are modelled on the Raizan,
//! and follow the roof, the boot and the chin of the car they are on.

use crate::vehicles::{Extras, Fit};
use glam::Vec3;
use serde::Deserialize;

/// Written by `seats` in `tools/assets/make_car.py`, in metres.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seats {
    /// Where the first row of `top` is along z.
    pub top_from: f32,
    /// Height of the car every 0.1 m along z, at 0, 0.2, 0.4 and 0.6 m from its
    /// middle, on a car as wide as the Raizan.
    pub top: Vec<[f32; 4]>,
    /// How far the chin bends back from the nose, every 0.14 m from the middle.
    pub chin: [f32; 7],
    pub chin_low: f32,
    /// Width of the chin compared with the lip.
    pub chin_wide: f32,
    /// How far a load on the roof moves back, and its length compared with the
    /// box of the Raizan.
    pub load: [f32; 2],
    /// How far the body reaches behind the pipes, for tall ones that lean back.
    pub rear: f32,
    /// Where twin pipes leave the bumper on the right.
    pub pipe: Vec3,
    /// The car's own pipes: x, y, z of the end and the radius.
    pub stock: Vec<[f32; 4]>,
}

/// Between the values of a list, and the last ones outside it.
fn between(count: usize, at: f32) -> (usize, usize, f32) {
    let at = at.clamp(0.0, (count - 1) as f32);
    let i = (at as usize).min(count - 2);
    (i, i + 1, at - i as f32)
}

impl Seats {
    fn top(&self, x: f32, z: f32) -> f32 {
        let (a, b, t) = between(self.top.len(), (z - self.top_from) / 0.1);
        let (i, j, s) = between(4, x.abs() / 0.2);
        let row = |r: &[f32; 4]| r[i] + (r[j] - r[i]) * s;
        row(&self.top[a]) * (1.0 - t) + row(&self.top[b]) * t
    }

    fn chin(&self, x: f32) -> f32 {
        let (i, j, t) = between(7, x.abs() / 0.14);
        self.chin[i] + (self.chin[j] - self.chin[i]) * t
    }
}

/// Middle, half the length, and underside of what is held of the box.
const BOX: (f32, f32) = (0.72, 0.88);

/// Where an extra is mounted.
fn mount(extras: &Extras, name: &str) -> Vec3 {
    match name {
        n if n.starts_with("Wing") => extras.wing,
        n if n.starts_with("Pipes") => extras.tail,
        n if n.starts_with("Bumper") => extras.nose,
        "OrnamentHorns" => extras.bonnet,
        _ => extras.roof,
    }
}

/// Middle and half the length of a load on the roof.
fn load(fit: &Fit) -> (f32, f32) {
    let [back, long] = fit.seats.load;
    (fit.extras.roof.z + 0.32 + back, BOX.1 * long)
}

/// Whether a point is of the car's own pipes, which others replace.
pub fn is_stock_pipe(v: Vec3, car: &Fit) -> bool {
    car.seats.stock.iter().any(|&[x, y, z, r]| {
        let near = r + 0.008;
        (v.x - x).hypot(v.y - y) < near && (-0.16..0.08).contains(&(v.z - z))
    })
}

/// Where a point of an extra on the Raizan (`home`) lies on another car.
pub fn seat(name: &str, v: Vec3, home: &Fit, car: &Fit) -> Vec3 {
    if name == "OrnamentKey" {
        // Modelled about its shaft, and turned by the game.
        return v;
    }
    let (from, to) = (mount(&home.extras, name), mount(&car.extras, name));
    let wide = if name.starts_with("Ornament") {
        1.0
    } else {
        car.extras.wide
    };
    let mut p = Vec3::new(v.x * wide, v.y + to.y - from.y, v.z + to.z - from.z);
    // How much lower this car lies under its mount than the Raizan.
    let sink = |x: f32, z: f32, z_home: f32| {
        (car.seats.top(x, z) - to.y) - (home.seats.top(x, z_home) - from.y)
    };
    // Of a foot between the roof and what it holds: 1 where it stands.
    let foot = |top: f32, low: f32| ((top - v.y) / (top - low)).max(0.0);
    match name {
        "WingLip" => p.y += sink(v.x, to.z - 0.04, from.z - 0.04),
        "WingGt" | "WingHuge" if v.x.abs() < 0.6 => {
            p.y += foot(1.15, 1.03).min(1.2) * sink(v.x, to.z - 0.03, from.z - 0.03);
        }
        "RoofBox" | "RoofToa" => {
            let (middle, half) = load(car);
            p.z = middle + (v.z - BOX.0) * half / BOX.1;
            // On the highest point below it.
            let highest = (0..=8)
                .map(|i| car.seats.top(0.0, middle + half * (i as f32 / 4.0 - 1.0)))
                .fold(f32::MIN, f32::max);
            let lift = highest - to.y;
            p.y += lift;
            if v.x.abs() > 0.45 && v.x.abs() < 0.55 {
                p.y += foot(1.135, 1.05) * (sink(v.x, p.z, v.z) - lift);
            }
        }
        "RoofBar" | "RoofLamps" => {
            // Not over the windscreen.
            let (middle, half) = load(car);
            p.z += (middle - half - (to.z - 0.50)).max(0.0);
            let lift = sink(0.0, p.z, v.z);
            p.y += lift;
            if name == "RoofBar" && v.x.abs() > 0.5 {
                p.y += foot(1.13, 1.06) * (sink(v.x, p.z, v.z) - lift);
            }
        }
        "PipesTwin" => {
            let (from, to) = (home.seats.pipe, car.seats.pipe);
            p.x = (v.x.abs() + to.x - from.x).copysign(v.x);
            p.y = v.y + to.y - from.y;
            p.z = v.z + to.z - from.z;
        }
        "PipesTall" => {
            // Under the car they only grow longer.
            let along = ((v.z - 2.05) / 0.25).clamp(0.0, 1.0);
            p.z += along * (car.seats.rear - home.seats.rear);
        }
        "OrnamentEars" => p.y += sink(0.36, p.z, v.z),
        "BumperLip" => {
            p.x = v.x * car.seats.chin_wide / home.seats.chin_wide;
            p.y = v.y + car.seats.chin_low - home.seats.chin_low;
            // The fins sit on the flank.
            if v.y < -0.25 || v.x.abs() < 0.8 {
                p.z += car.seats.chin(v.x) - home.seats.chin(v.x);
            }
        }
        _ => {}
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicles::tests::cars;

    fn home() -> Fit {
        cars().find(|c| c.0 == "raizan").unwrap().2
    }

    #[test]
    fn extras_stay_as_they_are_on_the_car_they_are_made_for() {
        let home = home();
        for (name, v) in [
            ("WingLip", Vec3::new(0.5, 1.05, 1.95)),
            ("WingGt", Vec3::new(0.42, 1.02, 1.90)),
            ("WingHuge", Vec3::new(0.7, 1.36, 2.0)),
            ("RoofBox", Vec3::new(0.5, 1.05, 1.16)),
            ("RoofBar", Vec3::new(0.54, 1.07, -0.13)),
            ("BumperLip", Vec3::new(0.7, -0.34, -2.1)),
        ] {
            let moved = seat(name, v, &home, &home).distance(v);
            assert!(moved < 0.01, "{name} moves {moved} m");
        }
    }

    #[test]
    fn extras_touch_every_car() {
        let home = home();
        for (id, _, fit) in cars() {
            for x in [0.0, 0.2, 0.42, 0.58] {
                // As close as on the car it is made for.
                let gap = |car: &Fit| {
                    let p = seat("WingLip", Vec3::new(x, 1.055, 1.89), &home, car);
                    p.y - car.seats.top(x, car.extras.wing.z - 0.04)
                };
                let more = gap(&fit) - gap(&home);
                assert!(more.abs() < 0.01, "{id}: lip {more} m off at {x}");
            }
            for z in [0.28, 1.16] {
                let p = seat("RoofBox", Vec3::new(0.50, 1.05, z), &home, &fit);
                let gap = p.y - fit.seats.top(0.50, p.z);
                assert!((-0.02..0.0).contains(&gap), "{id}: foot {gap} m off");
            }
            let under = seat("RoofBox", Vec3::new(0.0, 1.155, 0.72), &home, &fit).y;
            let (middle, half) = load(&fit);
            for i in 0..=10 {
                let z = middle + half * (i as f32 / 5.0 - 1.0);
                assert!(
                    under > fit.seats.top(0.0, z) + 0.02,
                    "{id}: box in the roof"
                );
            }
        }
    }

    #[test]
    fn twin_pipes_leave_every_bumper_on_both_sides() {
        let home = home();
        for (id, _, fit) in cars() {
            let end = |x: f32| seat("PipesTwin", Vec3::new(x, -0.30, 2.33), &home, &fit);
            let (left, right) = (end(-0.54), end(0.54));
            assert!((left.x + right.x).abs() < 1e-6, "{id}");
            assert!(right.x < fit.size[0] / 2.0 - 0.1, "{id}: {right}");
            for &[x, y, z, _] in &fit.seats.stock {
                assert!(is_stock_pipe(Vec3::new(x, y, z), &fit), "{id}");
                if x > 0.0 {
                    assert!(right.z > z && (right.y - y).abs() < 0.01, "{id}: {right}");
                }
            }
        }
    }

    #[test]
    fn no_wing_is_wider_than_its_car() {
        let home = home();
        for (id, _, fit) in cars() {
            let tip = seat("WingHuge", Vec3::new(0.75, 1.3, 2.0), &home, &fit).x;
            assert!(tip < fit.size[0] / 2.0, "{id}: {tip} m");
        }
    }

    #[test]
    fn the_gt_wing_stays_below_the_roof_of_low_cars() {
        let home = home();
        let mut low = 0;
        for (id, _, fit) in cars() {
            // Those with a boot lid well below the roof.
            if fit.extras.roof.y - fit.extras.wing.y < 0.25 {
                continue;
            }
            low += 1;
            let top = seat("WingGt", Vec3::new(0.3, 1.25, 2.05), &home, &fit).y;
            assert!(top < fit.extras.roof.y, "{id}: {top} m");
        }
        assert!(low >= 2, "{low}");
    }
}
