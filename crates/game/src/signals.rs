//! Traffic lights of the loaded chunks: poles, lit lamps, countdowns, glow at
//! night, and something solid to bump into.
//!
//! What they show comes from [`SignalPlan::light`] and a clock the caller keeps,
//! so traffic that asks the same plan at the same time agrees with the picture.

use crate::convert::to_godot;
use crate::scenery::{
    find_mesh, flat_position, instance_matrix, load_material, multimesh, yaw_angle,
};
use crate::streamer::{OBSTACLE_LAYER, Streamer};
use geo::{ChunkId, WorldPos};
use glam::{DVec2, Quat, Vec3};
use godot::classes::geometry_instance_3d::{GiMode, ShadowCastingSetting};
use godot::classes::light_3d::Param;
use godot::classes::mesh::PrimitiveType;
use godot::classes::physics_server_3d::{BodyMode, BodyState};
use godot::classes::{
    ArrayMesh, Mesh, MultiMeshInstance3D, OmniLight3D, PackedScene, PhysicsServer3D, ResourceLoader,
};
use godot::prelude::*;
use map_format::{Light, SignalHead, SignalPlan};

const MODEL: &str = "res://assets/street/signals.glb";
/// Poles are not drawn farther away than this.
const DRAWN: f32 = 700.0;
/// The glow can be seen from farther than the pole.
const GLOW_DRAWN: f32 = 1500.0;
/// Lamps that light up their surroundings: the nearest ones only.
const REAL_LIGHTS: usize = 4;
const REAL_REACH: f64 = 70.0;

/// Measures of a kind of pole in signals.glb; see make_signals.py.
struct Shape {
    name: &'static str,
    /// Middle of the head that lights its surroundings: right, up, back.
    head: Vec3,
    radius: f32,
    height: f32,
}

const SHAPES: [Shape; 2] = [
    Shape {
        name: "Signal",
        head: Vec3::new(0.0, 2.98, 0.6),
        radius: 0.10,
        height: 3.6,
    },
    Shape {
        name: "SignalArm",
        head: Vec3::new(3.6, 5.90, 0.6),
        radius: 0.14,
        height: 6.0,
    },
];
/// Between the lamps of a head.
const LAMP_STEP: f32 = 0.355;

fn shape_index(head: &SignalHead) -> usize {
    usize::from(head.over_road)
}

/// What the shader needs to know: which lamp is lit, from the top, and the
/// number on the countdown, 0 for none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Readout {
    light: Light,
    number: u8,
}

impl Readout {
    fn new(plan: &SignalPlan, group: u8, seconds: f64) -> Self {
        let light = plan.light(group, seconds);
        let left = plan.seconds_left(group, seconds);
        let number = match light {
            // Too short to count.
            Light::Yellow => 0,
            _ if left > 99.0 => 0,
            _ => left.ceil().max(1.0) as u8,
        };
        Self { light, number }
    }

    fn lamp(self) -> u8 {
        match self.light {
            Light::Red => 0,
            Light::Yellow => 1,
            Light::Green => 2,
        }
    }

    fn custom(self, random: f32) -> Color {
        Color::from_rgba(f32::from(self.lamp()), f32::from(self.number), random, 0.0)
    }
}

/// Differs from pole to pole, so dirt does too.
fn random(head: &SignalHead) -> f32 {
    let mixed = (head.position.east.wrapping_mul(31)).wrapping_add(head.position.north);
    (mixed.rem_euclid(1009)) as f32 / 1009.0
}

/// All poles of one kind at a junction.
struct Group {
    heads: Vec<SignalHead>,
    shown: Vec<Option<Readout>>,
    poles: Gd<MultiMeshInstance3D>,
    glow: Gd<MultiMeshInstance3D>,
    shape: usize,
}

struct Junction {
    chunk: ChunkId,
    plan: SignalPlan,
    groups: Vec<Group>,
    body: Rid,
}

struct Model {
    poles: Gd<Mesh>,
    glow: Gd<Mesh>,
}

pub struct Signals {
    parent: Gd<Node3D>,
    models: Vec<Model>,
    /// Shapes in the physics server, one per kind of pole.
    solids: Vec<Rid>,
    space: Rid,
    chunks: Vec<ChunkId>,
    junctions: Vec<Junction>,
    lights: Vec<Gd<OmniLight3D>>,
}

impl Signals {
    pub fn new(parent: Gd<Node3D>, space: Rid) -> Result<Self, String> {
        let scene = ResourceLoader::singleton()
            .load(MODEL)
            .and_then(|r| r.try_cast::<PackedScene>().ok())
            .and_then(|s| s.instantiate())
            .ok_or_else(|| format!("{MODEL}: cannot be loaded; import the project first"))?;
        let models = SHAPES
            .iter()
            .map(|s| find_mesh(&scene, s.name).and_then(|m| split(&m)))
            .collect::<Option<Vec<_>>>();
        scene.free();
        let models = models.ok_or_else(|| format!("{MODEL}: a mesh is missing"))?;
        let mut server = PhysicsServer3D::singleton();
        let solids = SHAPES
            .iter()
            .map(|s| {
                let solid = server.cylinder_shape_create();
                let size = vdict! { "radius" => s.radius, "height" => s.height };
                server.shape_set_data(solid, &size.to_variant());
                solid
            })
            .collect();
        let lights = (0..REAL_LIGHTS)
            .map(|_| {
                let mut light = OmniLight3D::new_alloc();
                light.set_param(Param::RANGE, 9.0);
                light.set_param(Param::SPECULAR, 0.5);
                light.set_visible(false);
                parent.clone().add_child(&light);
                light
            })
            .collect();
        Ok(Self {
            parent,
            models,
            solids,
            space,
            chunks: Vec::new(),
            junctions: Vec::new(),
            lights,
        })
    }

    /// Call once per frame. `seconds` is a clock that runs while the world does;
    /// it has nothing to do with the time of day.
    pub fn update(
        &mut self,
        streamer: &Streamer,
        eye: WorldPos,
        origin: DVec2,
        seconds: f64,
        night: f32,
    ) {
        let mut chunks: Vec<ChunkId> = streamer.signals().map(|(id, _)| id).collect();
        chunks.sort_unstable_by_key(|id| (id.x, id.y));
        chunks.dedup();
        if chunks != self.chunks {
            self.follow(streamer, &chunks, origin);
            self.chunks = chunks;
        }
        for junction in &mut self.junctions {
            for group in &mut junction.groups {
                group.show(&junction.plan, seconds);
                group.glow.set_visible(night > 0.02);
            }
        }
        self.light_up(eye, origin, seconds, night);
    }

    /// Adds and removes the junctions of chunks that came and went.
    fn follow(&mut self, streamer: &Streamer, chunks: &[ChunkId], origin: DVec2) {
        self.junctions.retain_mut(|j| {
            let keep = chunks.contains(&j.chunk);
            if !keep {
                j.remove();
            }
            keep
        });
        for (chunk, plan) in streamer.signals() {
            if !self.chunks.contains(&chunk) {
                let junction = self.build(chunk, plan, origin);
                self.junctions.push(junction);
            }
        }
    }

    fn build(&self, chunk: ChunkId, plan: &SignalPlan, origin: DVec2) -> Junction {
        let mut server = PhysicsServer3D::singleton();
        let body = server.body_create();
        server.body_set_mode(body, BodyMode::STATIC);
        server.body_set_collision_layer(body, OBSTACLE_LAYER);
        server.body_set_collision_mask(body, 0);
        for head in &plan.heads {
            let shape = shape_index(head);
            let middle = head.position.to_local() + Vec3::Y * (SHAPES[shape].height / 2.0);
            server
                .body_add_shape_ex(body, self.solids[shape])
                .transform(Transform3D::new(Basis::IDENTITY, to_godot(middle)))
                .done();
        }
        server.body_set_space(body, self.space);

        let groups = (0..SHAPES.len())
            .filter_map(|shape| {
                let heads: Vec<SignalHead> = plan
                    .heads
                    .iter()
                    .filter(|h| shape_index(h) == shape)
                    .copied()
                    .collect();
                if heads.is_empty() {
                    return None;
                }
                let buffer: Vec<f32> = heads
                    .iter()
                    .flat_map(|h| {
                        let turn = yaw_angle(h.yaw);
                        let place = instance_matrix(turn, Vec3::ONE, h.position.to_local());
                        place.into_iter().chain([0.0, 0.0, random(h), 0.0])
                    })
                    .collect();
                let node = |mesh: &Gd<Mesh>, reach: f32| {
                    let mut node = MultiMeshInstance3D::new_alloc();
                    node.set_multimesh(&multimesh(mesh, &buffer));
                    node.set_visibility_range_end(reach);
                    self.parent.clone().add_child(&node);
                    node
                };
                let model = &self.models[shape];
                let mut poles = node(&model.poles, DRAWN);
                poles.set_gi_mode(GiMode::DYNAMIC);
                let mut glow = node(&model.glow, GLOW_DRAWN);
                glow.set_gi_mode(GiMode::DISABLED);
                glow.set_cast_shadows_setting(ShadowCastingSetting::OFF);
                // The shader makes it larger than the engine knows.
                glow.set_extra_cull_margin(4.0);
                Some(Group {
                    shown: vec![None; heads.len()],
                    heads,
                    poles,
                    glow,
                    shape,
                })
            })
            .collect();
        let mut junction = Junction {
            chunk,
            plan: plan.clone(),
            groups,
            body,
        };
        junction.place(origin);
        junction
    }

    /// Colours the pole and the road below the nearest lamps.
    fn light_up(&mut self, eye: WorldPos, origin: DVec2, seconds: f64, night: f32) {
        let here = eye.plane();
        let mut near = Vec::new();
        if night > 0.25 {
            for j in &self.junctions {
                for (shape, head) in j
                    .groups
                    .iter()
                    .flat_map(|g| g.heads.iter().map(|h| (g.shape, h)))
                {
                    let foot = head.position.to_world(j.chunk.origin());
                    let distance = foot.plane().distance(here);
                    if distance < REAL_REACH {
                        near.push((distance, foot, shape, head, &j.plan));
                    }
                }
            }
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        for (i, light) in self.lights.iter_mut().enumerate() {
            let Some((distance, foot, shape, head, plan)) = near.get(i) else {
                light.set_visible(false);
                continue;
            };
            let shown = Readout::new(plan, head.group, seconds);
            let up = Vec3::Y * LAMP_STEP * (1.0 - f32::from(shown.lamp()));
            let turn = Quat::from_rotation_y(-yaw_angle(head.yaw));
            let at = foot.to_local(origin) + turn * (SHAPES[*shape].head + up);
            light.set_position(to_godot(at));
            light.set_color(match shown.light {
                Light::Red => Color::from_rgb(1.0, 0.08, 0.04),
                Light::Yellow => Color::from_rgb(1.0, 0.55, 0.08),
                Light::Green => Color::from_rgb(0.10, 1.0, 0.55),
            });
            // Lights that take over from others do so unseen.
            let fade = ((REAL_REACH - distance) / 25.0).clamp(0.0, 1.0) as f32;
            light.set_param(Param::ENERGY, 0.40 * night * fade);
            light.set_visible(true);
        }
    }

    pub fn move_to_origin(&mut self, origin: DVec2) {
        for junction in &mut self.junctions {
            junction.place(origin);
        }
    }
}

impl Group {
    fn show(&mut self, plan: &SignalPlan, seconds: f64) {
        for (i, (head, shown)) in self.heads.iter().zip(&mut self.shown).enumerate() {
            let now = Readout::new(plan, head.group, seconds);
            if *shown == Some(now) {
                continue;
            }
            *shown = Some(now);
            for node in [&self.poles, &self.glow] {
                if let Some(mut multi) = node.get_multimesh() {
                    multi.set_instance_custom_data(i as i32, now.custom(random(head)));
                }
            }
        }
    }
}

impl Junction {
    fn place(&mut self, origin: DVec2) {
        let position = flat_position(self.chunk.origin(), origin);
        for group in &mut self.groups {
            group.poles.set_position(position);
            group.glow.set_position(position);
        }
        PhysicsServer3D::singleton().body_set_state(
            self.body,
            BodyState::TRANSFORM,
            &Transform3D::new(Basis::IDENTITY, position).to_variant(),
        );
    }

    fn remove(&mut self) {
        for group in &mut self.groups {
            group.poles.queue_free();
            group.glow.queue_free();
        }
        PhysicsServer3D::singleton().free_rid(self.body);
    }
}

impl Drop for Signals {
    fn drop(&mut self) {
        let mut server = PhysicsServer3D::singleton();
        for junction in &self.junctions {
            server.free_rid(junction.body);
        }
        for &solid in &self.solids {
            server.free_rid(solid);
        }
    }
}

/// The glow apart from the rest: its squares have no size until the shader
/// spreads them, so simplified versions of the mesh would lose them.
fn split(mesh: &Gd<Mesh>) -> Option<Model> {
    let mut poles = None;
    let mut glow = None;
    for i in 0..mesh.get_surface_count() {
        let name = mesh.surface_get_material(i)?.get_name().to_string();
        if name == "halo" {
            let mut own = ArrayMesh::new_gd();
            own.add_surface_from_arrays(PrimitiveType::TRIANGLES, &mesh.surface_get_arrays(i));
            own.surface_set_material(0, &load_material("res://materials/signal_halo.tres")?);
            glow = Some(own.upcast());
        } else {
            poles = Some(i);
        }
    }
    let mut all = mesh.clone().try_cast::<ArrayMesh>().ok()?;
    for i in (0..all.get_surface_count()).rev() {
        if Some(i) != poles {
            all.surface_remove(i);
        }
    }
    all.surface_set_material(0, &load_material("res://materials/signal.tres")?);
    Some(Model {
        poles: all.upcast(),
        glow: glow?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use map_format::{QPoint, SignalPhase};

    #[test]
    fn countdown_never_shows_zero_while_the_light_stays() {
        let plan = SignalPlan {
            junction: 0,
            middle: QPoint::default(),
            offset_s: 7,
            yellow_s: 3,
            clear_s: 2,
            phases: vec![
                SignalPhase {
                    groups: 1,
                    green_s: 20,
                },
                SignalPhase {
                    groups: 2,
                    green_s: 15,
                },
            ],
            heads: Vec::new(),
        };
        let mut before: Option<Readout> = None;
        for tenth in 0..900 {
            let now = Readout::new(&plan, 0, f64::from(tenth) / 10.0);
            assert_eq!(now.number == 0, now.light == Light::Yellow, "{now:?}");
            if let Some(b) = before.filter(|b| b.light == now.light) {
                assert!(b.number == now.number || b.number == now.number + 1);
            } else if let Some(b) = before {
                assert!(b.number <= 1, "jumped from {b:?} to {now:?}");
            }
            before = Some(now);
        }
    }
}
