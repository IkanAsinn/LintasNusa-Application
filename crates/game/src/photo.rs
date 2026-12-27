//! Photo mode: time stands still, the camera flies around the player.

use crate::controls::Inputs;
use crate::drive_world::Drive;
use crate::interlude::Shot;
use crate::lang::{fill, tr};
use geo::WorldPos;
use glam::{Quat, Vec3};
use godot::classes::image::Format;
use godot::classes::os::SystemDir;
use godot::classes::{
    Camera3D, CameraAttributesPractical, DirAccess, Os, PhysicsServer3D, Time, Viewport,
};
use godot::prelude::*;

/// The camera stays this near, where the world is complete.
const LEASH: f32 = 45.0;
const ABOVE_GROUND: f64 = 0.25;
const FILTERS: [(&str, [f32; 3]); 6] = [
    ("Asli", [1.0, 1.0, 1.0]),
    ("Cerah ceria", [1.06, 1.08, 1.25]),
    ("Pudar", [1.08, 0.86, 0.72]),
    ("Dramatis", [0.94, 1.28, 0.85]),
    ("Hitam putih", [1.0, 1.15, 0.0]),
    ("Norak", [1.05, 1.15, 1.9]),
];

pub struct Photo {
    shot: Shot,
    /// What the picture is about.
    around: WorldPos,
    filter: usize,
    blur: bool,
    /// Frames until the picture is taken, after the HUD has gone.
    countdown: Option<u8>,
    pub saved: String,
}

/// Brightness, contrast and saturation of the scene without a filter.
pub const PLAIN: [f32; 3] = [1.0, 1.06, 0.98];

impl Photo {
    pub fn new(shot: Shot, around: WorldPos) -> Self {
        Self {
            shot,
            around,
            filter: 0,
            blur: false,
            countdown: None,
            saved: String::new(),
        }
    }

    pub fn is_shooting(&self) -> bool {
        self.countdown.is_some()
    }

    pub fn shot(&self) -> Shot {
        self.shot
    }

    pub fn caption(&self) -> String {
        let millimetres = 12.0 / (self.shot.fov.to_radians() / 2.0).tan();
        let blur = if self.blur { tr("buram") } else { tr("tajam") };
        fill(
            "{}  |  lensa {} mm  |  latar {}",
            &[&tr(FILTERS[self.filter].0), &millimetres.round(), &blur],
        )
    }

    pub fn grading(&self) -> [f32; 3] {
        let f = FILTERS[self.filter].1;
        std::array::from_fn(|i| PLAIN[i] * f[i])
    }

    fn fly(&mut self, inputs: &mut Inputs, ground: impl Fn(WorldPos) -> Option<f64>, dt: f32) {
        let s = &mut self.shot;
        let calm = (s.fov / 62.0).min(1.0);
        let [right, up] = inputs.look_on_foot(dt);
        s.yaw = (s.yaw + right * calm).rem_euclid(std::f32::consts::TAU);
        s.pitch = (s.pitch + up * calm).clamp(-1.5, 1.5);
        s.fov = (s.fov * (1.0 - 0.9 * inputs.zoom(dt))).clamp(8.0, 95.0);

        let [aside, along, rise] = inputs.fly();
        let q = Quat::from_rotation_y(-s.yaw) * Quat::from_rotation_x(s.pitch);
        let fast = if inputs.held("photo_fast") { 4.0 } else { 1.0 };
        let by = (q * Vec3::new(aside, 0.0, -along) + Vec3::Y * rise) * 3.2 * fast * dt;
        let from = self.around;
        let mut offset = Vec3::new(
            (s.eye.east - from.east) as f32,
            (s.eye.up - from.up) as f32,
            (from.north - s.eye.north) as f32,
        );
        offset = (offset + by).clamp_length_max(LEASH);
        s.eye = WorldPos::new(
            from.east + f64::from(offset.x),
            from.north - f64::from(offset.z),
            from.up + f64::from(offset.y),
        );
        if let Some(h) = ground(s.eye) {
            s.eye.up = s.eye.up.max(h + ABOVE_GROUND);
        }
    }

    /// Sharp where the subject is, soft before and behind it.
    pub fn focus(&self, camera: &mut Gd<Camera3D>) {
        if !self.blur {
            camera.set_attributes(Gd::null_arg());
            return;
        }
        let d = {
            let (a, b) = (self.shot.eye, self.around);
            let flat = a.plane().distance(b.plane());
            (flat.hypot(a.up - b.up) as f32).max(1.0)
        };
        let mut lens = CameraAttributesPractical::new_gd();
        lens.set_dof_blur_far_enabled(true);
        lens.set_dof_blur_far_distance(d + 2.5);
        lens.set_dof_blur_far_transition(d * 1.6);
        lens.set_dof_blur_near_enabled(d > 4.0);
        lens.set_dof_blur_near_distance((d - 3.0).max(0.5));
        lens.set_dof_blur_near_transition(1.5);
        lens.set_dof_blur_amount(0.10);
        camera.set_attributes(&lens);
    }
}

/// Saves what was drawn last, and says where.
fn save(viewport: &Gd<Viewport>) -> Result<String, String> {
    let mut image = viewport
        .get_texture()
        .and_then(|t| t.get_image())
        .filter(|i| !i.is_empty())
        .ok_or(tr("tidak ada gambar"))?;
    image.convert(Format::RGB8);
    let pictures = Os::singleton()
        .get_system_dir(SystemDir::PICTURES)
        .to_string();
    let stamp = Time::singleton()
        .get_datetime_string_from_system()
        .to_string()
        .replace([':', 'T'], "-");
    let own = Os::singleton().get_user_data_dir().to_string();
    // Not every computer has a folder for pictures.
    for folder in [pictures, own].iter().filter(|f| !f.is_empty()) {
        let folder = format!("{folder}/Lintas Nusa");
        if DirAccess::make_dir_recursive_absolute(&folder) != godot::global::Error::OK {
            continue;
        }
        let path = (1..)
            .map(|n| format!("{folder}/lintas-nusa-{stamp}-{n}.png"))
            .find(|p| !std::path::Path::new(p).exists())
            .unwrap_or_default();
        if image.save_png(&path) == godot::global::Error::OK {
            return Ok(path);
        }
    }
    Err(tr("folder tidak bisa ditulis").into())
}

impl Drive {
    pub fn start_photo(&mut self) {
        let t = 1.0;
        let shot = self
            .free_shot(t)
            .unwrap_or_else(|| self.camera.shot(self.origin.origin()));
        let mut around = self.player_position();
        around.up += 0.3;
        self.outing.photo = Some(Photo::new(shot, around));
        self.outing.big_map = false;
        self.inputs.vibrate(0.0, 0.0);
        self.inputs.walk(true);
        self.car.freeze(true);
        // Others are moved by physics and would roll on.
        PhysicsServer3D::singleton().set_active(false);
    }

    fn end_photo(&mut self) {
        self.outing.photo = None;
        self.camera.clear_lens();
        self.inputs.walk(self.outing.walker.is_some());
        self.car.freeze(false);
        PhysicsServer3D::singleton().set_active(true);
    }

    /// Once per drawn frame.
    pub fn use_photo(&mut self, viewport: Option<Gd<Viewport>>, dt: f32) {
        let Some(mut p) = self.outing.photo.take() else {
            return;
        };
        match p.countdown {
            Some(0) => {
                p.countdown = None;
                p.saved = match viewport.as_ref().map(save) {
                    Some(Ok(path)) => fill("Foto disimpan: {}", &[&path]),
                    Some(Err(why)) => fill("Foto tidak tersimpan, {}.", &[&why]),
                    None => tr("Foto tidak tersimpan.").into(),
                };
                self.outing.say(p.saved.clone());
            }
            Some(n) => p.countdown = Some(n - 1),
            None => {
                let streamer = &self.streamer;
                p.fly(
                    &mut self.inputs,
                    |at| streamer.ground_height(at.plane()),
                    dt,
                );
                if self.inputs.pressed("photo_filter") {
                    p.filter = (p.filter + 1) % FILTERS.len();
                }
                if self.inputs.pressed("photo_blur") {
                    p.blur = !p.blur;
                }
                if self.inputs.pressed("photo_shoot") {
                    // Two frames, so the last one was drawn without the HUD.
                    p.countdown = Some(2);
                }
            }
        }
        self.camera.focus(&p);
        let done = self.inputs.pressed("photo_close") && !p.is_shooting();
        self.outing.photo = Some(p);
        if done {
            self.end_photo();
        }
    }
}
