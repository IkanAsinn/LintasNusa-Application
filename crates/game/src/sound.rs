//! Plays what the synthesizer computes.

use crate::own_horn::{self, OwnHorn};
use crate::synth::{OWN, RATE, Scene, Synth};
use godot::classes::{
    AudioStreamGenerator, AudioStreamGeneratorPlayback, AudioStreamPlayer, ProjectSettings,
};
use godot::prelude::*;

/// Long enough to bridge a slow frame, short enough to feel direct.
const BUFFER_SECONDS: f32 = 0.10;

pub struct Sound {
    player: Gd<AudioStreamPlayer>,
    synth: Synth,
    samples: Vec<[f32; 2]>,
    pub own_horn: OwnHorn,
    /// Seconds since the last look for its file.
    looked: f32,
    horn_version: Option<(&'static str, u64)>,
}

impl Sound {
    pub fn new(parent: &mut Gd<Node3D>) -> Self {
        let mut stream = AudioStreamGenerator::new_gd();
        stream.set_mix_rate(RATE);
        stream.set_buffer_length(BUFFER_SECONDS);
        let mut player = AudioStreamPlayer::new_alloc();
        player.set_name("Sound");
        player.set_stream(&stream);
        let volume: f64 = ProjectSettings::singleton()
            .get_setting_ex("lintas_nusa/audio/volume")
            .default_value(&0.8.to_variant())
            .done()
            .try_to()
            .unwrap_or(0.8);
        player.set_volume_linear(volume.clamp(0.0, 1.5) as f32);
        parent.add_child(&player);
        Self {
            player,
            synth: Synth::new(),
            samples: Vec::new(),
            own_horn: OwnHorn::default(),
            looked: 0.0,
            horn_version: None,
        }
    }

    /// The file may come while the game runs.
    fn look_for_own_horn(&mut self) {
        if self.own_horn != OwnHorn::Unread && self.looked < 1.0 {
            return;
        }
        self.looked = 0.0;
        let version = own_horn::version();
        if self.own_horn == OwnHorn::Unreadable && version == self.horn_version {
            return;
        }
        self.horn_version = version;
        self.own_horn = match own_horn::read() {
            Ok(sound) => {
                let seconds = sound.len() as f32 / RATE;
                self.synth.set_own_horn(sound);
                OwnHorn::Ready { seconds }
            }
            Err(trouble) => trouble,
        };
    }

    /// Call once per frame.
    pub fn update(&mut self, scene: &Scene, dt: f32) {
        self.looked += dt;
        if scene.horn_kind == OWN && !matches!(self.own_horn, OwnHorn::Ready { .. }) {
            self.look_for_own_horn();
        }
        if !self.player.is_playing() {
            self.player.play();
        }
        let playback = self
            .player
            .get_stream_playback()
            .and_then(|p| p.try_cast::<AudioStreamGeneratorPlayback>().ok());
        let Some(mut playback) = playback else { return };
        let free = playback.get_frames_available().max(0) as usize;
        self.samples.clear();
        self.samples.resize(free, [0.0; 2]);
        self.synth.fill(&mut self.samples, scene);
        let frames: PackedVector2Array = self
            .samples
            .iter()
            .map(|s| Vector2::new(s[0], s[1]))
            .collect();
        playback.push_buffer(&frames);
    }
}
