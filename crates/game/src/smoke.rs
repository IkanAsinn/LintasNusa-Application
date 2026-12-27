//! Black smoke from the pipes of diesel engines, of the player and of the
//! others nearby. The player can turn it off.

use crate::convert::to_godot;
use crate::custom::Slot;
use crate::drive_world::{Drive, argument};
use crate::seats::seat;
use crate::vehicles::{self, Fit};
use glam::{Quat, Vec3};
use godot::classes::file_access::ModeFlags;
use godot::classes::geometry_instance_3d::{GiMode, ShadowCastingSetting};
use godot::classes::{
    FileAccess, GpuParticles3D, QuadMesh, ResourceLoader, Shader, ShaderMaterial,
};
use godot::prelude::*;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use vehicle_core::Gear;

const CHOICE: &str = "user://exhaust_smoke.txt";
/// Plumes that fade out while others begin.
const SPARE: usize = 2;
/// Puffs are at most this far from the vehicle, in metres.
const REACH: f32 = 30.0;
/// Farther than this in one frame is a jump, not a drive.
const JUMP_M: f32 = 4.0;
/// From here on 32 bits get coarse, so the plume begins anew.
const FAR_M: f32 = 20_000.0;
/// Less blackness than this is not worth drawing.
const CLEAN: f32 = 0.006;

/// Ends of the pipes in `parts.glb`, right side, and where they point. Of three
/// tall ones it is the middle one.
const TWIN: (&str, [f32; 3], [f32; 3]) = ("PipesTwin", [0.47, -0.30, 2.33], [0.0, -0.05, 1.0]);
const TALL: (&str, [f32; 3], [f32; 3]) = ("PipesTall", [0.55, 0.38, 2.53], [0.0, 0.98, 0.2]);

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Sheet {
    burn: Burn,
    plume: Look,
    traffic: Crowd,
    vehicles: BTreeMap<String, Pipes>,
}

/// How an engine smokes.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Burn {
    idle: f32,
    steady: f32,
    lag: f32,
    spool_s: [f32; 2],
    shift_keeps: f32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Look {
    lifetime_s: f32,
    size_m: [f32; 2],
    opacity: f32,
    color: [f32; 3],
    jet_m_s: [f32; 2],
    drag: f32,
    rise_m_s: f32,
    breeze_m_s: Vec3,
    player_puffs: i32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Crowd {
    vehicles: usize,
    distance_m: f32,
    puffs: i32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pipes {
    soot: f32,
    tips: Vec<Vec3>,
    to: Vec3,
}

/// One pair of ends, the same twice for a single pipe.
#[derive(Clone, Copy, Debug)]
struct Ends {
    tips: [Vec3; 2],
    to: Vec3,
    soot: f32,
}

/// The pipes of a vehicle, with those of the garage: 1 twin, 2 tall.
fn ends(pipes: &Pipes, fitted: usize, home: &Fit, car: &Fit) -> Ends {
    let from_garage = match fitted {
        1 => Some(TWIN),
        2 => Some(TALL),
        _ => None,
    };
    let (tips, to) = match from_garage {
        Some((name, [x, y, z], to)) => {
            let tips = [x, -x].map(|x| seat(name, Vec3::new(x, y, z), home, car));
            (tips, Vec3::from(to))
        }
        None => {
            let last = pipes.tips.len() - 1;
            ([pipes.tips[0], pipes.tips[last]], pipes.to)
        }
    };
    Ends {
        tips,
        to: to.normalize(),
        soot: pipes.soot,
    }
}

/// The turbo lags behind the pedal, and until it has caught up there is more
/// fuel than air.
#[derive(Clone, Copy, Debug, Default)]
struct Turbo {
    boost: f32,
    gear: u8,
}

impl Turbo {
    /// Blackness from 0 to 1.
    fn step(&mut self, burn: &Burn, load: f32, gear: u8, dt: f32) -> f32 {
        let load = load.clamp(0.0, 1.0);
        if gear != self.gear {
            self.gear = gear;
            self.boost *= burn.shift_keeps;
        }
        let seconds = burn.spool_s[usize::from(load < self.boost)];
        self.boost += (load - self.boost) * (1.0 - (-dt / seconds).exp());
        let lack = (load - self.boost).max(0.0);
        (burn.idle + burn.steady * load * load + burn.lag * lack * load).min(1.0)
    }
}

/// How much of what it has an engine gives, from 0 to 1. `acceleration` in
/// m/s², `grade` as rise per metre, `most` is what the driver asks for at most.
pub fn load_of(speed: f32, acceleration: f32, grade: f32, w_per_kg: f32, most: f32) -> f32 {
    const ROLLING: f32 = 0.09;
    // Of a tall truck, per kilogram.
    const AIR: f32 = 0.000_3;
    if speed < 0.15 && acceleration < 0.05 {
        return 0.0;
    }
    let pull = acceleration + 9.81 * grade + ROLLING + AIR * speed * speed;
    let gives = most.min(0.8 * w_per_kg / speed.max(1.0));
    (pull / gives).clamp(0.0, 1.0)
}

/// A diesel engine that runs, with its vehicle as it is drawn.
pub struct Source {
    /// 0 is the player.
    pub id: u32,
    pub vehicle: &'static str,
    /// Option of the slot `Pipes` in the garage.
    pub pipes: usize,
    pub position: Vec3,
    pub turn: Quat,
    pub velocity: Vec3,
    /// Width and length, and how far back its middle is.
    pub plan: [f32; 3],
    pub load: f32,
    pub gear: u8,
    /// From the camera, in metres.
    pub away: f32,
}

struct Plume {
    node: Gd<GpuParticles3D>,
    drift: Gd<ShaderMaterial>,
    owner: Option<u32>,
    turbo: Turbo,
    /// Relative to the node, as in the last frame. None after a jump.
    tips: Option<[Vec3; 2]>,
    /// Seconds since the last puff.
    rests: f32,
}

impl Plume {
    fn new(sheet: &Look, puffs: i32, paint: &Gd<ShaderMaterial>, parent: &mut Gd<Node3D>) -> Self {
        let mut drift = ShaderMaterial::new_gd();
        if let Some(shader) = load_shader("smoke_drift") {
            drift.set_shader(&shader);
        }
        let [small, wide] = sheet.size_m;
        for (name, value) in [
            ("size", Vector2::new(small, wide).to_variant()),
            ("drag", sheet.drag.to_variant()),
            ("rise", sheet.rise_m_s.to_variant()),
            ("breeze", to_godot(sheet.breeze_m_s).to_variant()),
        ] {
            drift.set_shader_parameter(name, &value);
        }
        let mut quad = QuadMesh::new_gd();
        quad.set_size(Vector2::new(1.0, 1.0));
        let mut node = GpuParticles3D::new_alloc();
        node.set_name("ExhaustSmoke");
        node.set_emitting(false);
        node.set_amount(puffs);
        node.set_lifetime(f64::from(sheet.lifetime_s));
        // Puffs belong to the node, which moves with the origin of the world.
        node.set_use_local_coordinates(true);
        // With every frame, as the pipe moves with every frame.
        node.set_fixed_fps(0);
        node.set_process_material(&drift);
        node.set_draw_pass_mesh(0, &quad);
        node.set_material_override(paint);
        node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
        node.set_gi_mode(GiMode::DISABLED);
        parent.add_child(&node);
        Self {
            node,
            drift,
            owner: None,
            turbo: Turbo::default(),
            tips: None,
            rests: f32::INFINITY,
        }
    }

    fn is_free(&self, lifetime: f32) -> bool {
        self.owner.is_none() && self.rests > lifetime
    }

    fn emit(&mut self, on: bool) {
        if self.node.is_emitting() != on {
            self.node.set_emitting(on);
        }
    }

    fn anchor(&mut self, at: Vec3) {
        self.node.set_position(to_godot(at));
        self.tips = None;
    }

    fn blow(&mut self, source: &Source, ends: &Ends, soot: f32, look: &Look) {
        let mut home = crate::convert::to_glam(self.node.get_position());
        if self.rests > look.lifetime_s || home.distance(source.position) > FAR_M {
            self.anchor(source.position);
            home = source.position;
        }
        self.rests = 0.0;
        let place = |p: Vec3| source.position + source.turn * p - home;
        let tips = ends.tips.map(place);
        let before = self
            .tips
            .replace(tips)
            .filter(|b| b[0].distance(tips[0]) < JUMP_M)
            .unwrap_or(tips);
        let pair = |p: [Vec3; 2]| PackedVector3Array::from(p.map(to_godot)).to_variant();
        let [width, length, back] = source.plan;
        let [slow, fast] = look.jet_m_s;
        let jet = source.turn * ends.to * (slow + (fast - slow) * source.load);
        let vector = |v: Vec3| to_godot(v).to_variant();
        for (name, value) in [
            ("outlets", pair(tips)),
            ("before", pair(before)),
            ("jet", vector(jet)),
            ("carried", vector(source.velocity)),
            ("soot", soot.to_variant()),
            ("middle", vector(place(Vec3::Z * back))),
            ("right", vector(source.turn * Vec3::X * width / 2.0)),
            ("back", vector(source.turn * Vec3::Z * length / 2.0)),
        ] {
            self.drift.set_shader_parameter(name, &value);
        }
        self.node.set_visibility_aabb(Aabb::new(
            to_godot(tips[0] - Vec3::splat(REACH)),
            Vector3::ONE * (REACH * 2.0),
        ));
        self.emit(true);
    }
}

pub struct Smoke {
    sheet: Sheet,
    /// The first one is the player's.
    plumes: Vec<Plume>,
    ends: HashMap<(&'static str, usize), Ends>,
    /// What the player chose.
    pub on: bool,
}

fn load_shader(name: &str) -> Option<Gd<Shader>> {
    ResourceLoader::singleton()
        .load(&format!("res://shaders/{name}.gdshader"))?
        .try_cast()
        .ok()
}

impl Smoke {
    pub fn new(parent: &mut Gd<Node3D>) -> Result<Self, String> {
        let text = FileAccess::get_file_as_string("res://data/exhaust.toml").to_string();
        let sheet: Sheet = toml::from_str(&text).map_err(|e| format!("exhaust.toml: {e}"))?;
        let mut paint = ShaderMaterial::new_gd();
        if let Some(shader) = load_shader("smoke") {
            paint.set_shader(&shader);
        }
        let [r, g, b] = sheet.plume.color;
        paint.set_shader_parameter("tint", &Color::from_rgb(r, g, b).to_variant());
        paint.set_shader_parameter("opacity", &sheet.plume.opacity.to_variant());
        let others = (0..sheet.traffic.vehicles + SPARE).map(|_| sheet.traffic.puffs);
        let plumes = std::iter::once(sheet.plume.player_puffs)
            .chain(others)
            .map(|puffs| Plume::new(&sheet.plume, puffs, &paint, parent))
            .collect();
        // --exhaust=on or off for one run, whatever was chosen before.
        let on = match argument("exhaust").as_deref() {
            Some("on") => true,
            Some("off") => false,
            _ => FileAccess::get_file_as_string(CHOICE).to_string().trim() != "off",
        };
        Ok(Self {
            sheet,
            plumes,
            ends: HashMap::new(),
            on,
        })
    }

    pub fn switch(&mut self) {
        self.on = !self.on;
        if let Some(mut file) = FileAccess::open(CHOICE, ModeFlags::WRITE) {
            file.store_string(if self.on { "on" } else { "off" });
        }
    }

    /// Smoke of others is looked for this far from the camera.
    pub fn reach(&self) -> f32 {
        if self.on {
            self.sheet.traffic.distance_m
        } else {
            0.0
        }
    }

    /// Everything moved with the origin of the world, which nobody sees.
    pub fn shift(&mut self, by: Vec3) {
        for p in &mut self.plumes {
            let at = p.node.get_position() + to_godot(by);
            p.node.set_position(at);
        }
    }

    fn ends(&mut self, vehicle: &'static str, pipes: usize) -> Option<Ends> {
        if let Some(found) = self.ends.get(&(vehicle, pipes)) {
            return Some(*found);
        }
        let entry = self.sheet.vehicles.get(vehicle)?;
        let home: Fit = vehicles::fit("raizan").ok()?;
        let car: Fit = vehicles::fit(vehicle).ok()?;
        let found = ends(entry, pipes, &home, &car);
        self.ends.insert((vehicle, pipes), found);
        Some(found)
    }

    /// Those that get a plume: the player, and the nearest others. Whoever has
    /// one keeps it a little longer.
    fn chosen(&self, mut sources: Vec<Source>) -> Vec<Source> {
        let has = |s: &Source| self.plumes.iter().any(|p| p.owner == Some(s.id));
        let rank = |s: &Source| match s.id {
            0 => -1.0,
            _ if has(s) => s.away * 0.8,
            _ => s.away,
        };
        sources.sort_by(|a, b| rank(a).total_cmp(&rank(b)));
        let player = usize::from(sources.first().is_some_and(|s| s.id == 0));
        sources.truncate(player + self.sheet.traffic.vehicles);
        sources
    }

    /// Once per drawn frame. `still` while the world stands, as in photo mode.
    pub fn update(&mut self, sources: Vec<Source>, still: bool, dt: f32) {
        let pace = if still { 0.0 } else { 1.0 };
        for p in &mut self.plumes {
            if p.node.get_speed_scale() != pace {
                p.node.set_speed_scale(pace);
            }
            p.rests += dt;
        }
        if still {
            return;
        }
        let sources = if self.on {
            self.chosen(sources)
        } else {
            Vec::new()
        };
        for p in &mut self.plumes {
            if !sources.iter().any(|s| p.owner == Some(s.id)) {
                p.owner = None;
                p.emit(false);
            }
        }
        for source in sources {
            let Some(ends) = self.ends(source.vehicle, source.pipes) else {
                continue;
            };
            let Sheet { burn, plume, .. } = &self.sheet;
            let mut mine = self.plumes.iter().position(|p| p.owner == Some(source.id));
            if mine.is_none() {
                // The player's own is never lent.
                let range = if source.id == 0 {
                    0..1
                } else {
                    1..self.plumes.len()
                };
                let free = |i: &usize| *i == 0 || self.plumes[*i].is_free(plume.lifetime_s);
                mine = range.into_iter().find(free);
                if let Some(p) = mine.map(|i| &mut self.plumes[i]) {
                    p.owner = Some(source.id);
                    // Already on its way, so it does not start with a puff.
                    p.turbo = Turbo {
                        boost: source.load,
                        gear: source.gear,
                    };
                    p.tips = None;
                }
            }
            let Some(i) = mine else { continue };
            let p = &mut self.plumes[i];
            let near = match source.id {
                0 => 1.0,
                _ => ((1.0 - source.away / self.sheet.traffic.distance_m) * 4.0).clamp(0.0, 1.0),
            };
            let soot = p.turbo.step(burn, source.load, source.gear, dt) * ends.soot * near;
            if soot > CLEAN {
                p.blow(&source, &ends, soot, plume);
            } else {
                p.emit(false);
            }
        }
    }
}

impl Drive {
    /// The player's own engine, if it burns diesel and runs.
    pub fn own_smoke(&self, t: f32) -> Option<Source> {
        let car = &self.car;
        if !car.motor().diesel || !car.vehicle.ignition() || self.is_sailing() {
            return None;
        }
        let (position, turn) = car.blended(t);
        let body = car.params.body();
        Some(Source {
            id: 0,
            vehicle: car.id,
            pipes: car.look.get(Slot::Pipes),
            position: position.to_local(self.origin.origin()),
            turn,
            velocity: car.forward() * car.vehicle.telemetry().speed,
            plan: [car.shape.size[0], car.shape.size[2], body.box_center_m[2]],
            load: car.senses().throttle,
            gear: match car.vehicle.telemetry().gear {
                Gear::Reverse => 255,
                Gear::Neutral => 0,
                Gear::Forward(gear) => gear,
            },
            away: 0.0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicles::tests::cars;
    use vehicle_core::FuelKind;

    fn sheet() -> Sheet {
        toml::from_str(include_str!("../../../godot/data/exhaust.toml")).unwrap()
    }

    #[test]
    fn every_diesel_has_pipes_and_nothing_else_has() {
        let sheet = sheet();
        let mut diesels = 0;
        for (id, params, _) in cars() {
            let diesel = params.fuel().name == FuelKind::Diesel;
            assert_eq!(sheet.vehicles.contains_key(id), diesel, "{id}");
            diesels += usize::from(diesel);
        }
        assert_eq!(sheet.vehicles.len(), diesels);
    }

    #[test]
    fn pipes_end_low_on_the_vehicle_or_behind_it() {
        let home = cars().find(|c| c.0 == "raizan").unwrap().2;
        for (id, pipes) in sheet().vehicles {
            let (_, params, fit) = cars().find(|c| c.0 == id).unwrap();
            assert!((1..=2).contains(&pipes.tips.len()), "{id}");
            let body = params.body();
            let end = body.box_center_m[2] + body.box_size_m[2] / 2.0;
            for fitted in 0..3 {
                let ends = ends(&pipes, fitted, &home, &fit);
                for tip in ends.tips {
                    let high = tip.y - fit.ground;
                    assert!(tip.x.abs() < fit.size[0] / 2.0, "{id} {fitted}: {tip}");
                    if fitted == 2 {
                        assert!(tip.z > end - 0.1, "{id}: tall pipe in the body, {tip}");
                    } else {
                        assert!((0.15..0.8).contains(&high), "{id} {fitted}: {high} m high");
                    }
                }
            }
        }
    }

    #[test]
    fn a_heavy_foot_smokes_most_before_the_turbo_catches_up() {
        let burn = sheet().burn;
        let dt = 1.0 / 60.0;
        let mut turbo = Turbo::default();
        let mut run = |load: f32, gear: u8, seconds: f32| {
            let steps = (seconds / dt) as usize;
            (0..steps)
                .map(|_| turbo.step(&burn, load, gear, dt))
                .fold([0.0f32; 2], |[most, _], s| [most.max(s), s])
        };
        let [_, idle] = run(0.0, 1, 3.0);
        let [start, steady] = run(1.0, 1, 8.0);
        let [shift, _] = run(1.0, 2, 2.0);
        let [_, slow] = run(0.25, 2, 6.0);
        assert!(idle < 0.05, "{idle}");
        assert!(start > 0.9, "{start}");
        assert!(steady > 0.3 && steady < 0.6 * start, "{steady}");
        assert!(shift > steady + 0.2, "{shift}");
        assert!(slow < 0.08, "{slow}");
    }

    #[test]
    fn others_work_hard_uphill_and_from_a_stop() {
        // 16 t at 180 kW.
        let load = |speed, acceleration, grade| load_of(speed, acceleration, grade, 11.0, 0.9);
        assert_eq!(load(0.0, 0.0, 0.05), 0.0);
        assert!(load(2.0, 0.85, 0.0) > 0.9);
        assert!(load(9.0, 0.0, 0.07) > 0.8);
        assert!(load(12.0, 0.0, 0.0) < 0.3);
        assert_eq!(load(12.0, -1.0, 0.0), 0.0);
        assert_eq!(load(12.0, 0.0, -0.06), 0.0);
    }
}
