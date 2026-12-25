//! Motion blur of the whole picture, as a camera has it while its shutter is
//! open. The engine gives the way of every point since the last frame, the
//! shader smears along it. The player can turn it off.

use crate::drive_world::argument;
use godot::classes::compositor_effect::EffectCallbackType;
use godot::classes::file_access::ModeFlags;
use godot::classes::rendering_device::{
    DataFormat, SamplerFilter, SamplerRepeatMode, TextureSamples, TextureUsageBits, UniformType,
};
use godot::classes::{
    Compositor, CompositorEffect, FileAccess, ICompositorEffect, RdSamplerState, RdShaderFile,
    RdUniform, RenderData, RenderSceneBuffersRd, RenderingDevice, RenderingServer, ResourceLoader,
    UniformSetCacheRd, WorldEnvironment,
};
use godot::prelude::*;

const CHOICE: &str = "user://motion_blur.txt";
/// The shutter is open this long, whatever the frame rate. Films have 1/48,
/// which is hard to see at 50 km/h.
const EXPOSURE_S: f32 = 1.0 / 30.0;
/// In heights of the picture.
const LONGEST: f32 = 0.05;
/// Pixels, same as in the shader.
const TILE: i32 = 32;
/// More than this in one frame is a cut, not a movement.
const CUT_M: f32 = 4.0;
const CUT_RAD: f32 = 0.6;

/// The view of one frame.
#[derive(Clone, Copy)]
struct View {
    at: Transform3D,
    /// From a direction before the camera to the picture.
    lens: Vector2,
}

/// How a direction in the picture `now` turns into the one `before`, rows of a
/// matrix. None after a cut.
fn turn(before: View, now: View) -> Option<[Vector3; 3]> {
    let swing = before.at.basis.transposed() * now.at.basis;
    let ahead = swing.col_c();
    let turned = ahead.x.hypot(ahead.y).atan2(ahead.z);
    if (now.at.origin - before.at.origin).length() > CUT_M || turned.abs() > CUT_RAD {
        return None;
    }
    let unlens = Vector3::new(1.0 / now.lens.x, 1.0 / now.lens.y, 1.0);
    let rows = swing.rows;
    Some([
        rows[0] * unlens * before.lens.x,
        rows[1] * unlens * before.lens.y,
        rows[2] * unlens,
    ])
}

/// Made on the first frame that is drawn, never without a graphics card.
struct Tools {
    shader: Rid,
    pipeline: Rid,
    smooth: Rid,
    exact: Rid,
}

impl Tools {
    fn new(device: &mut Gd<RenderingDevice>) -> Option<Self> {
        let file = ResourceLoader::singleton().load("res://shaders/motion_blur.glsl")?;
        let code = file.try_cast::<RdShaderFile>().ok()?.get_spirv()?;
        let shader = device.shader_create_from_spirv(&code);
        if !shader.is_valid() {
            return None;
        }
        let pipeline = device.compute_pipeline_create(shader);
        let mut sampler = |filter| {
            let mut state = RdSamplerState::new_gd();
            state.set_min_filter(filter);
            state.set_mag_filter(filter);
            state.set_repeat_u(SamplerRepeatMode::CLAMP_TO_EDGE);
            state.set_repeat_v(SamplerRepeatMode::CLAMP_TO_EDGE);
            device.sampler_create(&state)
        };
        let (smooth, exact) = (
            sampler(SamplerFilter::LINEAR),
            sampler(SamplerFilter::NEAREST),
        );
        Some(Self {
            shader,
            pipeline,
            smooth,
            exact,
        })
    }
}

#[derive(GodotClass)]
#[class(base=CompositorEffect, init)]
struct MotionBlurEffect {
    tools: Option<Tools>,
    /// Said once, not on every frame.
    failed: bool,
    last: Option<View>,
    /// How far the origin of the world went since the last frame.
    shift: Vector3,
    #[init(val = 1.0 / 60.0)]
    frame_s: f32,
    base: Base<CompositorEffect>,
}

#[godot_api]
impl ICompositorEffect for MotionBlurEffect {
    fn render_callback(&mut self, _kind: i32, data: Option<Gd<RenderData>>) {
        if self.draw(data).is_none() && !self.failed {
            self.failed = true;
            godot_warn!("motion blur cannot be drawn on this renderer");
        }
    }
}

impl MotionBlurEffect {
    /// None when something is missing, not when there is nothing to blur.
    fn draw(&mut self, data: Option<Gd<RenderData>>) -> Option<()> {
        let data = data?;
        let scene = data.get_render_scene_data()?;
        let buffers = data.get_render_scene_buffers()?;
        let mut buffers = buffers.try_cast::<RenderSceneBuffersRd>().ok()?;
        let lens = scene.get_cam_projection();
        let now = View {
            at: scene.get_cam_transform(),
            lens: Vector2::new(lens.cols[0].x, lens.cols[1].y),
        };
        let shift = std::mem::take(&mut self.shift);
        let before = self.last.replace(now).map(|mut v| {
            v.at.origin += shift;
            v
        });
        let Some(turn) = before.and_then(|b| turn(b, now)) else {
            return Some(());
        };
        let size = buffers.get_internal_size();
        let velocity = buffers.get_velocity_layer(0);
        if size.x == 0 || size.y == 0 || !velocity.is_valid() {
            return Some(());
        }
        let mut device = RenderingServer::singleton().get_rendering_device()?;
        if self.tools.is_none() {
            self.tools = Some(Tools::new(&mut device)?);
        }
        let tools = self.tools.as_ref()?;
        // Freed by the engine together with the other buffers of the picture.
        let mut buffer = |name: &str, size: Vector2i| {
            if !buffers.has_texture("motion_blur", name) {
                let usage = TextureUsageBits::SAMPLING_BIT | TextureUsageBits::STORAGE_BIT;
                buffers.create_texture(
                    "motion_blur",
                    name,
                    DataFormat::R16G16B16A16_SFLOAT,
                    usage.ord() as u32,
                    TextureSamples::SAMPLES_1,
                    size,
                    1,
                    1,
                    true,
                    false,
                );
            }
            buffers.get_texture("motion_blur", name)
        };
        let up = |v: i32| (v + TILE - 1) / TILE;
        let tiles = Vector2i::new(up(size.x), up(size.y));
        let longest = buffer("longest", tiles);
        let blurred = buffer("blurred", size);
        let picture = buffers.get_color_layer(0);
        let depth = buffers.get_depth_layer(0);
        let open_for = EXPOSURE_S / self.frame_s.max(1e-3);
        device.draw_command_begin_label("Motion blur", Color::WHITE);
        let stages = [
            (0_i32, picture, longest, tiles),
            (1, picture, blurred, size),
            (2, blurred, picture, size),
        ];
        for (stage, from, to, area) in stages {
            let near = if stage == 0 { velocity } else { longest };
            let uniforms: Array<Gd<RdUniform>> = array![
                &sampled(0, tools.smooth, from),
                &sampled(1, tools.exact, velocity),
                &sampled(2, tools.exact, depth),
                &uniform(3, UniformType::IMAGE, &[to]),
                &sampled(4, tools.exact, near),
            ];
            let set = UniformSetCacheRd::get_cache(tools.shader, 0, &uniforms);
            let mut bytes = Vec::with_capacity(68);
            for row in turn {
                for v in [row.x, row.y, row.z, 0.0] {
                    bytes.extend(v.to_le_bytes());
                }
            }
            bytes.extend(size.x.to_le_bytes());
            bytes.extend(size.y.to_le_bytes());
            bytes.extend(open_for.to_le_bytes());
            bytes.extend(LONGEST.to_le_bytes());
            bytes.extend(stage.to_le_bytes());
            let list = device.compute_list_begin();
            device.compute_list_bind_compute_pipeline(list, tools.pipeline);
            device.compute_list_bind_uniform_set(list, set, 0);
            let bytes = PackedByteArray::from(bytes);
            device.compute_list_set_push_constant(list, &bytes, bytes.len() as u32);
            let groups = |v: i32| v.unsigned_abs().div_ceil(8);
            device.compute_list_dispatch(list, groups(area.x), groups(area.y), 1);
            device.compute_list_end();
        }
        device.draw_command_end_label();
        Some(())
    }
}

impl Drop for MotionBlurEffect {
    fn drop(&mut self) {
        let Some(tools) = self.tools.take() else {
            return;
        };
        if let Some(mut device) = RenderingServer::singleton().get_rendering_device() {
            // The pipeline goes with its shader.
            for rid in [tools.shader, tools.smooth, tools.exact] {
                device.free_rid(rid);
            }
        }
    }
}

fn uniform(binding: i32, kind: UniformType, ids: &[Rid]) -> Gd<RdUniform> {
    let mut uniform = RdUniform::new_gd();
    uniform.set_uniform_type(kind);
    uniform.set_binding(binding);
    for id in ids {
        uniform.add_id(*id);
    }
    uniform
}

fn sampled(binding: i32, sampler: Rid, texture: Rid) -> Gd<RdUniform> {
    uniform(
        binding,
        UniformType::SAMPLER_WITH_TEXTURE,
        &[sampler, texture],
    )
}

pub struct MotionBlur {
    effect: Gd<MotionBlurEffect>,
    /// What the player chose.
    pub on: bool,
}

impl MotionBlur {
    pub fn new(world: &mut Gd<WorldEnvironment>) -> Self {
        let mut effect = MotionBlurEffect::new_gd();
        effect.set_effect_callback_type(EffectCallbackType::POST_TRANSPARENT);
        effect.set_needs_motion_vectors(true);
        // --blur=on or off for one run, whatever was chosen before.
        let on = match argument("blur").as_deref() {
            Some("on") => true,
            Some("off") => false,
            _ => FileAccess::get_file_as_string(CHOICE).to_string().trim() != "off",
        };
        effect.set_enabled(on);
        let mut compositor = Compositor::new_gd();
        compositor.set_compositor_effects(&array![&effect.clone().upcast::<CompositorEffect>()]);
        world.set_compositor(&compositor);
        Self { effect, on }
    }

    pub fn switch(&mut self) {
        self.on = !self.on;
        if let Some(mut file) = FileAccess::open(CHOICE, ModeFlags::WRITE) {
            file.store_string(if self.on { "on" } else { "off" });
        }
    }

    /// `still` while the world stands, as in photo mode.
    pub fn update(&mut self, still: bool, dt: f32) {
        let used = self.on && !still;
        if self.effect.get_enabled() != used {
            self.effect.set_enabled(used);
            // What it saw last is too old.
            self.effect.bind_mut().last = None;
        }
        self.effect.bind_mut().frame_s = dt;
    }

    /// Everything moved with the origin of the world, which nobody sees.
    pub fn shift(&mut self, by: Vector3) {
        self.effect.bind_mut().shift += by;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(yaw: f32, x: f32) -> View {
        View {
            at: Transform3D::new(
                Basis::from_axis_angle(Vector3::UP, yaw),
                Vector3::new(x, 0.0, 0.0),
            ),
            lens: Vector2::new(1.0, 1.8),
        }
    }

    fn look(rows: [Vector3; 3], x: f32, y: f32) -> Vector2 {
        let ray = Vector3::new(x, y, -1.0);
        let was = Vector3::new(rows[0].dot(ray), rows[1].dot(ray), rows[2].dot(ray));
        Vector2::new(was.x / -was.z, was.y / -was.z)
    }

    #[test]
    fn a_still_camera_leaves_the_sky_sharp() {
        let rows = turn(view(0.7, 1.0), view(0.7, 1.4)).unwrap();
        let at = look(rows, 0.3, -0.6);
        assert!((at - Vector2::new(0.3, -0.6)).length() < 1e-5, "{at}");
    }

    /// Turning left, the middle of the picture was left of the middle before.
    #[test]
    fn a_turn_moves_the_sky_across_the_picture() {
        let rows = turn(view(0.0, 0.0), view(0.05, 0.0)).unwrap();
        let at = look(rows, 0.0, 0.0);
        assert!(
            (at.x + 0.05_f32.tan()).abs() < 1e-4 && at.y.abs() < 1e-5,
            "{at}"
        );
    }

    #[test]
    fn a_cut_is_no_movement() {
        assert!(turn(view(0.0, 0.0), view(0.0, 9.0)).is_none());
        assert!(turn(view(0.0, 0.0), view(3.0, 0.0)).is_none());
        assert!(turn(view(0.0, 0.0), view(-1.0, 0.0)).is_none());
    }
}
