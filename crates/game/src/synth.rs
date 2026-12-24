//! All sounds of the drive. Engines of cars, bus horns, air brakes and turbos
//! are recordings; tyres, wind, rain, wipers, motorcycles, and the birds and
//! crickets outside are computed. No Godot here, so the sound can be tested by
//! itself.

use std::f32::consts::{PI, TAU};
use std::sync::LazyLock;

pub const RATE: f32 = 44_100.0;

/// What an engine is like, for the ear.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motor {
    pub cylinders: u8,
    pub diesel: bool,
    pub turbo: bool,
    /// Compressed air works the brakes and helps the clutch.
    pub air_brakes: bool,
    /// Swept volume in litres.
    pub litres: f32,
    pub max_rpm: f32,
}

impl Default for Motor {
    fn default() -> Self {
        Self {
            cylinders: 4,
            diesel: true,
            turbo: true,
            air_brakes: false,
            litres: 2.4,
            max_rpm: 4300.0,
        }
    }
}

/// Others that can be heard at the same time.
pub const PASSING: usize = 3;

/// Somebody else on the road.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Passing {
    /// 0 for nobody.
    pub id: u32,
    pub motor: Motor,
    pub rpm: f32,
    pub load: f32,
    pub brake: f32,
    pub gear: u8,
    pub speed: f32,
    /// How loud the distance leaves it.
    pub gain: f32,
    /// From -1, left, to 1, right.
    pub pan: f32,
    /// Metres per second towards the listener.
    pub approach: f32,
    pub horn: bool,
    /// As [`Scene::horn_kind`].
    pub horn_kind: u8,
    pub heavy: bool,
}

/// What can be heard right now. Shares run from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Scene {
    pub motor: Motor,
    pub rpm: f32,
    /// How hard the engine pulls.
    pub load: f32,
    /// How hard the foot is on the brake.
    pub brake: f32,
    /// Any number that differs from gear to gear.
    pub gear: u8,
    pub parking_brake: bool,
    /// Metres per second, never negative.
    pub speed: f32,
    /// How close the tyres are to sliding.
    pub squeal: f32,
    pub off_road: f32,
    pub wet: f32,
    pub rain: f32,
    pub night: f32,
    /// 1 in the cabin, 0 behind the car.
    pub inside: f32,
    pub horn: bool,
    /// An option of the slot `Horn`: 0 standard, 2 a ship, 3 a duck, and the
    /// rest are tunes of a bus.
    pub horn_kind: u8,
    /// Open exhaust pipes, from 0 to 1.
    pub loud: f32,
    /// 0 to 1 over one pass of the wipers.
    pub wiper: f32,
    /// Height above the sea shore: waves are only heard close to it.
    pub shore: f32,
    /// Running tap, from 0 to 1.
    pub water: f32,
    /// Goes up with every footstep.
    pub steps: u32,
    /// Footsteps on earth and grass instead of a hard floor.
    pub soft: f32,
    /// Diesels of a ship, from 0 to 1.
    pub ship: f32,
    pub ship_horn: bool,
    /// Goes up with every clap of thunder, and how far it came, in metres.
    pub claps: u32,
    pub clap_distance: f32,
    pub others: [Passing; PASSING],
}

/// Second-order filter.
#[derive(Clone, Copy, Debug, Default)]
struct Filter {
    b: [f32; 3],
    a: [f32; 2],
    z: [f32; 2],
}

impl Filter {
    fn new(kind: Kind, frequency: f32, q: f32) -> Self {
        let mut f = Self::default();
        f.tune(kind, frequency, q);
        f
    }

    fn tune(&mut self, kind: Kind, frequency: f32, q: f32) {
        let w = TAU * (frequency / RATE).clamp(1e-4, 0.45);
        let (sin, cos) = w.sin_cos();
        let alpha = sin / (2.0 * q);
        let b = match kind {
            Kind::Low => [(1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0],
            Kind::High => [(1.0 + cos) / 2.0, -1.0 - cos, (1.0 + cos) / 2.0],
            Kind::Band => [alpha, 0.0, -alpha],
        };
        let a0 = 1.0 + alpha;
        self.b = b.map(|v| v / a0);
        self.a = [-2.0 * cos / a0, (1.0 - alpha) / a0];
    }

    fn run(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Low,
    High,
    Band,
}

struct Noise(u32);

impl Noise {
    /// White, from -1 to 1.
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    /// From 0 to 1.
    fn share(&mut self) -> f32 {
        self.next() * 0.5 + 0.5
    }
}

/// Every firing rings the block, the exhaust and the injectors, and no two
/// cylinders sound quite the same.
struct Engine {
    recorded: Recorded,
    motor: Motor,
    /// In firings; one cycle has one per cylinder.
    phase: f32,
    hit: f32,
    hiss: f32,
    exhaust: [Filter; 3],
    clatter: [Filter; 2],
    muffle: Filter,
    spool: f32,
    /// Seconds into the recorded whistle.
    whistle: f32,
    /// Seconds into the flutter, and how loud it is.
    flutter: (f32, f32),
    pulled: f32,
}

impl Engine {
    const CYLINDERS: [f32; 8] = [1.0, 0.86, 0.95, 0.80, 0.97, 0.84, 0.92, 0.88];

    fn new(motor: Motor) -> Self {
        // Small cylinders and short pipes ring higher.
        let one = motor.litres / f32::from(motor.cylinders.max(1));
        let pitch = (0.6 / one).powf(0.30) * if motor.diesel { 1.0 } else { 1.12 };
        Self {
            motor,
            recorded: Recorded::new(motor),
            phase: 0.0,
            hit: 0.0,
            hiss: 0.0,
            exhaust: [(78.0, 2.2), (165.0, 2.8), (340.0, 2.4)]
                .map(|(f, q)| Filter::new(Kind::Band, f * pitch, q)),
            clatter: [(1250.0, 3.5), (2700.0, 4.0)].map(|(f, q)| Filter::new(Kind::Band, f, q)),
            muffle: Filter::new(Kind::Low, 1200.0, 0.7),
            spool: 0.0,
            whistle: 0.0,
            flutter: (f32::MAX, 0.0),
            pulled: 0.0,
        }
    }

    fn next_recorded(&mut self, s: &Scene, firing: f32, share: f32, noise: &mut Noise) -> f32 {
        let motor = self.motor;
        let boost = s.load * ((share - 0.26) / 0.42).clamp(0.0, 1.0);
        let boost = if motor.turbo { boost } else { 0.0 };
        self.spool += (boost - self.spool) * (1.2 / RATE);
        let turbo = self.turbo(s.load);
        let body = self.recorded.next(firing, noise);
        // With the throttle closed the engine is softer and duller.
        let bright = 3200.0 + 5000.0 * s.load + 3500.0 * share + 3000.0 * s.loud;
        self.muffle
            .tune(Kind::Low, bright * (1.0 - 0.72 * s.inside), 0.7);
        let loud = 0.30 + 0.42 * s.load + 0.34 * share;
        let open = 1.0 + 0.55 * s.loud * (0.4 + 0.6 * s.load);
        let quiet = if motor.diesel { 1.0 } else { 1.15 };
        let out = self.muffle.run(body) * loud * open * quiet;
        (out + turbo * (1.0 - 0.35 * s.inside)) * (1.0 - 0.45 * s.inside)
    }

    /// The turbo as recorded: a whistle that rises with the pressure, and the
    /// flutter of the air that has nowhere to go when the throttle closes.
    fn turbo(&mut self, load: f32) -> f32 {
        // A diesel lives from its turbo; large ones turn slower.
        let (strength, top) = match (self.motor.diesel, self.motor.litres) {
            (true, litres) if litres > 4.0 => (0.17, 4300.0),
            (true, _) => (0.12, 5600.0),
            (false, _) => (0.10, 6800.0),
        };
        self.pulled += (load - self.pulled) * (4.0 / RATE);
        if self.pulled - load > 0.30 && self.spool > 0.30 && self.flutter.0 > 1.5 {
            self.flutter = (0.0, 0.18 + strength * (0.3 + self.spool));
            self.pulled = load;
        }
        if self.spool < 0.02 && self.flutter.0 > 1.5 {
            return 0.0;
        }
        let tone = top * (0.45 + 0.55 * self.spool);
        let long = clips::WHISTLE.seconds();
        self.whistle = (self.whistle + tone / clips::WHISTLE_HZ / RATE) % long;
        let whistle = clips::WHISTLE.at(self.whistle) * self.spool * self.spool * strength;
        // Large wheels beat slower.
        let pace = if self.motor.litres > 4.0 { 0.70 } else { 0.88 };
        self.flutter.0 = (self.flutter.0 + pace / RATE).min(9.0);
        whistle + clips::FLUTTER.at(self.flutter.0) * self.flutter.1
    }

    fn next(&mut self, s: &Scene, noise: &mut Noise) -> f32 {
        if s.rpm < 100.0 {
            return 0.0;
        }
        if s.motor != self.motor {
            *self = Self::new(s.motor);
        }
        let motor = self.motor;
        let count = f32::from(motor.cylinders.max(1));
        let firing = s.rpm / 60.0 * count / 2.0;
        let share = (s.rpm / motor.max_rpm).min(1.1);
        // The engine of a motorcycle is computed, larger ones are recordings.
        if motor.litres > 1.2 {
            return self.next_recorded(s, firing, share, noise);
        }
        let next = self.phase + firing / RATE;
        let fires = next.floor() != self.phase.floor();
        self.phase = next % count;
        if fires {
            let own = Self::CYLINDERS[self.phase as usize % 8];
            let own = if motor.diesel { own } else { own * 0.3 + 0.7 };
            let strength = own * (0.94 + 0.12 * noise.share());
            self.hit = strength * (0.55 + 0.75 * s.load);
            self.hiss = strength * (0.35 + 0.35 * s.load) * if motor.diesel { 1.0 } else { 0.22 };
        }
        // Pressure falls over a share of the cycle, so the tone follows the rpm.
        self.hit *= 1.0 - (firing * 3.2 / RATE).min(0.5);
        self.hiss *= 1.0 - 900.0 / RATE;
        let push = self.hit * (1.0 + 0.25 * noise.next());
        let [low, middle, high] = &mut self.exhaust;
        let body = low.run(push) * 3.6 + middle.run(push) * 2.3 + high.run(push) * (0.8 + s.load);
        let tick = self.hiss * noise.next();
        let [a, b] = &mut self.clatter;
        let clatter = a.run(tick) * 1.1 + b.run(tick) * 0.7;
        // Shaking of the whole engine at once and twice per turn.
        let turn = self.phase / count * 2.0 * TAU;
        let rough = (4.0 / count).min(2.0) * if motor.diesel { 1.0 } else { 0.5 };
        let shake = ((turn * 2.0).sin() * 0.20 + turn.sin() * 0.06) * rough;

        let boost = s.load * ((share - 0.26) / 0.42).clamp(0.0, 1.0);
        let boost = if motor.turbo { boost } else { 0.0 };
        self.spool += (boost - self.spool) * (1.2 / RATE);
        let whistle = self.turbo(s.load);

        // A petrol engine opens up as it turns faster.
        let bright = 2600.0 + if motor.diesel { 0.0 } else { 2400.0 * share };
        self.muffle.tune(
            Kind::Low,
            bright - bright * 0.73 * s.inside + 500.0 * s.load,
            0.7,
        );
        let loud = 0.42 + 0.34 * s.load + 0.11 * share;
        let open = 1.0 + 0.55 * s.loud * (0.4 + 0.6 * s.load);
        let bark = body * (1.0 + 0.9 * s.loud);
        (self.muffle.run(bark + clatter + shake) + whistle) * loud * open * (1.0 - 0.45 * s.inside)
    }
}

/// An engine played from recordings of a real one.
///
/// The recordings speed up and slow down, and every engine cycle in them is
/// marked. One is played on for as long as it was made at nearly the wanted
/// speed, a little faster or slower to fit exactly. Then another place takes
/// over, at the same point of the cycle.
struct Recorded {
    family: Family,
    voices: [Voice; 2],
    /// The one that is taking over or has taken over.
    leads: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    SmallDiesel,
    LargeDiesel,
    FourCylinders,
    SixCylinders,
}

#[derive(Clone, Copy, Default)]
struct Voice {
    cycle: usize,
    /// Share of the cycle that has been played.
    phase: f32,
    /// Cycles it has played.
    age: f32,
    level: f32,
}

struct Cycle {
    /// Sample where it begins, and how many it lasts.
    from: f64,
    long: f32,
    cylinders: f32,
    /// How many more follow in the recording.
    more: usize,
    /// Which piece of a recording it is from.
    piece: usize,
}

impl Cycle {
    fn firing(&self) -> f32 {
        self.cylinders * ENGINES_RATE / self.long
    }
}

/// Real engines; see `ASSETS.md`. The text has a line for each piece of the
/// sound: family, cylinders, and the samples where its cycles begin.
static ENGINES: &[u8] = include_bytes!("../assets/engines.wav");
const ENGINES_RATE: f32 = 24_000.0;

static CYCLES: LazyLock<[Vec<Cycle>; 4]> = LazyLock::new(|| {
    let mut families = [const { Vec::new() }; 4];
    for (piece, line) in include_str!("../assets/engines.txt").lines().enumerate() {
        let mut words = line.split(' ');
        let family = match words.next() {
            Some("small") => Family::SmallDiesel,
            Some("heavy") => Family::LargeDiesel,
            Some("four") => Family::FourCylinders,
            _ => Family::SixCylinders,
        };
        let numbers: Vec<f64> = words.map(|w| w.parse().expect("a number")).collect();
        let Some((&cylinders, starts)) = numbers.split_first() else {
            continue;
        };
        let last = starts.len().saturating_sub(2);
        for (i, w) in starts.windows(2).enumerate() {
            families[family as usize].push(Cycle {
                from: w[0],
                long: (w[1] - w[0]) as f32,
                cylinders: cylinders as f32,
                more: last - i,
                piece,
            });
        }
    }
    families
});

impl Recorded {
    /// Cycles over which one voice hands over to the other.
    const BLEND: f32 = 2.5;
    /// How far, as a share of its speed, a recording is bent before another
    /// place in it takes over.
    const BENT: f32 = 0.11;

    fn new(motor: Motor) -> Self {
        let family = match motor {
            Motor {
                diesel: false,
                cylinders,
                ..
            } => {
                if cylinders > 4 {
                    Family::SixCylinders
                } else {
                    Family::FourCylinders
                }
            }
            Motor { litres, .. } if litres > 4.0 => Family::LargeDiesel,
            _ => Family::SmallDiesel,
        };
        Self {
            family,
            voices: [Voice {
                age: -1.0,
                ..Voice::default()
            }; 2],
            leads: 0,
        }
    }

    /// Where a recording was made at nearly this speed, with enough of it left
    /// to play on. Each piece has its own colour, so it stays with one for as
    /// long as that fits.
    fn pick(&self, firing: f32, noise: &mut Noise) -> usize {
        let cycles = &CYCLES[self.family as usize];
        let now = cycles[self.voices[self.leads].cycle].piece;
        let away = |i: usize| {
            let other = if cycles[i].piece == now { 0.0 } else { 0.06 };
            let short = if cycles[i].more < 8 { 0.5 } else { 0.0 };
            (cycles[i].firing() / firing).ln().abs() + other + short
        };
        let nearest = (0..cycles.len()).map(away).fold(f32::MAX, f32::min);
        let near = |i: &usize| away(*i) < nearest + 0.05;
        let count = (0..cycles.len()).filter(near).count();
        let chosen = (noise.share() * count as f32) as usize;
        (0..cycles.len()).filter(near).nth(chosen).unwrap_or(0)
    }

    fn next(&mut self, firing: f32, noise: &mut Noise) -> f32 {
        let cycles = &CYCLES[self.family as usize];
        let now = self.voices[self.leads];
        let cycle = &cycles[now.cycle];
        let bent = (cycle.firing() / firing).ln().abs();
        let ends = cycle.more <= Self::BLEND.ceil() as usize;
        // Nothing may fit better, so no voice goes before it has fully come.
        if now.age > Self::BLEND + 1.0 && (ends || bent > Self::BENT) || now.age < 0.0 {
            let cycle = self.pick(firing, noise);
            self.leads = 1 - self.leads;
            self.voices[self.leads] = Voice {
                cycle,
                phase: now.phase,
                age: 0.0,
                level: 0.0,
            };
        }
        let mut out = 0.0;
        for (i, voice) in self.voices.iter_mut().enumerate() {
            let cycle = &cycles[voice.cycle];
            let step = firing / cycle.cylinders / RATE;
            let toward = if i == self.leads { step } else { -step };
            voice.level = (voice.level + toward / Self::BLEND).clamp(0.0, 1.0);
            voice.age += step;
            if voice.level > 0.0 {
                let at = cycle.from + f64::from(voice.phase * cycle.long);
                // Two cycles of an engine are neither the same nor strangers.
                out += between_samples(ENGINES, at) * voice.level.powf(0.75);
            }
            voice.phase += step;
            if voice.phase >= 1.0 {
                voice.phase -= 1.0;
                voice.cycle += usize::from(cycle.more > 0);
            }
        }
        out
    }
}

/// Thunder, near and far; see `ASSETS.md`.
static THUNDER: &[u8] = include_bytes!("../assets/thunder.wav");
const THUNDER_RATE: f32 = 22_050.0;
const THUNDER_CLOSE: [f32; 2] = [0.0, 9.05];
const THUNDER_FAR: [f32; 2] = [9.0954, 23.2954];

/// A clap that rolls away.
#[derive(Clone, Copy, Debug)]
struct Clap {
    /// Seconds since it was first heard.
    at: f32,
    /// Share of the sharp recording; the rest is the far one.
    close: f32,
    gain: f32,
    /// The air swallows the high tones on the way.
    air: Filter,
}

impl Clap {
    const SILENT: Self = Self {
        at: 99.0,
        close: 0.0,
        gain: 0.0,
        air: Filter {
            b: [0.0; 3],
            a: [0.0; 2],
            z: [0.0; 2],
        },
    };

    fn new(distance: f32) -> Self {
        let close = ((1500.0 - distance) / 1000.0).clamp(0.0, 1.0);
        Self {
            at: 0.0,
            close,
            gain: 1.0 / (0.55 + distance / 1500.0),
            air: Filter::new(Kind::Low, 5200.0 / (1.0 + distance / 700.0), 0.6),
        }
    }

    fn next(&mut self) -> f32 {
        let part = |[from, to]: [f32; 2]| {
            let t = from + self.at;
            if t < to {
                recorded(THUNDER, THUNDER_RATE, t)
            } else {
                0.0
            }
        };
        if self.at > THUNDER_FAR[1] - THUNDER_FAR[0] {
            return 0.0;
        }
        let raw = part(THUNDER_CLOSE) * self.close + part(THUNDER_FAR) * (1.0 - 0.4 * self.close);
        self.at += 1.0 / RATE;
        self.air.run(raw) * self.gain
    }
}

/// Compressed air that leaves the brakes, the clutch and the dryer of a bus or
/// truck. The sounds are recordings of real ones.
#[derive(Clone, Copy, Debug)]
struct Air {
    /// The hardest the pedal was pressed since it was last let go.
    pressed: f32,
    gear: u8,
    parked: bool,
    /// Share of a full tank.
    tank: f32,
    /// Whether the compressor is filling the tank.
    filling: bool,
    /// Turns the choice between two recordings.
    count: u32,
    /// What escapes now: the sound, seconds into it, and how loud.
    puffs: [Option<(&'static clips::Clip, f32, f32)>; 3],
}

impl Air {
    fn new(s: &Scene) -> Self {
        Self {
            pressed: s.brake,
            gear: s.gear,
            parked: s.parking_brake,
            tank: 0.95,
            filling: false,
            count: 0,
            puffs: [None; 3],
        }
    }

    fn puff(&mut self, clip: &'static clips::Clip, loud: f32) {
        let free = self.puffs.iter().position(Option::is_none);
        let oldest = || {
            let clock = |i: &usize| self.puffs[*i].map_or(0.0, |p| p.1);
            (0..self.puffs.len()).max_by(|a, b| clock(a).total_cmp(&clock(b)))
        };
        if let Some(slot) = free.or_else(oldest) {
            self.puffs[slot] = Some((clip, 0.0, loud));
        }
    }

    /// Call once per block. The compressor turns with the engine.
    fn watch(&mut self, s: &Scene, dt: f32) {
        self.pressed = self.pressed.max(s.brake);
        if self.pressed > 0.12 && s.brake < self.pressed * 0.4 {
            self.count += 1;
            let clip = if self.count.is_multiple_of(3) {
                &clips::DOUBLE
            } else {
                &clips::RELEASE
            };
            self.puff(clip, 0.25 + 0.75 * self.pressed.min(1.0));
            self.tank -= 0.03 + 0.05 * self.pressed;
            self.pressed = s.brake;
        }
        if s.gear != self.gear {
            self.gear = s.gear;
            self.puff(&clips::VALVE, 0.8);
            self.puff(&clips::DOUBLE, 0.4);
            self.tank -= 0.01;
        }
        if s.parking_brake != self.parked {
            self.parked = s.parking_brake;
            // Springs hold the wheels as soon as the air is gone.
            if self.parked {
                self.puff(&clips::DUMP, 1.0);
                self.tank -= 0.06;
            } else {
                self.puff(&clips::VALVE, 0.6);
            }
        }
        self.filling |= self.tank < 0.80;
        if self.filling && s.rpm > 100.0 {
            self.tank += dt * s.rpm / 1500.0 / 25.0;
            if self.tank >= 1.0 {
                (self.tank, self.filling) = (1.0, false);
                // The dryer blows out its water.
                self.puff(&clips::DUMP, 0.6);
            }
        }
    }

    fn next(&mut self, pitch: f32) -> f32 {
        let mut out = 0.0;
        for slot in &mut self.puffs {
            let Some((clip, clock, loud)) = slot else {
                continue;
            };
            out += clip.at(*clock) * *loud;
            *clock += pitch / RATE;
            if *clock >= clip.seconds() {
                *slot = None;
            }
        }
        out
    }
}

/// Air and turbo from recordings; see `ASSETS.md`.
mod clips {
    static SOUND: &[u8] = include_bytes!("../assets/air_turbo.wav");
    const SOUND_RATE: f32 = 32_000.0;

    /// A part of the file, in seconds.
    #[derive(Debug, PartialEq)]
    pub struct Clip {
        from: f32,
        to: f32,
    }

    const fn clip(from: f32, to: f32) -> Clip {
        Clip { from, to }
    }

    /// The parking brake of a truck.
    pub static DUMP: Clip = clip(0.0, 2.0);
    /// The pedal of a coach let go, twice.
    pub static RELEASE: Clip = clip(2.05, 3.23);
    pub static DOUBLE: Clip = clip(3.28, 4.2499);
    /// A valve of a truck: a knock and a short hiss.
    pub static VALVE: Clip = clip(4.2999, 4.9149);
    /// "Stututu": air that beats back against the wheel of the turbo.
    pub static FLUTTER: Clip = clip(4.9649, 5.3849);
    /// Goes round without a seam.
    pub static WHISTLE: Clip = clip(5.4349, 6.2849);
    /// Its tone when played as recorded.
    pub const WHISTLE_HZ: f32 = 10_500.0;

    impl Clip {
        pub fn seconds(&self) -> f32 {
            self.to - self.from
        }

        pub fn at(&self, t: f32) -> f32 {
            if t < 0.0 || t >= self.seconds() {
                return 0.0;
            }
            super::recorded(SOUND, SOUND_RATE, self.from + t)
        }
    }
}

/// Noise shaped by one filter, with its own source.
struct Rush {
    noise: Noise,
    filter: Filter,
    kind: Kind,
}

impl Rush {
    fn new(seed: u32, kind: Kind) -> Self {
        Self {
            noise: Noise(seed),
            filter: Filter::new(kind, 500.0, 0.7),
            kind,
        }
    }

    fn next(&mut self) -> f32 {
        let x = self.noise.next();
        self.filter.run(x)
    }
}

/// Everything that differs between the ears.
struct Side {
    road: Rush,
    rumble: Rush,
    spray: Rush,
    wind: Rush,
    rain: Rush,
    roof: Filter,
    waves: Rush,
    stones: Filter,
    leaves: Rush,
    /// Slow mean of the output.
    rest: f32,
}

impl Side {
    fn new(seed: u32) -> Self {
        Self {
            road: Rush::new(seed, Kind::Band),
            rumble: Rush::new(seed + 11, Kind::Low),
            spray: Rush::new(seed + 23, Kind::High),
            wind: Rush::new(seed + 37, Kind::Low),
            rain: Rush::new(seed + 51, Kind::High),
            roof: Filter::new(Kind::Band, 700.0, 1.6),
            waves: Rush::new(seed + 67, Kind::Low),
            stones: Filter::new(Kind::Band, 1500.0, 1.4),
            leaves: Rush::new(seed + 83, Kind::Band),
            rest: 0.0,
        }
    }

    fn tune(&mut self, s: &Scene) {
        let set = |r: &mut Rush, f: f32, q: f32| r.filter.tune(r.kind, f, q);
        set(&mut self.road, 420.0 + 9.0 * s.speed, 0.6);
        set(&mut self.rumble, 70.0 + 2.5 * s.speed, 0.8);
        set(&mut self.spray, 3200.0, 0.7);
        set(&mut self.wind, 160.0 + 22.0 * s.speed, 0.6);
        set(&mut self.rain, 2400.0 - 900.0 * s.inside, 0.7);
        set(&mut self.waves, 420.0, 0.7);
        set(&mut self.leaves, 2600.0, 0.5);
    }
}

/// One singing bird or insect: a tone that comes and goes.
struct Singer {
    base: f32,
    pan: f32,
    phase: f32,
    clock: f32,
    song: [f32; 4],
}

/// A real bus horn: 16-bit mono behind a header of 44 bytes. See `ASSETS.md`.
static TELOLET: &[u8] = include_bytes!("../assets/telolet.wav");
const TELOLET_RATE: f32 = 32_000.0;

enum Tune {
    /// Part of the recording, from silence to silence, in seconds.
    Played { from: f32, to: f32 },
    /// Our own, put together from single notes of the recording.
    Arranged {
        beats_per_second: f32,
        /// Semitones above the lowest horn, and beats.
        notes: &'static [(u8, f32)],
    },
}

/// The tune behind an option of the slot `Horn`.
fn tune_of(kind: u8) -> Option<&'static Tune> {
    const ROLLING: Tune = Tune::Played {
        from: 1.42,
        to: 3.62,
    };
    // What gave it its name: te, lo, let.
    const THREE: Tune = Tune::Played {
        from: 4.02,
        to: 4.88,
    };
    const STACCATO: Tune = Tune::Played {
        from: 9.17,
        to: 10.75,
    };
    const FAST: Tune = Tune::Played {
        from: 4.99,
        to: 6.38,
    };
    const LONG: Tune = Tune::Played {
        from: 10.84,
        to: 14.22,
    };
    const DANCE: Tune = Tune::Arranged {
        beats_per_second: 10.0,
        notes: &[
            (4, 3.0),
            (0, 3.0),
            (4, 2.0),
            (7, 3.0),
            (9, 3.0),
            (7, 2.0),
            (2, 3.0),
            (4, 3.0),
            (0, 2.0),
            (2, 2.0),
            (2, 2.0),
            (0, 4.0),
        ],
    };
    match kind {
        1 => Some(&ROLLING),
        4 => Some(&THREE),
        5 => Some(&STACCATO),
        6 => Some(&FAST),
        7 => Some(&LONG),
        8 => Some(&DANCE),
        _ => None,
    }
}

#[cfg(test)]
pub fn is_tune(kind: u8) -> bool {
    tune_of(kind).is_some()
}

impl Tune {
    /// Until it starts again.
    fn seconds(&self) -> f32 {
        match self {
            Self::Played { from, to } => to - from,
            Self::Arranged {
                beats_per_second,
                notes,
            } => notes.iter().map(|n| n.1).sum::<f32>() / beats_per_second,
        }
    }

    fn at(&self, t: f32) -> f32 {
        let t = t % self.seconds();
        match self {
            Self::Played { from, .. } => recorded(TELOLET, TELOLET_RATE, from + t),
            Self::Arranged {
                beats_per_second,
                notes,
            } => {
                let mut left = t;
                for (tone, beats) in *notes {
                    let long = beats / beats_per_second;
                    if left < long {
                        // Cut short without a click.
                        let fade = ((long - left) / 0.008).min(1.0);
                        return single_note(*tone, left) * fade;
                    }
                    left -= long;
                }
                0.0
            }
        }
    }
}

/// One horn for as long as it sounds in the recording. The highest ones are a
/// lower one played faster.
fn single_note(tone: u8, t: f32) -> f32 {
    const NOTES: [(u8, f32, f32); 3] = [(0, 11.22, 11.58), (2, 12.07, 12.44), (4, 11.67, 11.98)];
    let nearest = NOTES.iter().rfind(|n| n.0 <= tone).unwrap_or(&NOTES[0]);
    let &(own, from, to) = nearest;
    let at = from + t * 2f32.powf(f32::from(tone - own) / 12.0);
    if at < to {
        recorded(TELOLET, TELOLET_RATE, at)
    } else {
        0.0
    }
}

/// A recording at a time in seconds.
fn recorded(sound: &[u8], rate: f32, seconds: f32) -> f32 {
    between_samples(sound, f64::from(seconds * rate))
}

/// A recording at a sample or between two: 16-bit mono behind a header of 44
/// bytes.
fn between_samples(sound: &[u8], place: f64) -> f32 {
    let sample = |i: usize| {
        let at = 44 + 2 * i;
        let bytes = sound.get(at..at + 2);
        bytes.map_or(0.0, |b| {
            f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0
        })
    };
    let (a, b) = (sample(place as usize), sample(place as usize + 1));
    a + (b - a) * place.fract() as f32
}

/// The option of the slot `Horn` that plays a sound of the player.
pub const OWN: u8 = 9;

/// How long a horn sounds. One with a tune plays it to the end, however short
/// the button was pressed.
#[derive(Clone, Copy, Debug, Default)]
struct Blow {
    kind: u8,
    held: bool,
    /// Seconds since it began, as somebody hears it who rides along.
    clock: f32,
    until: f32,
}

impl Blow {
    /// `pitch` is above 1 for a horn that comes closer.
    fn next(&mut self, held: bool, kind: u8, pitch: f32) -> bool {
        if kind != self.kind {
            *self = Self::default();
        }
        if held && let Some(tune) = tune_of(kind) {
            let long = tune.seconds();
            self.until = ((self.clock / long).floor() + 1.0) * long;
        }
        let on = held || self.clock < self.until;
        self.go_on(on, held, kind, pitch)
    }

    /// For a sound that may be a whole song: it plays once, and another press
    /// stops it.
    fn next_own(&mut self, held: bool, seconds: f32) -> bool {
        if self.kind != OWN {
            *self = Self::default();
        }
        if held && !self.held {
            self.until = if self.clock > 0.0 {
                self.until.min(self.clock + FADE_S)
            } else {
                seconds
            };
        }
        self.go_on(self.clock < self.until, held, OWN, 1.0)
    }

    fn go_on(&mut self, on: bool, held: bool, kind: u8, pitch: f32) -> bool {
        let (clock, until) = if on {
            (self.clock + pitch / RATE, self.until)
        } else {
            (0.0, 0.0)
        };
        *self = Self {
            kind,
            held,
            clock,
            until,
        };
        on
    }
}

/// A sound of the player ends this softly.
const FADE_S: f32 = 0.03;

/// Engine, tyres and horn of somebody else.
struct Passer {
    now: Passing,
    engine: Engine,
    tyres: Rush,
    horn: [f32; 2],
    horn_level: f32,
    blow: Blow,
    air: Air,
}

impl Passer {
    fn new(seed: u32) -> Self {
        Self {
            now: Passing::default(),
            engine: Engine::new(Motor::default()),
            tyres: Rush::new(seed, Kind::Band),
            horn: [0.0; 2],
            horn_level: 0.0,
            blow: Blow::default(),
            air: Air::new(&Scene::default()),
        }
    }

    /// `to` is where the same vehicle is now, or nothing when it has left.
    fn approach(&mut self, to: Option<&Passing>, dt: f32) {
        let now = &mut self.now;
        let follow = |a: &mut f32, b: f32, seconds: f32| {
            *a += (b - *a) * (1.0 - (-dt / seconds).exp());
        };
        let Some(to) = to else {
            follow(&mut now.gain, 0.0, 0.08);
            now.horn = false;
            return;
        };
        follow(&mut now.gain, to.gain, 0.06);
        follow(&mut now.pan, to.pan, 0.05);
        follow(&mut now.rpm, to.rpm, 0.12);
        follow(&mut now.load, to.load, 0.2);
        follow(&mut now.speed, to.speed, 0.1);
        follow(&mut now.approach, to.approach.clamp(-60.0, 60.0), 0.08);
        now.brake = to.brake;
        now.gear = to.gear;
        if now.motor.air_brakes {
            let scene = Scene {
                rpm: now.rpm,
                brake: now.brake,
                gear: now.gear,
                ..Scene::default()
            };
            self.air.watch(&scene, dt);
        }
        now.horn = to.horn;
        // Nobody changes the tune halfway.
        if self.blow.clock == 0.0 {
            now.horn_kind = to.horn_kind;
        }
        let pitch = 343.0 / (343.0 - now.approach);
        let low = if now.heavy { 330.0 } else { 520.0 };
        let tone = (low + 11.0 * now.speed) * pitch;
        self.tyres.filter.tune(Kind::Band, tone, 0.55);
    }

    fn sample(&mut self, s: &Scene, noise: &mut Noise) -> [f32; 2] {
        let now = self.now;
        if now.gain < 0.003 {
            return [0.0; 2];
        }
        // Higher while it comes, lower once it has passed.
        let pitch = 343.0 / (343.0 - now.approach);
        let scene = Scene {
            motor: now.motor,
            rpm: now.rpm * pitch,
            load: now.load,
            inside: s.inside,
            ..Scene::default()
        };
        let engine = self.engine.next(&scene, noise) * if now.heavy { 0.85 } else { 0.42 };
        let pace = (now.speed / 25.0).min(1.4);
        let weight = if now.heavy { 1.5 } else { 1.0 };
        let tyres = self.tyres.next() * pace.powf(1.4) * weight * (0.62 + 0.5 * s.wet);
        let on = self.blow.next(now.horn, now.horn_kind, pitch);
        let blow = if on { 1.0 } else { 0.0 };
        self.horn_level += (blow - self.horn_level) / (0.012 * RATE);
        let mut horn = 0.0;
        if self.horn_level > 0.002 {
            if let Some(tune) = tune_of(now.horn_kind) {
                horn = tune.at(self.blow.clock) * 0.9;
            } else {
                let notes = if now.heavy {
                    [233.0, 294.0]
                } else {
                    [392.0, 494.0]
                };
                for (phase, tone) in self.horn.iter_mut().zip(notes) {
                    *phase = (*phase + tone * pitch / RATE).fract();
                    horn += ((*phase * TAU).sin() * 2.6).tanh() * 0.30;
                }
            }
        }
        let air = self.air.next(pitch) * 1.1;
        let sum =
            (engine + tyres + air + horn * self.horn_level) * now.gain * (1.0 - 0.62 * s.inside);
        [
            sum * (0.5 - 0.42 * now.pan).sqrt(),
            sum * (0.5 + 0.42 * now.pan).sqrt(),
        ]
    }
}

pub struct Synth {
    thunder: [Clap; 2],
    noise: Noise,
    engine: Engine,
    air: Air,
    passers: [Passer; PASSING],
    sides: [Side; 2],
    squeal: Filter,
    squeal_phase: f32,
    horn: [f32; 3],
    horn_level: f32,
    blow: Blow,
    horn_chord: [f32; 3],
    /// One channel at [`RATE`]; empty without a file.
    own_horn: Vec<f32>,
    birds: [Singer; 3],
    crickets: [Singer; 3],
    clock: f32,
    tap: [Filter; 2],
    drip: f32,
    foot: Filter,
    heel: Filter,
    footstep: f32,
    /// Phases of the diesels and the horn of a ship.
    hull: [f32; 6],
    hull_noise: Filter,
    ship_horn: f32,
    /// Follows the scene without steps.
    now: Scene,
}

impl Synth {
    pub fn new() -> Self {
        let singer = |base: f32, pan: f32, i: f32| Singer {
            base,
            pan,
            phase: 0.0,
            clock: i * 1.7,
            song: [0.0; 4],
        };
        Self {
            thunder: [Clap::SILENT; 2],
            noise: Noise(0x9E37_79B9),
            engine: Engine::new(Motor::default()),
            air: Air::new(&Scene::default()),
            passers: [31, 57, 83].map(Passer::new),
            sides: [Side::new(0x1234_5678), Side::new(0x0BAD_CAFE)],
            squeal: Filter::new(Kind::Band, 950.0, 6.0),
            squeal_phase: 0.0,
            horn: [0.0; 3],
            horn_level: 0.0,
            blow: Blow::default(),
            horn_chord: [0.0; 3],
            own_horn: Vec::new(),
            birds: [
                singer(2900.0, 0.25, 1.0),
                singer(3700.0, 0.80, 2.0),
                singer(2100.0, 0.55, 3.0),
            ],
            crickets: [
                singer(4300.0, 0.2, 1.0),
                singer(4720.0, 0.85, 2.0),
                singer(3900.0, 0.5, 3.0),
            ],
            clock: 0.0,
            tap: [(900.0, 1.2), (3100.0, 0.8)].map(|(f, q)| Filter::new(Kind::Band, f, q)),
            drip: 0.0,
            foot: Filter::new(Kind::Band, 1400.0, 0.8),
            heel: Filter::new(Kind::Low, 190.0, 1.0),
            footstep: 0.0,
            hull: [0.0; 6],
            hull_noise: Filter::new(Kind::Low, 95.0, 0.9),
            ship_horn: 0.0,
            now: Scene::default(),
        }
    }

    pub fn set_own_horn(&mut self, sound: Vec<f32>) {
        self.own_horn = sound;
    }

    /// Fills `out` with stereo samples.
    pub fn fill(&mut self, out: &mut [[f32; 2]], target: &Scene) {
        for block in out.chunks_mut(64) {
            self.approach(target, block.len() as f32 / RATE);
            let s = self.now;
            for side in &mut self.sides {
                side.tune(&s);
            }
            for sample in block {
                *sample = self.sample(&s);
            }
        }
    }

    fn approach(&mut self, to: &Scene, dt: f32) {
        let now = &mut self.now;
        let follow = |a: &mut f32, b: f32, seconds: f32| {
            *a += (b - *a) * (1.0 - (-dt / seconds).exp());
        };
        follow(&mut now.rpm, to.rpm, 0.03);
        follow(&mut now.load, to.load, 0.08);
        follow(&mut now.speed, to.speed, 0.10);
        follow(&mut now.squeal, to.squeal, 0.06);
        follow(&mut now.off_road, to.off_road, 0.08);
        follow(&mut now.wet, to.wet, 0.5);
        follow(&mut now.rain, to.rain, 0.5);
        follow(&mut now.night, to.night, 1.0);
        follow(&mut now.inside, to.inside, 0.10);
        follow(&mut now.shore, to.shore, 0.5);
        follow(&mut now.water, to.water, 0.25);
        follow(&mut now.ship, to.ship, 1.5);
        // Air needs a moment to make a pipe as long as this one speak.
        let blow = f32::from(u8::from(to.ship_horn));
        follow(&mut self.ship_horn, blow, 0.25);
        if now.steps != to.steps {
            now.steps = to.steps;
            now.soft = to.soft;
            self.footstep = 0.85 + 0.3 * self.noise.share();
            let tone = 1500.0 - 950.0 * to.soft + 300.0 * self.noise.next();
            self.foot.tune(Kind::Band, tone, 0.8);
        }
        for i in 0..PASSING {
            let here = |id: u32| to.others.iter().find(|o| o.id == id && id > 0);
            let id = self.passers[i].now.id;
            if here(id).is_none() && self.passers[i].now.gain < 0.004 {
                // Free again: takes somebody nobody else plays.
                let played = self.passers.each_ref().map(|p| p.now.id);
                let new = to
                    .others
                    .iter()
                    .find(|o| o.id > 0 && !played.contains(&o.id));
                let now = new.map_or(Passing::default(), |o| Passing { gain: 0.004, ..*o });
                self.passers[i].now = now;
                self.passers[i].air = Air::new(&Scene {
                    brake: now.brake,
                    gear: now.gear,
                    ..Scene::default()
                });
            }
            let to = here(self.passers[i].now.id);
            self.passers[i].approach(to, dt);
        }
        now.brake = to.brake;
        now.gear = to.gear;
        now.parking_brake = to.parking_brake;
        if now.motor != to.motor {
            // Getting in is not braking.
            self.air = Air::new(to);
        }
        now.motor = to.motor;
        if now.motor.air_brakes {
            self.air.watch(now, dt);
        }
        now.horn = to.horn;
        now.horn_kind = to.horn_kind;
        now.loud = to.loud;
        now.wiper = to.wiper;
        if to.claps != now.claps {
            // The one that has rolled longest makes room.
            let i = usize::from(self.thunder[1].at > self.thunder[0].at);
            self.thunder[i] = Clap::new(to.clap_distance);
        }
        now.claps = to.claps;
    }

    fn sample(&mut self, s: &Scene) -> [f32; 2] {
        self.clock = (self.clock + 1.0 / RATE) % 3600.0;
        let outside = 1.0 - 0.72 * s.inside;
        let pace = (s.speed / 28.0).min(1.4);

        let engine = self.engine.next(s, &mut self.noise);
        let mut passing = [0.0; 2];
        for p in &mut self.passers {
            let [left, right] = p.sample(s, &mut self.noise);
            passing[0] += left;
            passing[1] += right;
        }

        let sliding = ((s.squeal - 0.80) / 0.25).clamp(0.0, 1.0) * (s.speed / 6.0).min(1.0);
        let screech = if sliding > 0.001 {
            let wobble = 900.0 + 160.0 * s.squeal + 60.0 * self.noise.next();
            self.squeal_phase = (self.squeal_phase + wobble / RATE).fract();
            let saw = self.squeal_phase * 2.0 - 1.0;
            let dry = (1.0 - 0.8 * s.wet) * (1.0 - s.off_road);
            self.squeal.run(saw * 0.6 + self.noise.next() * 0.4) * sliding * dry * 0.45 * outside
        } else {
            0.0
        };

        let on = if s.horn_kind == OWN && !self.own_horn.is_empty() {
            let seconds = self.own_horn.len() as f32 / RATE;
            self.blow.next_own(s.horn, seconds)
        } else {
            self.blow.next(s.horn, s.horn_kind, 1.0)
        };
        let blow = if on { 1.0 } else { 0.0 };
        self.horn_level += (blow - self.horn_level) * (1.0 / (0.012 * RATE));
        let horn = if self.horn_level > 0.001 {
            self.sound_horn(s) * self.horn_level * (1.0 - 0.4 * s.inside)
        } else {
            0.0
        };

        // Blades rub hardest in the middle of each stroke.
        let stroke = (s.wiper * 2.0 * PI).sin().abs();
        let wiper = if s.wiper > 0.0 {
            stroke * 0.010 * (0.4 + 0.6 * s.inside)
        } else {
            0.0
        };

        // A tap: hiss with bubbles that come and go.
        let tap = if s.water > 0.001 {
            self.drip += (self.noise.share() - self.drip) * 0.004;
            let n = self.noise.next();
            let [low, high] = &mut self.tap;
            (low.run(n) * (0.4 + 1.4 * self.drip) + high.run(n) * 0.35) * 0.22 * s.water
        } else {
            0.0
        };
        // A footstep: a dull heel and a short scrape.
        self.footstep *= 1.0 - 26.0 / RATE;
        let step = if self.footstep > 0.004 {
            let n = self.noise.next() * self.footstep;
            let scrape = self.foot.run(n) * (0.16 + 0.10 * s.soft);
            scrape + self.heel.run(n) * self.footstep * 0.9
        } else {
            0.0
        };

        let air = self.air.next(1.0) * 0.55 * (1.0 - 0.5 * s.inside);

        let ship = self.sound_ship(s);
        let [a, b] = &mut self.thunder;
        let thunder = (a.next() + b.next()) * 1.5 * (1.0 - 0.45 * s.inside);
        let gust = 0.75 + 0.25 * (self.clock * 0.9).sin() * (self.clock * 0.37).sin();
        let swell = (0.5 + 0.5 * (self.clock * 0.55).sin()).powi(3);
        let [birds, crickets] = self.animals(s);
        let mut out = [0.0; 2];
        for (ear, side) in self.sides.iter_mut().enumerate() {
            let asphalt = side.road.next() * pace.powf(1.3) * 0.55 * (1.0 - 0.6 * s.off_road);
            let rumble = side.rumble.next() * pace * (0.9 + 1.8 * s.off_road);
            // Stones under the tyres: rare, sharp clicks.
            let dice = self.noise.share();
            let click = if dice > 1.0 - 0.012 * s.off_road * pace.min(1.0) {
                self.noise.next() * 6.0
            } else {
                0.0
            };
            let stones = side.stones.run(click) * 0.5;
            let spray = side.spray.next() * pace * s.wet * 0.11 * outside;
            let wind = side.wind.next() * pace * pace * gust * (0.95 - 0.45 * s.inside);
            let hiss = side.rain.next() * s.rain * (0.045 + 0.05 * outside);
            // Single drops drum on the roof.
            let drop = if self.noise.share() > 1.0 - 0.006 * s.rain {
                self.noise.next() * 5.0
            } else {
                0.0
            };
            let roof = side.roof.run(drop) * (0.20 + 0.55 * s.inside);
            let leaves = side.leaves.next() * 0.008 * gust * outside * (1.0 - pace.min(1.0));
            let waves = side.waves.next() * s.shore * (0.10 + 0.55 * swell) * outside * 0.35;
            out[ear] = engine * 0.62
                + passing[ear]
                + screech
                + tap
                + step
                + horn
                + air
                + ship
                + thunder
                + (asphalt + rumble * 0.55) * (1.0 - 0.35 * s.inside)
                + stones
                + spray
                + wind * 0.55
                + hiss
                + roof
                + leaves
                + waves
                + wiper * side.rain.noise.next()
                + (birds[ear] + crickets[ear]) * outside * (1.0 - s.rain).max(0.0);
            // An engine pushes more than it pulls; the ear wants the middle at rest.
            let v = (out[ear] * 0.8 - side.rest).tanh() * 0.90;
            side.rest += v * (TAU * 12.0 / RATE);
            out[ear] = v;
        }
        out
    }

    /// Two slow diesels, a little apart, through steel; and the horn.
    fn sound_ship(&mut self, s: &Scene) -> f32 {
        let mut out = 0.0;
        if s.ship > 0.001 {
            for (phase, tone) in self.hull[..3].iter_mut().zip([24.5, 25.1, 49.4]) {
                *phase = (*phase + tone / RATE).fract();
                let a = *phase * TAU;
                out += (a.sin() + 0.5 * (2.0 * a).sin() + 0.35 * (4.0 * a).sin()) * 0.045;
            }
            out += self.hull_noise.run(self.noise.next()) * 0.16;
            out *= s.ship;
        }
        if self.ship_horn > 0.001 {
            let chord = [73.4, 92.5, 110.0];
            for (phase, tone) in self.hull[3..].iter_mut().zip(chord) {
                *phase = (*phase + tone / RATE).fract();
                let a = *phase * TAU;
                let reed = (a.sin() + 0.7 * (2.0 * a).sin() + 0.5 * (3.0 * a).sin()).tanh();
                out += reed * 0.15 * self.ship_horn * (1.0 - 0.45 * s.inside);
            }
        }
        out
    }

    fn sound_horn(&mut self, s: &Scene) -> f32 {
        let t = self.blow.clock;
        if let Some(tune) = tune_of(s.horn_kind) {
            return tune.at(t) * 0.7;
        }
        if s.horn_kind == OWN && !self.own_horn.is_empty() {
            let sample = self.own_horn.get((t * RATE).round() as usize);
            let fade = ((self.blow.until - t) / FADE_S).clamp(0.0, 1.0);
            return sample.copied().unwrap_or(0.0) * fade * 0.6;
        }
        let (chord, level) = match s.horn_kind {
            2 => ([87.0, 110.0, 131.0], 0.24),
            3 => {
                // Quack: the tone falls within each of three calls a second.
                let call = (t * 3.0).fract();
                let tone = 620.0 - 260.0 * call;
                let open = (call * 14.0).min(1.0) * ((0.62 - call) * 9.0).clamp(0.0, 1.0);
                ([tone, tone * 1.02, tone * 2.01], 0.18 * open)
            }
            _ => ([415.0, 510.0, 0.0], 0.22),
        };
        // Pipes cannot change their note at once.
        for (now, to) in self.horn_chord.iter_mut().zip(chord) {
            *now += (to - *now) * 0.2;
        }
        let mut out = 0.0;
        for (phase, frequency) in self.horn.iter_mut().zip(self.horn_chord) {
            if frequency < 20.0 {
                continue;
            }
            *phase = (*phase + frequency / RATE).fract();
            let a = *phase * TAU;
            out += (a.sin() + 0.6 * (2.0 * a).sin() + 0.45 * (3.0 * a).sin()).tanh();
        }
        out * level
    }

    /// Birds by day and crickets at night, for the left and right ear.
    fn animals(&mut self, s: &Scene) -> [[f32; 2]; 2] {
        // The car drowns them out.
        let quiet = (1.0 - s.speed / 18.0).clamp(0.0, 1.0);
        let mut out = [[0.0; 2]; 2];
        if quiet == 0.0 {
            return out;
        }
        let day = (1.0 - s.night * 1.6).clamp(0.0, 1.0);
        for bird in &mut self.birds {
            bird.clock -= 1.0 / RATE;
            if bird.clock <= 0.0 {
                // A new phrase: notes, notes per second, sweep and pause.
                let [a, b, c] = [0; 3].map(|_| self.noise.share());
                bird.song = [2.0 + (a * 5.0).floor(), 5.0 + 7.0 * b, c * 2.0 - 1.0, 0.0];
                bird.clock = bird.song[0] / bird.song[1] + 1.5 + 7.0 * self.noise.share();
            }
            bird.song[3] += 1.0 / RATE;
            let at = bird.song[3] * bird.song[1];
            if at < bird.song[0] && day > 0.0 {
                let t = at.fract();
                let tone = bird.base * (1.0 + 0.22 * bird.song[2] * (t - 0.5));
                bird.phase = (bird.phase + tone / RATE).fract();
                let v = (bird.phase * TAU).sin() * (t * PI).sin().powi(2) * 0.030 * day * quiet;
                out[0][0] += v * (1.0 - bird.pan);
                out[0][1] += v * bird.pan;
            }
        }
        if s.night > 0.05 {
            for (i, c) in self.crickets.iter_mut().enumerate() {
                c.phase = (c.phase + c.base / RATE).fract();
                let speed = 31.0 + 4.0 * i as f32;
                let trill = (self.clock * speed * PI).sin().powi(2);
                let phrase = (self.clock * (0.9 + 0.23 * i as f32) + i as f32).sin();
                let v = (c.phase * TAU).sin()
                    * trill
                    * (phrase * 4.0).clamp(0.0, 1.0)
                    * 0.013
                    * s.night
                    * quiet;
                out[1][0] += v * (1.0 - c.pan);
                out[1][1] += v * c.pan;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::custom::{SLOTS, Slot};

    fn render(scene: Scene, seconds: f32) -> Vec<[f32; 2]> {
        let mut synth = Synth::new();
        // Let the levels settle first.
        synth.fill(&mut vec![[0.0; 2]; RATE as usize / 2], &scene);
        let mut out = vec![[0.0; 2]; (RATE * seconds) as usize];
        synth.fill(&mut out, &scene);
        out
    }

    fn loudness(samples: &[[f32; 2]]) -> f32 {
        let sum: f32 = samples.iter().map(|s| s[0] * s[0] + s[1] * s[1]).sum();
        (sum / (2.0 * samples.len() as f32)).sqrt()
    }

    /// Strength of one frequency.
    fn tone(samples: &[[f32; 2]], frequency: f32) -> f32 {
        let (mut a, mut b) = (0.0f64, 0.0f64);
        for (i, s) in samples.iter().enumerate() {
            let w = f64::from(TAU) * f64::from(frequency) * i as f64 / f64::from(RATE);
            a += f64::from(s[0]) * w.cos();
            b += f64::from(s[0]) * w.sin();
        }
        (a.hypot(b) / samples.len() as f64) as f32
    }

    #[test]
    fn engine_note_follows_the_rpm() {
        let six = Motor {
            cylinders: 6,
            diesel: false,
            turbo: true,
            air_brakes: false,
            litres: 3.0,
            max_rpm: 6800.0,
        };
        let single = Motor {
            cylinders: 1,
            diesel: false,
            turbo: false,
            air_brakes: false,
            litres: 0.125,
            max_rpm: 9000.0,
        };
        let diesel = Motor::default();
        for (motor, rpm) in [
            (diesel, 750.0),
            (diesel, 2000.0),
            (diesel, 3600.0),
            (six, 5200.0),
            (single, 6000.0),
        ] {
            let sound = render(
                Scene {
                    motor,
                    rpm,
                    load: 0.6,
                    ..Scene::default()
                },
                2.0,
            );
            let firing = rpm / 120.0 * f32::from(motor.cylinders);
            let note = tone(&sound, firing);
            for off in [0.88, 1.13] {
                let beside = tone(&sound, firing * off);
                assert!(note > 4.0 * beside, "{rpm} rpm: {note} against {beside}");
            }
        }
    }

    fn passing(id: u32, pan: f32) -> Passing {
        Passing {
            id,
            motor: Motor::default(),
            rpm: 2600.0,
            brake: 0.0,
            gear: 1,
            load: 0.7,
            speed: 20.0,
            gain: 1.0,
            pan,
            approach: 0.0,
            horn: id == 2,
            horn_kind: 0,
            heavy: id == 3,
        }
    }

    #[test]
    fn others_are_heard_from_their_side() {
        let side = |sound: &[[f32; 2]], i: usize| {
            let squares: f32 = sound.iter().map(|s| s[i] * s[i]).sum();
            (squares / sound.len() as f32).sqrt()
        };
        let mut scene = Scene::default();
        let quiet = render(scene, 1.5);
        scene.others[0] = passing(1, 0.8);
        let sound = render(scene, 1.5);
        assert!(side(&sound, 1) > 1.4 * side(&sound, 0));
        assert!(loudness(&sound) > 1.2 * loudness(&quiet));
    }

    #[test]
    fn tunes_begin_and_end_in_silence() {
        assert_eq!(&TELOLET[..4], b"RIFF");
        assert_eq!(TELOLET[24..28], (TELOLET_RATE as u32).to_le_bytes());
        for kind in 0..=u8::MAX {
            let Some(tune) = tune_of(kind) else { continue };
            let level = |from: f32, to: f32| {
                let n = 2000;
                let at = |i: i32| tune.at(from + (to - from) * i as f32 / n as f32);
                ((0..n).map(|i| at(i).powi(2)).sum::<f32>() / n as f32).sqrt()
            };
            let long = tune.seconds();
            assert!(level(0.0, 0.005) < 0.03, "{kind} begins with a click");
            assert!(level(long - 0.005, long - 0.0001) < 0.03, "{kind} is cut");
            assert!(level(0.0, long) > 0.1, "{kind} is silent");
        }
    }

    #[test]
    fn a_sound_of_the_player_plays_once_and_another_press_stops_it() {
        let second = RATE as usize;
        // How long it is heard, in seconds, with presses at these times.
        let heard = |presses: &[f32], sound: usize| {
            let mut synth = Synth::new();
            synth.set_own_horn((0..sound).map(|i| (i as f32 * 0.2).sin()).collect());
            let mut loud = 0;
            for i in 0..5 * second / 441 {
                let now = i as f32 * 441.0 / RATE;
                let mut out = [[0.0; 2]; 441];
                let scene = Scene {
                    horn: presses.iter().any(|p| (*p..*p + 0.1).contains(&now)),
                    horn_kind: OWN,
                    ..Scene::default()
                };
                synth.fill(&mut out, &scene);
                loud += usize::from(out.iter().any(|v| v[0].abs() > 0.05));
            }
            loud as f32 / 100.0
        };
        let whole = heard(&[0.5], 2 * second);
        assert!((whole - 2.0).abs() < 0.05, "{whole} s");
        let stopped = heard(&[0.5, 1.5], 2 * second);
        assert!((stopped - 1.0).abs() < 0.08, "{stopped} s");
        // Without a file it is a plain horn, as long as somebody presses.
        let plain = heard(&[0.5], 0);
        assert!((0.08..0.25).contains(&plain), "{plain} s");
    }

    #[test]
    fn a_tap_plays_the_whole_tune() {
        let sounds_for = |kind: u8| {
            let mut blow = Blow::default();
            let taps = (0..(6.0 * RATE) as usize).filter(|i| blow.next(*i < 100, kind, 1.0));
            taps.count() as f32 / RATE
        };
        for kind in 0..SLOTS[Slot::Horn as usize].2.len() as u8 {
            let long = sounds_for(kind);
            match tune_of(kind) {
                Some(tune) => {
                    assert!((long - tune.seconds()).abs() < 0.01, "{kind}: {long}");
                    assert!((0.8..3.5).contains(&long), "{kind}: {long}");
                }
                None => assert!(long < 0.01, "{kind}: {long}"),
            }
        }
    }

    #[test]
    fn every_scene_is_clean_and_never_clips() {
        let full = Scene {
            motor: Motor::default(),
            rpm: 4300.0,
            brake: 1.0,
            gear: 1,
            parking_brake: false,
            load: 1.0,
            speed: 45.0,
            squeal: 1.2,
            off_road: 1.0,
            wet: 1.0,
            rain: 1.0,
            night: 1.0,
            inside: 0.0,
            horn: true,
            horn_kind: 1,
            loud: 1.0,
            wiper: 0.3,
            shore: 1.0,
            water: 1.0,
            steps: 1,
            soft: 0.5,
            ship: 1.0,
            ship_horn: true,
            claps: 1,
            clap_distance: 600.0,
            others: [1, 2, 3].map(|id| passing(id, 0.0)),
        };
        let tunes = [4, 5, 6, 7, 8].map(|horn_kind| {
            let others = full.others.map(|o| Passing {
                horn: true,
                horn_kind,
                ..o
            });
            Scene {
                horn_kind,
                others,
                ..full
            }
        });
        for scene in [Scene::default(), full].into_iter().chain(tunes) {
            let sound = render(scene, 1.0);
            assert!(
                sound
                    .iter()
                    .flatten()
                    .all(|v| v.is_finite() && v.abs() < 1.0)
            );
            let steady: f32 = sound.iter().map(|s| s[0]).sum::<f32>() / sound.len() as f32;
            assert!(steady.abs() < 0.02, "constant offset {steady}");
        }
    }

    #[test]
    fn speed_and_gas_are_louder() {
        let at = |rpm: f32, load: f32, speed: f32| {
            loudness(&render(
                Scene {
                    rpm,
                    load,
                    speed,
                    ..Scene::default()
                },
                1.0,
            ))
        };
        let idle = at(750.0, 0.0, 0.0);
        let cruise = at(2000.0, 0.3, 20.0);
        let flat_out = at(3800.0, 1.0, 38.0);
        assert!(idle > 0.01, "{idle}");
        assert!(cruise > idle * 1.2, "{cruise} against {idle}");
        assert!(flat_out > cruise * 1.2, "{flat_out} against {cruise}");
    }

    const COACH: Motor = Motor {
        cylinders: 6,
        diesel: true,
        turbo: true,
        air_brakes: true,
        litres: 6.4,
        max_rpm: 2400.0,
    };

    /// What a change adds to a sound that goes on otherwise.
    fn after(before: Scene, then: Scene, seconds: f32) -> f32 {
        let play = |then: &Scene| {
            let mut synth = Synth::new();
            synth.fill(&mut vec![[0.0; 2]; RATE as usize], &before);
            let mut out = vec![[0.0; 2]; (RATE * seconds) as usize];
            synth.fill(&mut out, then);
            loudness(&out)
        };
        play(&then) / play(&before)
    }

    #[test]
    fn air_hisses_when_a_coach_lets_go_of_its_brakes() {
        let braking = Scene {
            motor: COACH,
            brake: 0.8,
            gear: 1,
            ..Scene::default()
        };
        let let_go = Scene {
            brake: 0.0,
            ..braking
        };
        let next_gear = Scene { gear: 2, ..braking };
        let parked = Scene {
            parking_brake: true,
            ..braking
        };
        // Louder than the birds.
        for then in [let_go, next_gear, parked] {
            let louder = after(braking, then, 0.5);
            assert!(louder > 3.0, "{louder}");
        }
        // Pressing harder keeps the air in, and a car has none.
        let harder = Scene {
            brake: 1.0,
            ..braking
        };
        assert!((0.95..1.05).contains(&after(braking, harder, 0.5)));
        let motor = Motor::default();
        let car = after(Scene { motor, ..braking }, Scene { motor, ..let_go }, 0.5);
        assert!((0.95..1.05).contains(&car), "{car}");
    }

    #[test]
    fn the_compressor_fills_the_tank_and_blows_out_once() {
        let mut air = Air::new(&Scene::default());
        air.tank = 0.7;
        let scene = Scene {
            rpm: 1500.0,
            ..Scene::default()
        };
        let mut blown = 0;
        for _ in 0..6000 {
            air.watch(&scene, 0.01);
            blown += air.puffs.iter().flatten().count();
            air.puffs = [None; 3];
        }
        assert_eq!((blown, air.tank), (1, 1.0));
    }

    #[test]
    fn thunder_is_loud_nearby_and_dull_far_away() {
        let roll = |distance: f32| {
            let mut clap = Clap::new(distance);
            let mut sound = [0.0f32; 3 * RATE as usize];
            sound.fill_with(|| clap.next());
            let power = sound.iter().map(|v| v * v).sum::<f32>();
            let edges = sound.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f32>();
            (power, edges / power)
        };
        let (near, far) = (roll(400.0), roll(5000.0));
        assert!(near.0 > 8.0 * far.0, "{near:?} {far:?}");
        assert!(near.1 > 2.0 * far.1, "{near:?} {far:?}");
        assert!(far.0 > 0.0);
    }

    #[test]
    fn a_recorded_engine_is_there_at_every_speed_a_car_reaches() {
        for family in &*CYCLES {
            assert!(family.len() > 60, "{}", family.len());
            for firing in 24..=150 {
                let firing = firing as f32;
                let off = family
                    .iter()
                    .map(|c| (c.firing() / firing).ln().abs())
                    .fold(f32::MAX, f32::min);
                // No recording is played at more than about 1.6 times its speed.
                assert!(off < 0.48, "{firing} Hz is {off} away");
            }
        }
    }

    #[test]
    fn a_recorded_engine_never_fades_or_stumbles() {
        let motor = |diesel, litres| Motor {
            cylinders: 4,
            diesel,
            turbo: false,
            air_brakes: false,
            litres,
            max_rpm: 6000.0,
        };
        let six = Motor {
            cylinders: 6,
            ..motor(false, 3.0)
        };
        for motor in [motor(true, 2.4), motor(true, 7.0), motor(false, 1.5), six] {
            let mut noise = Noise(9);
            let mut engine = Recorded::new(motor);
            let own = CYCLES[engine.family as usize]
                .iter()
                .flat_map(|c| (0..c.long as usize).map(|i| c.from.floor() + i as f64))
                .map(|i| (between_samples(ENGINES, i + 1.0) - between_samples(ENGINES, i)).abs())
                .fold(0.0, f32::max);
            let most = if motor.diesel { 135 } else { 230 };
            for firing in (25..most).step_by(5) {
                let mut sound = vec![0.0f32; RATE as usize / 2];
                sound.fill_with(|| engine.next(firing as f32, &mut noise));
                let power = sound.iter().map(|v| v * v).sum::<f32>() / sound.len() as f32;
                let loud = power.sqrt();
                assert!((0.12..0.40).contains(&loud), "{motor:?} {firing}: {loud}");
                // A click is a leap the recordings do not have. Two of them
                // sound at once while one takes over.
                let leap = sound
                    .windows(2)
                    .map(|w| (w[1] - w[0]).abs())
                    .fold(0.0, f32::max);
                assert!(leap < 1.5 * own, "{motor:?} {firing}: {leap}");
            }
        }
        for cycle in CYCLES.iter().flatten() {
            assert!((4.0..=6.0).contains(&cycle.cylinders));
            assert!((20.0..460.0).contains(&cycle.firing()));
            assert!(2.0 * (cycle.from + f64::from(cycle.long)) + 48.0 < ENGINES.len() as f64);
        }
    }

    #[test]
    fn a_turbo_whistles_under_load_and_flutters_after() {
        let whistling = |motor: Motor| {
            let mut synth = Synth::new();
            let scene = Scene {
                motor,
                rpm: motor.max_rpm * 0.8,
                load: 1.0,
                ..Scene::default()
            };
            synth.fill(&mut vec![[0.0; 2]; 4 * RATE as usize], &scene);
            let spool = synth.engine.spool;
            let whistle: f32 = (0..8820).map(|_| synth.engine.turbo(1.0).abs()).sum();
            synth.fill(&mut vec![[0.0; 2]; 2205], &Scene { load: 0.0, ..scene });
            (spool, whistle / 8820.0, synth.engine.flutter.0 < 1.0)
        };
        let (spool, whistle, flutters) = whistling(COACH);
        assert!(
            spool > 0.9 && whistle > 0.01 && flutters,
            "{spool} {whistle}"
        );
        let none = Motor {
            turbo: false,
            ..COACH
        };
        assert_eq!(whistling(none), (0.0, 0.0, false));
    }
}
