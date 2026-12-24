//! Ways into a port that a player does not have: for tests and pictures.

use crate::convoy::{DECK, Mount, YARD};
use crate::crossing::Trip;
use crate::drive_world::{Drive, DriveWorld, argument};
use crate::ferry::{Gate, Harbour};
use crate::interlude::Shot;
use crate::voyage::Pace;
use geo::WorldPos;
use glam::{Quat, Vec3};
use godot::classes::World3D;
use godot::prelude::*;

/// Steps of the physics for people who get to their places unseen.
const STEP: f32 = 1.0 / 60.0;

fn numbers<const N: usize>(text: &str) -> Option<[f32; N]> {
    let n: Vec<f32> = text.split(':').flat_map(str::parse).collect();
    n.try_into().ok()
}

impl Drive {
    /// The car on the yard, `front` metres before the quay, looking out to sea
    /// and `turn` degrees to the right of that.
    fn stand_in_port(&mut self, right: f32, front: f32, turn: f32) {
        let Some(h) = &self.harbour else { return };
        let frame = h.frame();
        let at = frame.to_world(Vec3::new(right, YARD, front));
        self.stand(at, frame.turn(), turn);
    }

    /// The car on the deck, `front` metres before the middle of the ship.
    fn stand_on_deck(&mut self, right: f32, front: f32) {
        let Some(h) = &self.harbour else { return };
        let frame = h.ship.frame();
        let at = frame.to_world(Vec3::new(right, DECK, -front));
        self.stand(at, frame.turn(), 0.0);
    }

    fn stand(&mut self, at: WorldPos, facing: Quat, turn: f32) {
        let ahead = facing * Quat::from_rotation_y(-turn.to_radians()) * Vec3::NEG_Z;
        let origin = self.origin.origin();
        self.car.place(at, ahead, Vec3::Y, origin);
        self.parked = true;
        self.camera.snap(self.car.pose().orientation);
    }

    /// The queue fills and goes aboard, all in one moment.
    fn load_at_once(&mut self, world: &Gd<World3D>, count: usize) {
        let origin = self.origin.origin();
        let player = self.as_player();
        let Some(h) = &mut self.harbour else { return };
        h.convoy.queue_up(&mut self.others, count, 7);
        h.convoy.go_aboard();
        let mount = Mount::of(h.frame(), origin);
        for _ in 0..240 * 60 {
            if h.convoy.is_settled() {
                break;
            }
            h.convoy
                .step(&mut self.others, &player, &mount, &mount, world, STEP);
        }
        h.filled = true;
        h.gate = Gate::Open;
    }

    /// --port=RIGHT:FRONT:TURN begins there, --queue=COUNT lets others wait,
    /// --load=COUNT has them aboard, --deck=RIGHT:FRONT puts the car on the
    /// deck, --sail=SECONDS is that long under way, --short=SECONDS too, but
    /// in the short version.
    pub fn begin_in_port(&mut self, world: &Gd<World3D>) {
        if let Some([right, front, turn]) = argument("port").as_deref().and_then(numbers) {
            self.stand_in_port(right, front, turn);
        }
        if let Some([right, front]) = argument("deck").as_deref().and_then(numbers) {
            self.stand_on_deck(right, front);
        }
        let count = |name| argument(name).and_then(|n| n.parse().ok());
        if let Some(n) = count("queue")
            && let Some(h) = &mut self.harbour
        {
            h.convoy.queue_up(&mut self.others, n, 7);
            h.filled = true;
        }
        if let Some(n) = count("load") {
            self.load_at_once(world, n);
        }
        // --stroll=RIGHT:BACK:UP:TURN is on foot aboard.
        let stroll = argument("stroll");
        for (name, pace) in [("sail", Pace::Real), ("short", Pace::Short)] {
            let seconds = argument(name).and_then(|s| s.parse::<f64>().ok());
            if let Some(seconds) = seconds {
                self.cast_off(pace);
                if let Some(h) = &mut self.harbour {
                    h.ship.close();
                }
                if let Some(v) = self.harbour.as_mut().and_then(Harbour::voyage_mut) {
                    let hours = v.advance(seconds);
                    self.atmosphere.pass(hours);
                }
            }
        }
        if let Some(at) = stroll.as_deref().and_then(numbers) {
            self.stroll(at);
        }
    }

    /// After --sail: on foot at a place on the ship.
    fn stroll(&mut self, [right, back, up, turn]: [f32; 4]) {
        let Some(h) = &self.harbour else { return };
        let frame = h.ship.frame();
        let at = frame.to_world(Vec3::new(right, up, back));
        self.outing.menu = None;
        self.get_out();
        self.place_walker(at, frame.yaw as f32 + turn.to_radians());
    }

    /// --at=Port:RIGHT:FRONT:UP:TURN:PITCH and --at=Ship:... for pictures.
    pub fn view_in_port(&self, text: &str) -> Option<Shot> {
        let (what, rest) = text.split_once(':')?;
        let [right, front, up, turn, pitch] = numbers(rest)?;
        let h = self.harbour.as_ref()?;
        let frame = match what {
            "Port" => h.frame(),
            "Ship" => h.ship.frame(),
            _ => return None,
        };
        Some(Shot {
            eye: frame.to_world(Vec3::new(right, up, -front)),
            yaw: frame.yaw as f32 + turn.to_radians(),
            pitch: pitch.to_radians(),
            fov: 65.0,
        })
    }
}

#[godot_api(secondary)]
impl DriveWorld {
    /// How things are in the port and at sea. For tests.
    #[func]
    fn ferry(&self) -> VarDictionary {
        let Some(d) = &self.drive else {
            return VarDictionary::new();
        };
        let Some(h) = &d.harbour else {
            return VarDictionary::new();
        };
        let (aboard, leaving, room) = h.convoy.report();
        let ship = h.ship.frame();
        let car = ship.to_local(d.car.pose().position);
        let ahead = ship.turn().inverse() * d.car.forward();
        let player = ship.to_local(d.player_position());
        let voyage = h.voyage();
        vdict! {
            "port" => &GString::from(h.name()),
            "map" => &GString::from(&d.streamer.island.manifest.name),
            // Where the ship goes: the name of that map and of its port.
            "other_map" => &GString::from(h.shore.as_ref().map_or("", |s| &s.island.manifest.name)),
            "other_port" => &GString::from(
                h.shore.as_ref().map_or("", |s| &s.island.manifest.ports[s.port].name),
            ),
            "gate" => &GString::from(&format!("{:?}", h.gate)),
            "sailing" => voyage.is_some(),
            "share" => voyage.map_or(0.0, |v| v.share()),
            "knots" => voyage.map_or(0.0, |v| v.speed() * 3600.0 / 1852.0),
            "left" => voyage.map_or(0.0, |v| v.left()),
            "switched_ms" => d.crossing.switched_ms,
            "film" => d.film(),
            "is_open" => h.ship.is_open(),
            "others" => h.convoy.count() as i64,
            "aboard" => aboard as i64,
            "leaving" => leaving as i64,
            "room" => room,
            "car" => Vector3::new(car.x, car.y, car.z),
            "player" => Vector3::new(player.x, player.y, player.z),
            // Clockwise from the way the ship looks.
            "heading" => ahead.x.atan2(-ahead.z),
            "ahead" => h.convoy.room_ahead(car, ahead),
            "yard" => h.local(d.car.pose().position).z,
            "off_road" => d.off_road,
            "day" => i64::from(d.atmosphere.day),
        }
    }

    #[func]
    fn park_in_port(&mut self, right: f32, front: f32, turn: f32) {
        if let Some(d) = &mut self.drive {
            d.stand_in_port(right, front, turn);
        }
    }

    #[func]
    fn park_on_deck(&mut self, right: f32, front: f32) {
        if let Some(d) = &mut self.drive {
            d.stand_on_deck(right, front);
        }
    }

    /// Everybody of a new queue is aboard.
    #[func]
    fn load_ferry(&mut self, count: i64) {
        let world = self.base().get_world_3d();
        if let (Some(d), Some(world)) = (&mut self.drive, world) {
            d.load_at_once(&world, count.max(0) as usize);
        }
    }

    /// "short", "real" or "skip".
    #[func]
    fn cross(&mut self, how: GString) {
        let Some(d) = &mut self.drive else { return };
        d.outing.menu = None;
        match how.to_string().as_str() {
            "short" => d.cast_off(Pace::Short),
            "real" => d.cast_off(Pace::Real),
            _ => d.crossing.trip = Some(Trip::Ferry),
        }
    }

    #[func]
    fn skip_crossing(&mut self) {
        if let Some(d) = &mut self.drive {
            d.skip_ahead();
        }
    }

    /// The walker on the ship: right, height and back from its middle, looking
    /// `turn` degrees to the right of its bow.
    #[func]
    fn stand_aboard(&mut self, at: Vector3, turn: f32) {
        if let Some(d) = &mut self.drive
            && let Some(h) = &d.harbour
        {
            let frame = h.ship.frame();
            let at = frame.to_world(Vec3::new(at.x, at.y, at.z));
            d.place_walker(at, frame.yaw as f32 + turn.to_radians());
        }
    }

    /// Opens the list of places, and goes to one of them.
    #[func]
    fn travel(&mut self, index: i64) -> i64 {
        let Some(d) = &mut self.drive else { return 0 };
        d.choose_destination();
        let list = &d.crossing.destinations;
        let count = list.len() as i64;
        if let Some(to) = usize::try_from(index).ok().and_then(|i| list.get(i)) {
            let to = to.clone();
            d.outing.menu = None;
            d.crossing.trip = Some(Trip::Road(to));
        }
        count
    }
}
