//! Lightning: where and when it strikes, how it lights the land, and the
//! thunder that follows at the speed of sound.

use crate::convert::to_godot;
use geo::WorldPos;
use glam::{DVec2, Vec2, Vec3};
use godot::classes::base_material_3d::{Flags, ShadingMode};
use godot::classes::geometry_instance_3d::{GiMode, ShadowCastingSetting};
use godot::classes::light_3d::Param;
use godot::classes::mesh::{ArrayType, PrimitiveType};
use godot::classes::{ArrayMesh, DirectionalLight3D, MeshInstance3D, StandardMaterial3D};
use godot::prelude::*;

const SOUND_M_S: f32 = 343.0;
/// The clouds a bolt comes from.
const CLOUD_M: f32 = 1300.0;
/// Behind this a bolt is lost in the rain; only the clouds light up.
const SEEN_M: f32 = 3500.0;
/// Seconds between strikes, at least and at most. Two pulses in one strike
/// are as fast as it ever flickers.
const PAUSE: [f32; 2] = [6.0, 24.0];

/// Light of a strike, for the sky and the fog.
#[derive(Clone, Copy, Debug, Default)]
pub struct Flash {
    pub strength: f32,
    /// Towards the strike, in engine axes.
    pub from: Vec3,
}

/// Thunder on its way to the ear.
#[derive(Clone, Copy, Debug)]
struct Thunder {
    seconds: f32,
    distance: f32,
}

#[derive(Clone, Copy, Debug)]
struct Strike {
    at: WorldPos,
    distance: f32,
    age: f32,
    /// When the second pulse comes, and how bright it is.
    again: [f32; 2],
}

impl Strike {
    fn light(&self) -> f32 {
        let pulse = |t: f32| {
            if t < 0.0 {
                0.0
            } else {
                (t / 0.03).min(1.0) * (-(t - 0.03).max(0.0) / 0.11).exp()
            }
        };
        let [after, bright] = self.again;
        pulse(self.age).max(pulse(self.age - after) * bright)
    }
}

/// When and where, without anything to look at.
struct Clock {
    seed: u32,
    next: f32,
    strike: Option<Strike>,
    thunder: Vec<Thunder>,
}

impl Clock {
    fn new(seed: u32) -> Self {
        Self {
            seed,
            next: 4.0,
            strike: None,
            thunder: Vec::new(),
        }
    }

    fn share(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed >> 8) as f32 / (1u32 << 24) as f32
    }

    /// Returns a new strike, and thunder that has arrived: how far it came.
    fn step(&mut self, active: bool, eye: WorldPos, dt: f32) -> (bool, Option<f32>) {
        let mut arrived = None;
        self.thunder.retain_mut(|t| {
            t.seconds -= dt;
            if t.seconds <= 0.0 {
                arrived = Some(t.distance);
            }
            t.seconds > 0.0
        });
        if let Some(s) = &mut self.strike {
            s.age += dt;
            if s.age > 1.2 {
                self.strike = None;
            }
        }
        if !active {
            self.next = self.next.max(3.0);
            return (false, arrived);
        }
        self.next -= dt;
        if self.next > 0.0 {
            return (false, arrived);
        }
        let [least, most] = PAUSE;
        self.next = least + (most - least) * self.share().powi(2);
        // Most are far away, a few close enough to jump.
        let distance = 350.0 + 6500.0 * self.share().powf(1.3);
        let turn = f64::from(self.share()) * std::f64::consts::TAU;
        let at = WorldPos::new(
            eye.east + turn.sin() * f64::from(distance),
            eye.north + turn.cos() * f64::from(distance),
            0.0,
        );
        self.strike = Some(Strike {
            at,
            distance,
            age: 0.0,
            again: [0.16 + 0.16 * self.share(), 0.4 + 0.5 * self.share()],
        });
        self.thunder.push(Thunder {
            seconds: distance / SOUND_M_S,
            distance,
        });
        (true, arrived)
    }
}

pub struct Storm {
    clock: Clock,
    light: Gd<DirectionalLight3D>,
    bolt: Gd<MeshInstance3D>,
    paint: Gd<StandardMaterial3D>,
    /// Goes up with every clap that is heard.
    pub claps: u32,
    /// How far the last one came, in metres.
    pub clap_distance: f32,
    pub flash: Flash,
}

impl Storm {
    pub fn new(parent: &mut Gd<Node3D>) -> Self {
        let mut light = DirectionalLight3D::new_alloc();
        light.set_name("Lightning");
        light.set_color(Color::from_rgb(0.78, 0.86, 1.0));
        light.set_shadow(false);
        light.set_visible(false);
        light.set("sky_mode", &1.to_variant());
        parent.add_child(&light);
        let mut paint = StandardMaterial3D::new_gd();
        paint.set_shading_mode(ShadingMode::UNSHADED);
        paint.set_transparency(godot::classes::base_material_3d::Transparency::ALPHA);
        paint.set_blend_mode(godot::classes::base_material_3d::BlendMode::ADD);
        paint.set_cull_mode(godot::classes::base_material_3d::CullMode::DISABLED);
        paint.set_flag(Flags::DISABLE_FOG, true);
        let mut bolt = MeshInstance3D::new_alloc();
        bolt.set_name("Bolt");
        bolt.set_material_override(&paint);
        bolt.set_cast_shadows_setting(ShadowCastingSetting::OFF);
        bolt.set_gi_mode(GiMode::DISABLED);
        bolt.set_visible(false);
        parent.add_child(&bolt);
        Self {
            clock: Clock::new(0x2F6E_2B1D),
            light,
            bolt,
            paint,
            claps: 0,
            clap_distance: 0.0,
            flash: Flash::default(),
        }
    }

    /// A strike in the direction `turn`, clockwise from north, for pictures.
    pub fn strike_at(&mut self, eye: WorldPos, turn: f64, distance: f32, age: f32) {
        let at = WorldPos::new(
            eye.east + turn.sin() * f64::from(distance),
            eye.north + turn.cos() * f64::from(distance),
            0.0,
        );
        self.clock.strike = Some(Strike {
            at,
            distance,
            age,
            again: [0.2, 0.6],
        });
        self.draw_bolt(eye);
    }

    pub fn update(&mut self, active: bool, eye: WorldPos, origin: DVec2, night: f32, dt: f32) {
        let (new, clap) = self.clock.step(active, eye, dt);
        if let Some(distance) = clap {
            self.claps += 1;
            self.clap_distance = distance;
        }
        if new {
            self.draw_bolt(eye);
        }
        let Some(strike) = self.clock.strike else {
            self.flash.strength = 0.0;
            self.light.set_visible(false);
            self.bolt.set_visible(false);
            return;
        };
        let light = strike.light();
        let near = 1.0 / (1.0 + (strike.distance / 1600.0).powi(2));
        let foot = strike.at.to_local(origin);
        let eye = eye.to_local(origin);
        let from = Vec3::new(foot.x - eye.x, CLOUD_M * 0.7, foot.z - eye.z).normalize();
        self.flash = Flash {
            strength: light * (0.25 + 0.75 * near),
            from,
        };
        self.light.set_visible(light > 0.004);
        let side = Vec3::Y.cross(from).normalize_or(Vec3::X);
        let up = from.cross(side);
        self.light.set_basis(Basis::from_cols(
            to_godot(side),
            to_godot(up),
            to_godot(from),
        ));
        // By day the clouds still let more light through than a far strike.
        let energy = self.flash.strength * (3.2 - 2.2 * night);
        self.light.set_param(Param::ENERGY, energy);
        self.bolt
            .set_visible(light > 0.02 && strike.distance < SEEN_M);
        self.bolt.set_position(to_godot(foot));
        let glare = light * 14.0 * (1.0 - strike.distance / SEEN_M).max(0.0).sqrt();
        self.paint
            .set_albedo(Color::from_rgb(0.80 * glare, 0.88 * glare, glare));
    }

    /// Crooked ribbons that face the viewer, from the clouds to the ground.
    fn draw_bolt(&mut self, eye: WorldPos) {
        let Some(strike) = self.clock.strike else {
            return;
        };
        let away = Vec2::new(
            (strike.at.east - eye.east) as f32,
            -(strike.at.north - eye.north) as f32,
        );
        let across = away.perp().normalize_or(Vec2::X);
        // At least a pixel or two wide, however far.
        let width = (strike.distance * 0.0032).max(0.8);
        let mut corners = PackedVector3Array::new();
        let mut line = |path: &[Vec2], width: f32| {
            let point = |p: Vec2, side: f32| {
                let flat = across * (p.x + side);
                Vector3::new(flat.x, p.y, flat.y)
            };
            for (i, w) in path.windows(2).enumerate() {
                let taper = |i: usize| width * (1.0 - 0.6 * i as f32 / path.len() as f32);
                let (a, b) = (taper(i), taper(i + 1));
                for (p, side) in [(0, -a), (0, a), (1, b), (0, -a), (1, b), (1, -b)] {
                    corners.push(point(w[p], side * 0.5));
                }
            }
        };
        let base = strike.at.up as f32 - 20.0;
        let mut path = vec![Vec2::new(0.0, base)];
        let mut lean = 0.0;
        const STEPS: usize = 46;
        let step = CLOUD_M / STEPS as f32;
        for i in 1..=STEPS {
            let last = path[path.len() - 1];
            lean = lean * 0.6 + (self.clock.share() - 0.5) * 1.5;
            path.push(Vec2::new(last.x + lean * step, base + step * i as f32));
        }
        path.reverse();
        line(&path, width);
        for _ in 0..5 {
            let from = 4 + (self.clock.share() * (STEPS - 14) as f32) as usize;
            let side = if self.clock.share() < 0.5 { -1.0 } else { 1.0 };
            let mut twig = vec![path[from]];
            for _ in 0..6 + (self.clock.share() * 9.0) as usize {
                let last = twig[twig.len() - 1];
                let x = side * (0.2 + self.clock.share()) + (self.clock.share() - 0.5);
                twig.push(last + Vec2::new(x, -0.4 - self.clock.share()) * step * 0.7);
            }
            line(&twig, width * 0.45);
        }
        let mut arrays = VarArray::new();
        arrays.resize(ArrayType::MAX.ord() as usize, &Variant::nil());
        arrays.set(ArrayType::VERTEX.ord() as usize, &corners.to_variant());
        let mut mesh = ArrayMesh::new_gd();
        mesh.add_surface_from_arrays(PrimitiveType::TRIANGLES, &arrays);
        self.bolt.set_mesh(&mesh);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thunder_follows_lightning_at_the_speed_of_sound() {
        let mut clock = Clock::new(7);
        let (dt, mut t) = (0.05, 0.0f32);
        let mut struck = Vec::new();
        let mut heard = 0;
        while t < 1800.0 {
            t += dt;
            let (new, clap) = clock.step(true, WorldPos::default(), dt);
            if new {
                struck.push((t, clock.strike.unwrap().distance));
            }
            if let Some(distance) = clap {
                let (when, _) = struck.iter().find(|s| s.1 == distance).unwrap();
                assert!((t - when - distance / SOUND_M_S).abs() < 0.2);
                heard += 1;
            }
        }
        assert!(struck.len() > 90 && struck.len() < 250, "{}", struck.len());
        assert!(heard >= struck.len() - 3, "{heard} of {}", struck.len());
        let close = struck.iter().filter(|s| s.1 < 1000.0).count();
        assert!(close > 5 && close < struck.len() / 2, "{close}");
        for w in struck.windows(2) {
            assert!(w[1].0 - w[0].0 > PAUSE[0] - 0.1);
        }
    }

    #[test]
    fn a_strike_never_flickers_fast() {
        // More than three flashes in a second can hurt people.
        let strike = |age| Strike {
            at: WorldPos::default(),
            distance: 500.0,
            age,
            again: [0.16, 0.9],
        };
        let light: Vec<f32> = (0..240).map(|i| strike(i as f32 / 200.0).light()).collect();
        let peaks = light
            .windows(3)
            .filter(|w| w[1] > w[0] && w[1] >= w[2] && w[1] > 0.1)
            .count();
        assert!(peaks <= 2, "{peaks}");
        assert!(light[239] < 0.01);
    }

    #[test]
    fn no_lightning_without_a_storm() {
        let mut clock = Clock::new(7);
        for _ in 0..2000 {
            assert_eq!(clock.step(false, WorldPos::default(), 0.1), (false, None));
        }
    }
}
