//! All sounds of the drive, computed instead of recorded: engine, tyres,
//! wind, rain, wipers, horn, and the birds and crickets outside. No Godot here,
//! so the sound can be tested by itself.

use std::f32::consts::{PI, TAU};

pub const RATE: f32 = 44_100.0;

/// What an engine is like, for the ear.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motor {
    pub cylinders: u8,
    pub diesel: bool,
    pub turbo: bool,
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
    pub speed: f32,
    /// How loud the distance leaves it.
    pub gain: f32,
    /// From -1, left, to 1, right.
    pub pan: f32,
    /// Metres per second towards the listener.
    pub approach: f32,
    pub horn: bool,
    pub heavy: bool,
}

/// What can be heard right now. Shares run from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Scene {
    pub motor: Motor,
    pub rpm: f32,
    /// How hard the engine pulls.
    pub load: f32,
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
    /// 0 standard, 1 a tune, 2 a ship, 3 a duck.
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
    motor: Motor,
    /// In firings; one cycle has one per cylinder.
    phase: f32,
    hit: f32,
    hiss: f32,
    exhaust: [Filter; 3],
    clatter: [Filter; 2],
    muffle: Filter,
    spool: f32,
    whistle: f32,
}

impl Engine {
    const CYLINDERS: [f32; 8] = [1.0, 0.86, 0.95, 0.80, 0.97, 0.84, 0.92, 0.88];

    fn new(motor: Motor) -> Self {
        // Small cylinders and short pipes ring higher.
        let one = motor.litres / f32::from(motor.cylinders.max(1));
        let pitch = (0.6 / one).powf(0.30) * if motor.diesel { 1.0 } else { 1.12 };
        Self {
            motor,
            phase: 0.0,
            hit: 0.0,
            hiss: 0.0,
            exhaust: [(78.0, 2.2), (165.0, 2.8), (340.0, 2.4)]
                .map(|(f, q)| Filter::new(Kind::Band, f * pitch, q)),
            clatter: [(1250.0, 3.5), (2700.0, 4.0)].map(|(f, q)| Filter::new(Kind::Band, f, q)),
            muffle: Filter::new(Kind::Low, 1200.0, 0.7),
            spool: 0.0,
            whistle: 0.0,
        }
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
        self.whistle = (self.whistle + (2600.0 + 5200.0 * self.spool) / RATE).fract();
        let whistle = (self.whistle * TAU).sin() * self.spool * self.spool * 0.020;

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

/// Engine, tyres and horn of somebody else.
struct Passer {
    now: Passing,
    engine: Engine,
    tyres: Rush,
    horn: [f32; 2],
    horn_level: f32,
}

impl Passer {
    fn new(seed: u32) -> Self {
        Self {
            now: Passing::default(),
            engine: Engine::new(Motor::default()),
            tyres: Rush::new(seed, Kind::Band),
            horn: [0.0; 2],
            horn_level: 0.0,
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
        now.horn = to.horn;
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
        let blow = if now.horn { 1.0 } else { 0.0 };
        self.horn_level += (blow - self.horn_level) / (0.012 * RATE);
        let mut horn = 0.0;
        if self.horn_level > 0.002 {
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
        let sum = (engine + tyres + horn * self.horn_level) * now.gain * (1.0 - 0.62 * s.inside);
        [
            sum * (0.5 - 0.42 * now.pan).sqrt(),
            sum * (0.5 + 0.42 * now.pan).sqrt(),
        ]
    }
}

pub struct Synth {
    noise: Noise,
    engine: Engine,
    passers: [Passer; PASSING],
    sides: [Side; 2],
    squeal: Filter,
    squeal_phase: f32,
    horn: [f32; 3],
    horn_level: f32,
    horn_clock: f32,
    horn_chord: [f32; 3],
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
            noise: Noise(0x9E37_79B9),
            engine: Engine::new(Motor::default()),
            passers: [31, 57, 83].map(Passer::new),
            sides: [Side::new(0x1234_5678), Side::new(0x0BAD_CAFE)],
            squeal: Filter::new(Kind::Band, 950.0, 6.0),
            squeal_phase: 0.0,
            horn: [0.0; 3],
            horn_level: 0.0,
            horn_clock: 0.0,
            horn_chord: [0.0; 3],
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

    /// Adds sound for `out.len()` stereo samples.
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
                self.passers[i].now =
                    new.map_or(Passing::default(), |o| Passing { gain: 0.004, ..*o });
            }
            let to = here(self.passers[i].now.id);
            self.passers[i].approach(to, dt);
        }
        now.motor = to.motor;
        now.horn = to.horn;
        now.horn_kind = to.horn_kind;
        now.loud = to.loud;
        now.wiper = to.wiper;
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

        let blow = if s.horn { 1.0 } else { 0.0 };
        self.horn_level += (blow - self.horn_level) * (1.0 / (0.012 * RATE));
        self.horn_clock = if self.horn_level > 0.002 {
            self.horn_clock + 1.0 / RATE
        } else {
            0.0
        };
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

        let ship = self.sound_ship(s);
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
                + ship
                + (asphalt + rumble * 0.55) * (1.0 - 0.35 * s.inside)
                + stones
                + spray
                + wind * 0.55
                + hiss
                + roof
                + leaves
                + waves
                + wiper * side.rain.noise.next()
                + (birds[ear] + crickets[ear]) * outside * (1.0 - s.rain);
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
        // Our own tune: root of the chord in semitones above A, and beats.
        const TUNE: [(f32, f32); 12] = [
            (0.0, 1.0),
            (4.0, 1.0),
            (7.0, 1.0),
            (12.0, 2.0),
            (7.0, 1.0),
            (9.0, 1.0),
            (7.0, 2.0),
            (4.0, 1.0),
            (5.0, 1.0),
            (2.0, 1.0),
            (0.0, 3.0),
            (-100.0, 1.0),
        ];
        let t = self.horn_clock;
        let (chord, level) = match s.horn_kind {
            1 => {
                let beats: f32 = TUNE.iter().map(|n| n.1).sum();
                let mut at = (t * 7.5) % beats;
                let mut note = (0.0, 0.0);
                for (tone, length) in TUNE {
                    if at < length {
                        let gap = (length - at).min(at * 6.0 + 0.2).min(0.25) * 4.0;
                        note = (tone, gap.clamp(0.0, 1.0));
                        break;
                    }
                    at -= length;
                }
                if note.0 < -50.0 {
                    (self.horn_chord, 0.0)
                } else {
                    let root = 440.0 * 2f32.powf(note.0 / 12.0);
                    ([root, root * 1.26, root * 1.5], note.1 * 0.13)
                }
            }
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
            *now += (to - *now) * if s.horn_kind == 1 { 0.02 } else { 0.2 };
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
            litres: 3.0,
            max_rpm: 6800.0,
        };
        let single = Motor {
            cylinders: 1,
            diesel: false,
            turbo: false,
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
            load: 0.7,
            speed: 20.0,
            gain: 1.0,
            pan,
            approach: 0.0,
            horn: id == 2,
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
    fn every_scene_is_clean_and_never_clips() {
        let full = Scene {
            motor: Motor::default(),
            rpm: 4300.0,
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
            others: [1, 2, 3].map(|id| passing(id, 0.0)),
        };
        for scene in [Scene::default(), full] {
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
}
