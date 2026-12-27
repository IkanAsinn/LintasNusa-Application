//! A horn from a sound file of the player: `klakson.mp3`, `.ogg` or `.wav` in
//! the folder where the game keeps its settings. It never leaves that computer.

use crate::lang::{fill, tr};
use crate::synth::RATE;
use godot::classes::{
    AudioServer, AudioStream, AudioStreamMp3, AudioStreamOggVorbis, AudioStreamWav, DisplayServer,
    FileAccess, Os, ProjectSettings,
};
use godot::prelude::*;

const FILES: [&str; 3] = [
    "user://klakson.mp3",
    "user://klakson.ogg",
    "user://klakson.wav",
];
/// Longer ones are cut.
const LONGEST_S: f32 = 30.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum OwnHorn {
    /// Nobody asked for it yet.
    #[default]
    Unread,
    Missing,
    Unreadable,
    Ready {
        seconds: f32,
    },
}

impl OwnHorn {
    /// What the garage says about it.
    pub fn describe(self) -> String {
        match self {
            Self::Unread => tr("Klakson sendiri").into(),
            Self::Missing => tr("Klakson sendiri (belum ada file)").into(),
            Self::Unreadable => tr("Klakson sendiri (file tidak terbaca)").into(),
            Self::Ready { seconds } => fill(
                "Klakson sendiri ({} detik)",
                &[&format!("{:.0}", seconds.max(1.0))],
            ),
        }
    }
}

/// Which file there is and when it was last changed. Reading one takes long, so
/// a broken one is only tried again once this is different.
pub fn version() -> Option<(&'static str, u64)> {
    let path = FILES.into_iter().find(|p| FileAccess::file_exists(*p))?;
    Some((path, FileAccess::get_modified_time(path)))
}

/// The sound at the rate of the synthesizer, or why there is none.
pub fn read() -> Result<Vec<f32>, OwnHorn> {
    let path = FILES.into_iter().find(|p| FileAccess::file_exists(*p));
    let path = path.ok_or(OwnHorn::Missing)?;
    let stream: Option<Gd<AudioStream>> = match path.rsplit('.').next() {
        Some("mp3") => AudioStreamMp3::load_from_file(path).map(Gd::upcast),
        Some("ogg") => AudioStreamOggVorbis::load_from_file(path).map(Gd::upcast),
        _ => AudioStreamWav::load_from_file(path).map(Gd::upcast),
    };
    let sound = stream.map(decode).unwrap_or_default();
    prepare(sound).ok_or(OwnHorn::Unreadable)
}

/// Opens the folder where the file belongs.
pub fn show_folder() {
    if DisplayServer::singleton().get_name() != "headless" {
        let folder = ProjectSettings::singleton().globalize_path("user://");
        Os::singleton().shell_open(&folder);
    }
}

/// Everything in it as one channel at [`RATE`].
fn decode(mut stream: Gd<AudioStream>) -> Vec<f32> {
    const PART: usize = 4096;
    let Some(mut playback) = stream.instantiate_playback() else {
        return Vec::new();
    };
    let rate = AudioServer::singleton().get_mix_rate();
    let mut sound: Vec<f32> = Vec::new();
    playback.start();
    while playback.is_playing() && (sound.len() as f32) < (LONGEST_S + 5.0) * rate {
        let part = playback.mix_audio(1.0, PART as i32);
        sound.extend(part.as_slice().iter().map(|v| (v.x + v.y) / 2.0));
        if part.len() < PART {
            break;
        }
    }
    let count = (sound.len() as f32 * RATE / rate) as usize;
    let at = |i: usize| sound.get(i).copied().unwrap_or(0.0);
    (0..count)
        .map(|i| {
            let place = i as f64 * f64::from(rate) / f64::from(RATE);
            let (a, b) = (at(place as usize), at(place as usize + 1));
            a + (b - a) * place.fract() as f32
        })
        .collect()
}

/// Without the silence around it, and as loud as other horns.
fn prepare(mut sound: Vec<f32>) -> Option<Vec<f32>> {
    let peak = sound.iter().fold(0.0f32, |all, v| all.max(v.abs()));
    if !(0.001..f32::INFINITY).contains(&peak) {
        return None;
    }
    let loud = |v: &f32| v.abs() > 0.02 * peak;
    let end = sound.iter().rposition(loud)? + 1;
    sound.truncate(end);
    let start = sound.iter().position(loud)?;
    sound.drain(..start);
    sound.truncate((LONGEST_S * RATE) as usize);
    for v in &mut sound {
        *v *= 0.85 / peak;
    }
    Some(sound)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_around_a_horn_is_cut() {
        let mut sound = vec![0.0; 1000];
        sound.extend((0..500).map(|i| if i % 2 == 0 { 0.2 } else { -0.1 }));
        sound.extend([0.001; 700]);
        let ready = prepare(sound).unwrap();
        assert_eq!(ready.len(), 500);
        assert_eq!(ready[0], 0.85);

        assert_eq!(prepare(vec![0.0; 400]), None);
        assert_eq!(prepare(Vec::new()), None);
        let long = prepare(vec![0.5; 60 * RATE as usize]).unwrap();
        assert_eq!(long.len(), (LONGEST_S * RATE) as usize);
    }
}
