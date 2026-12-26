//! Falling rain around the camera, and what the tyres throw up.

use crate::car::Car;
use godot::classes::control::{LayoutPreset, MouseFilter};
use godot::classes::geometry_instance_3d::{GiMode, ShadowCastingSetting};
use godot::classes::{
    CanvasLayer, ColorRect, Curve, CurveTexture, GpuParticles3D, Gradient, GradientTexture1D,
    Material, MultiMesh, MultiMeshInstance3D, ParticleProcessMaterial, QuadMesh, RenderingServer,
    ResourceLoader, Shader, ShaderMaterial, multi_mesh,
};
use godot::prelude::*;

/// In the heaviest rain there is, see `HEAVIEST`.
const DROPS: i32 = 12_600;
/// Rain of a storm; 1 is a usual downpour.
pub const HEAVIEST: f32 = 1.4;
/// Same as in rain.gdshader.
const BOX: Vector3 = Vector3::new(22.0, 14.0, 22.0);
const FALL_M_S: f32 = 8.0;
/// Behind the rear wheels, relative to the car.
pub struct Effects {
    rain: Gd<MultiMeshInstance3D>,
    dust: Vec<Gd<GpuParticles3D>>,
    streaks: Option<Gd<ShaderMaterial>>,
    /// How far the drops have come, within one box.
    fall: Vector3,
    clock: f32,
    lens: Lens,
}

/// Water on the lens of the camera, or on the visor of a rider.
struct Lens {
    layer: Gd<CanvasLayer>,
    paint: Gd<ShaderMaterial>,
    wet: f32,
    run: f32,
}

impl Lens {
    fn new(parent: &mut Gd<Node3D>) -> Self {
        let mut paint = ShaderMaterial::new_gd();
        let shader = ResourceLoader::singleton()
            .load("res://shaders/lens_drops.gdshader")
            .and_then(|r| r.try_cast::<Shader>().ok());
        if let Some(shader) = shader {
            paint.set_shader(&shader);
        }
        let mut sheet = ColorRect::new_alloc();
        sheet.set_anchors_preset(LayoutPreset::FULL_RECT);
        sheet.set_mouse_filter(MouseFilter::IGNORE);
        sheet.set_material(&paint);
        let mut layer = CanvasLayer::new_alloc();
        layer.set_name("LensDrops");
        // Under everything that is written on the screen.
        layer.set_layer(-1);
        layer.set_visible(false);
        layer.add_child(&sheet);
        parent.add_child(&layer);
        Self {
            layer,
            paint,
            wet: 0.0,
            run: 0.0,
        }
    }

    /// `rain` that falls on the lens now. `open` when the lens is in use.
    fn update(&mut self, rain: f32, open: bool, pace: f32, dt: f32) {
        let goal = (rain / HEAVIEST).clamp(0.0, 1.0).powf(0.7);
        let seconds = if goal > self.wet { 5.0 } else { 4.0 };
        self.wet += (goal - self.wet) * (1.0 - (-dt / seconds).exp());
        // Wind of the drive tears at the drops.
        self.run = (self.run + dt * (0.07 + 0.20 * self.wet + 0.25 * pace)) % 4000.0;
        let shown = open && self.wet > 0.03;
        if self.layer.is_visible() != shown {
            self.layer.set_visible(shown);
        }
        if shown {
            self.paint
                .set_shader_parameter("wet", &self.wet.to_variant());
            self.paint
                .set_shader_parameter("run", &self.run.to_variant());
        }
    }
}

fn load_material(path: &str) -> Option<Gd<Material>> {
    ResourceLoader::singleton().load(path)?.try_cast().ok()
}

impl Effects {
    pub fn new(parent: &mut Gd<Node3D>, car: &mut Car) -> Self {
        let mut drop = QuadMesh::new_gd();
        drop.set_size(Vector2::new(1.0, 1.0));
        let mut multi = MultiMesh::new_gd();
        multi.set_transform_format(multi_mesh::TransformFormat::TRANSFORM_3D);
        multi.set_mesh(&drop);
        multi.set_instance_count(DROPS);
        for i in 0..DROPS {
            // The shader reads three random numbers from the position.
            let r = |k: u32| {
                let mut h = (i as u32).wrapping_mul(0x9E37_79B9) ^ k.wrapping_mul(0x85EB_CA6B);
                h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
                h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
                (h ^ (h >> 15)) as f32 / u32::MAX as f32
            };
            let at = Vector3::new(r(1), r(2), r(3));
            multi.set_instance_transform(i, Transform3D::new(Basis::IDENTITY, at));
        }
        let mut rain = MultiMeshInstance3D::new_alloc();
        rain.set_name("Rain");
        rain.set_multimesh(&multi);
        let streaks = load_material("res://materials/rain.tres");
        rain.set_material_override(streaks.as_ref());
        let streaks = streaks.and_then(|m| m.try_cast::<ShaderMaterial>().ok());
        rain.set_cast_shadows_setting(ShadowCastingSetting::OFF);
        rain.set_gi_mode(GiMode::DISABLED);
        rain.set_custom_aabb(Aabb::new(
            Vector3::new(-9e4, -9e4, -9e4),
            Vector3::new(18e4, 18e4, 18e4),
        ));
        rain.set_visible(false);
        parent.add_child(&rain);

        let dust = (0..2)
            .map(|_| {
                let mut p = GpuParticles3D::new_alloc();
                p.set_amount(70);
                p.set_lifetime(1.1);
                p.set_process_material(&puff());
                let mut quad = QuadMesh::new_gd();
                quad.set_size(Vector2::new(1.0, 1.0));
                p.set_draw_pass_mesh(0, &quad);
                p.set_material_override(load_material("res://materials/dust.tres").as_ref());
                p.set_cast_shadows_setting(ShadowCastingSetting::OFF);
                p.set_gi_mode(GiMode::DISABLED);
                p.set_visibility_aabb(Aabb::new(
                    Vector3::new(-20.0, -4.0, -20.0),
                    Vector3::new(40.0, 12.0, 40.0),
                ));
                p.set_emitting(false);
                p
            })
            .collect();
        let mut effects = Self {
            rain,
            dust,
            streaks,
            fall: Vector3::ZERO,
            clock: 0.0,
            lens: Lens::new(parent),
        };
        effects.follow(car);
        effects
    }

    /// Dust and spray come from the rear wheels of this car.
    pub fn follow(&mut self, car: &mut Car) {
        let wheels = car.params.wheels();
        let rear: Vec<_> = wheels.iter().filter(|w| w[1] > 0.0).collect();
        let low = car.shape.ground + 0.10;
        for (p, [x, back, _]) in self.dust.iter_mut().zip(rear.into_iter().cycle()) {
            if let Some(mut before) = p.get_parent() {
                before.remove_child(&*p);
            }
            p.set_position(Vector3::new(*x, low, back + 0.2));
            car.node().add_child(&*p);
        }
    }

    /// `motion` is the speed of the camera, which slants the streaks. `lens`
    /// says whether nothing shields the camera itself.
    #[expect(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        rain: f32,
        wet: f32,
        off_road: f32,
        speed: f32,
        motion: Vector3,
        lens: bool,
        dt: f32,
    ) {
        self.rain.set_visible(rain > 0.02);
        if let Some(mut multi) = self.rain.get_multimesh() {
            multi.set_visible_instance_count(
                (DROPS as f32 * (rain / HEAVIEST).clamp(0.0, 1.0)) as i32,
            );
        }
        // A storm drives the drops before it, in gusts.
        let gust = 0.8 + 0.2 * (self.clock * 0.9).sin() + 0.25 * (self.clock * 0.37).sin();
        self.clock = (self.clock + dt) % 3600.0;
        let slant = 0.13 + 0.9 * (rain - 1.0).max(0.0) * gust;
        let drift = Vector3::new(slant, -1.0, slant * 0.42) * FALL_M_S;
        // The pattern repeats, so the numbers stay small.
        self.fall += drift * dt;
        self.fall = Vector3::new(
            self.fall.x.rem_euclid(BOX.x),
            self.fall.y.rem_euclid(BOX.y),
            self.fall.z.rem_euclid(BOX.z),
        );
        if let Some(m) = &mut self.streaks {
            m.set_shader_parameter("drift", &drift.to_variant());
        }
        self.lens.update(rain, lens, (speed / 28.0).min(1.3), dt);
        let mut server = RenderingServer::singleton();
        server.global_shader_parameter_set("rain_fall", &self.fall.to_variant());
        server.global_shader_parameter_set("eye_motion", &motion.to_variant());

        let spray = smooth(6.0, 25.0, speed) * wet;
        let dust = smooth(2.0, 12.0, speed) * off_road * (1.0 - wet);
        let amount = spray.max(dust);
        let color = if dust > spray {
            Color::from_rgba(0.52, 0.40, 0.29, 0.55)
        } else {
            Color::from_rgba(0.78, 0.81, 0.84, 0.30)
        };
        for p in &mut self.dust {
            let emitting = amount > 0.03;
            if p.is_emitting() != emitting {
                p.set_emitting(emitting);
            }
            if emitting {
                p.set_amount_ratio(amount);
                p.set_instance_shader_parameter("tint", &color.to_variant());
            }
        }
    }
}

/// Puffs that rise a little, grow and fade.
fn puff() -> Gd<ParticleProcessMaterial> {
    use godot::classes::particle_process_material::{EmissionShape, Parameter};
    let mut m = ParticleProcessMaterial::new_gd();
    m.set_emission_shape(EmissionShape::SPHERE);
    m.set_emission_sphere_radius(0.14);
    m.set_direction(Vector3::new(0.0, 0.55, 1.0));
    m.set_spread(24.0);
    m.set_param_min(Parameter::INITIAL_LINEAR_VELOCITY, 1.2);
    m.set_param_max(Parameter::INITIAL_LINEAR_VELOCITY, 3.4);
    m.set_inherit_velocity_ratio(0.35);
    m.set_gravity(Vector3::new(0.0, -0.8, 0.0));
    m.set_param_min(Parameter::DAMPING, 0.8);
    m.set_param_max(Parameter::DAMPING, 1.8);
    m.set_param_min(Parameter::ANGLE, -180.0);
    m.set_param_max(Parameter::ANGLE, 180.0);
    m.set_param_min(Parameter::SCALE, 0.8);
    m.set_param_max(Parameter::SCALE, 1.7);
    let mut grow = Curve::new_gd();
    grow.add_point(Vector2::new(0.0, 0.22));
    grow.add_point(Vector2::new(1.0, 1.0));
    let mut size = CurveTexture::new_gd();
    size.set_curve(&grow);
    m.set_param_texture(Parameter::SCALE, &size);
    let mut fade = Gradient::new_gd();
    fade.set_colors(&PackedColorArray::from(&[
        Color::from_rgba(1.0, 1.0, 1.0, 0.9),
        Color::from_rgba(1.0, 1.0, 1.0, 0.0),
    ]));
    let mut ramp = GradientTexture1D::new_gd();
    ramp.set_gradient(&fade);
    m.set_color_ramp(&ramp);
    m
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
