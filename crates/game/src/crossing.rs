//! From one island to the other: the queue, the deck, the voyage, and longer
//! ways that the player leaves out.

use crate::convoy::Mount;
use crate::drive_world::Drive;
use crate::ferry::{FERRY_NAME, Gate, Harbour, still_mount};
use crate::interlude::Shot;
use crate::lang::{fill, tr};
use crate::outing::{Choice, Menu};
use crate::streamer::{GROUND_LAYER, OBSTACLE_LAYER, Streamer, read_atlas, read_manifest};
use crate::voyage::{Pace, Route, Voyage};
use geo::{FloatingOrigin, ORIGIN_SHIFT_DISTANCE, WorldPos};
use glam::{DVec2, Quat, Vec2, Vec3};
use godot::classes::{PhysicsRayQueryParameters3D, World3D};
use godot::prelude::*;
use map_format::{PlaceKind, RegionManifest};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Nothing happens in a port farther away than this.
const REACH: f64 = 1500.0;
/// The queue fills while nobody is so near.
const UNSEEN: f64 = 230.0;
/// Others in the queue, by how busy the roads are.
const COMPANY: [usize; 4] = [0, 4, 7, 10];
/// Longest wait for those who do not find their place.
const PATIENCE: f32 = 75.0;
/// Usual speed over a whole way, for ways that are left out.
const TRAVEL_KMH: f64 = 38.0;
/// Roads are longer than the straight line.
const DETOUR: f64 = 1.35;

/// Somewhere to go without driving there.
#[derive(Clone)]
pub struct Destination {
    name: String,
    /// Another island, or this one.
    folder: Option<PathBuf>,
    at: DVec2,
    hours: f64,
}

/// What waits behind the loading screen.
pub enum Trip {
    /// The crossing, all at once.
    Ferry,
    Road(Destination),
}

#[derive(Default)]
pub struct Crossing {
    /// Place of the car on the ship while that is under way.
    car: (Vec3, Quat),
    /// Seconds the car has stood on the deck.
    stood: f32,
    asked: bool,
    /// Came with the ship and has not left it yet.
    arrived: bool,
    waited: f32,
    /// How long the last change of islands kept the game waiting. For tests.
    pub switched_ms: f64,
    /// Seconds the horn of the ship still sounds.
    pub hoot: f32,
    pub trip: Option<Trip>,
    /// The loading screen is up, and the car waits behind it.
    pub resumes: Option<Resume>,
    pub destinations: Vec<Destination>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Resume {
    OnDeck,
    OnRoad,
}

/// "1 jam 45 menit"
pub fn duration(seconds: f64) -> String {
    let minutes = (seconds / 60.0).ceil().max(1.0) as u32;
    match (minutes / 60, minutes % 60) {
        (0, m) => fill("{} menit", &[&m]),
        (h, 0) => fill("{} jam", &[&h]),
        (h, m) => fill("{} jam {} menit", &[&h, &m]),
    }
}

impl Drive {
    fn voyage(&self) -> Option<&Voyage> {
        self.harbour.as_ref()?.voyage()
    }

    pub fn is_sailing(&self) -> bool {
        self.voyage().is_some()
    }

    /// The ship under way as it is seen, `t` of the way between two steps.
    fn afloat(&self, t: f32) -> Option<Mount> {
        let harbour = self.harbour.as_ref()?;
        harbour.voyage()?;
        Some(harbour.ship.mount(t, self.clock, self.origin.origin()))
    }

    /// Feet and direction of the player outside the car.
    pub fn on_foot(&self) -> Option<(WorldPos, f32)> {
        let w = self.outing.walker.as_ref()?;
        Some(match self.afloat(1.0) {
            Some(ship) => (
                ship.to_world(still_mount().to_local(w.position())),
                w.yaw + self.ship_yaw(),
            ),
            None => (w.position(), w.yaw),
        })
    }

    /// Eyes of the player outside the car, and where they look.
    pub fn eyes_on_foot(&self, t: f32) -> Option<(WorldPos, f32)> {
        let w = self.outing.walker.as_ref()?;
        Some(match self.afloat(t) {
            Some(ship) => (
                ship.to_world(still_mount().to_local(w.eyes(t))),
                w.yaw + self.ship_yaw(),
            ),
            None => (w.eyes(t), w.yaw),
        })
    }

    fn ship_yaw(&self) -> f32 {
        let harbour = self.harbour.as_ref();
        harbour.map_or(0.0, |h| h.ship.frame().yaw as f32)
    }

    /// Puts somebody's feet on a point of the world, wherever the bodies are.
    pub fn place_walker(&mut self, at: WorldPos, yaw: f32) {
        let (ship, turn) = (self.afloat(1.0), self.ship_yaw());
        let origin = self.origin.origin();
        let Some(w) = &mut self.outing.walker else {
            return;
        };
        match ship {
            Some(ship) => {
                let deck = still_mount().to_world(ship.to_local(at));
                w.place(deck, yaw - turn, DVec2::ZERO);
            }
            None => w.place(at, yaw, origin),
        }
    }

    /// Where the physics has a point of the world.
    pub fn solid_point(&self, p: WorldPos) -> Vec3 {
        match self.afloat(1.0) {
            Some(ship) => still_mount()
                .to_world(ship.to_local(p))
                .to_local(DVec2::ZERO),
            None => p.to_local(self.origin.origin()),
        }
    }

    /// Height of the first thing to stand on below a point.
    pub fn floor_below(&self, p: WorldPos) -> f64 {
        let from = self.solid_point(p) + Vec3::Y * 0.3;
        let hit = || {
            let mut ray = PhysicsRayQueryParameters3D::new_gd();
            ray.set_collision_mask(GROUND_LAYER | OBSTACLE_LAYER);
            ray.set_from(crate::convert::to_godot(from));
            ray.set_to(crate::convert::to_godot(from - Vec3::Y * 5.0));
            let mut space = self.parent.get_world_3d()?.get_direct_space_state()?;
            let point: Vector3 = space.intersect_ray(&ray).get("position")?.try_to().ok()?;
            Some(p.up + 0.3 + f64::from(point.y - from.y))
        };
        hit()
            .or_else(|| self.streamer.ground_height(p.plane()))
            .unwrap_or(p.up)
    }

    /// One step of the physics while the ship lies in port.
    pub fn work_in_port(&mut self, world: &Gd<World3D>, dt: f32) {
        let here = self.player_position().plane();
        let origin = self.origin.origin();
        let player = self.as_player();
        let speed = self.car.vehicle.telemetry().speed.abs();
        let car = self.car.pose().position;
        let driving = self.outing.walker.is_none();
        let Some(h) = &mut self.harbour else { return };
        let (port, away) = h.nearest(here);
        if away > REACH {
            if h.convoy.count() > 0 {
                h.convoy.clear(&mut self.others);
            }
            h.filled = false;
            return;
        }
        if port != h.frame_index() {
            h.convoy.clear(&mut self.others);
            h.use_port(port, origin);
        }
        let level = self.others.level();
        if !h.filled && away > UNSEEN && level > 0 && self.others.ready() >= 1.0 {
            let seed = (self.atmosphere.day as u64) * 7717 + (self.clock * 10.0) as u64;
            h.convoy.queue_up(&mut self.others, COMPANY[level], seed);
            h.filled = true;
            h.gate = Gate::Shut;
        }
        // The next ship, once nobody is around to see it.
        if h.filled && h.gate == Gate::Open && away > UNSEEN {
            let waiting = h.convoy.waiting();
            if waiting == h.convoy.count() {
                h.gate = Gate::Shut;
                h.filled = waiting > 2;
            }
        }

        let local = h.local(car);
        let mut say: Option<String> = None;
        h.gate = match h.gate {
            Gate::Shut if driving && speed < 0.4 && h.queues(local) => {
                self.parked = true;
                say = Some(tr("Kamu sudah di antrean. Kapal mulai memuat sebentar lagi.").into());
                Gate::Called(if h.convoy.count() > 0 { 8.0 } else { 3.0 })
            }
            Gate::Called(left) if left > dt => Gate::Called(left - dt),
            Gate::Called(_) if h.convoy.count() > 0 => {
                h.convoy.go_aboard();
                Gate::Loading
            }
            Gate::Called(_) => {
                say = Some(tr("Silakan naik ke kapal.").into());
                Gate::Open
            }
            Gate::Loading if h.convoy.has_passed_the_gate() => {
                say = Some(tr("Giliranmu. Naik ke kapal, lalu berhenti di lajur kosong.").into());
                Gate::Open
            }
            gate => gate,
        };

        let mount = Mount::of(h.frame(), origin);
        h.convoy
            .step(&mut self.others, &player, &mount, &mount, world, dt);
        h.convoy.hand_over(&mut self.others, &player, &mount);
        h.convoy.welcome(&mut self.others, &mount);
        let near: Vec<Vec3> = h.convoy.noses().chain([local]).collect();
        h.work(&near, origin, dt);

        let c = &mut self.crossing;
        let deck = h.ship.frame().to_local(car);
        let aboard = h.is_aboard(car) && deck.z.abs() < 47.0;
        if !h.is_aboard(car) {
            c.arrived = false;
        }
        if !aboard || c.arrived || !driving || speed > 0.6 {
            c.stood = 0.0;
            c.waited = 0.0;
            c.asked &= aboard && speed <= 0.6;
        } else if speed < 0.25 {
            c.stood += dt;
            let settled = h.convoy.is_settled() || h.gate == Gate::Shut;
            if c.stood > 1.2 && !c.asked {
                if settled || c.waited > PATIENCE {
                    c.asked = true;
                    self.ask_how_to_cross();
                } else {
                    if c.waited == 0.0 {
                        // No automatic gearbox creeps on while one waits.
                        self.parked = true;
                        say = Some(tr("Tunggu sampai semua kendaraan parkir.").into());
                    }
                    c.waited += dt;
                }
            }
        }
        if let Some(text) = say {
            self.outing.say(text);
        }
    }

    /// The name of the port on the other side.
    fn other_port(&self) -> Option<String> {
        let shore = self.harbour.as_ref()?.shore.as_ref()?;
        Some(shore.manifest.ports.get(shore.port)?.name.clone())
    }

    /// The car stands on the deck of a ship that could sail.
    pub fn can_cross(&self) -> bool {
        let car = self.car.pose().position;
        self.harbour.as_ref().is_some_and(|h| {
            h.voyage().is_none()
                && h.shore.is_some()
                && h.is_aboard(car)
                && h.ship.frame().to_local(car).z.abs() < 47.0
        }) && self.outing.walker.is_none()
    }

    pub fn ask_how_to_cross(&mut self) {
        let (Some(name), Some(route)) = (self.other_port(), self.route()) else {
            self.outing.say(tr(
                "Kapal ini tidak berlayar. Peta pulau seberang belum ada.",
            ));
            return;
        };
        let title = fill("{} ke {}", &[&FERRY_NAME, &name]);
        let minutes = Voyage::short_minutes().round();
        let whole = duration(Voyage::hours(&route) * 3600.0);
        self.outing.menu = Some(Menu::new(
            &title,
            vec![
                (
                    fill("Versi singkat, sekitar {} menit", &[&minutes]),
                    Choice::Cross(Some(Pace::Short)),
                ),
                (
                    fill("Waktu nyata, sekitar {}", &[&whole]),
                    Choice::Cross(Some(Pace::Real)),
                ),
                (tr("Lewati, langsung sampai").into(), Choice::Cross(None)),
            ],
        ));
    }

    fn route(&self) -> Option<Route> {
        let h = self.harbour.as_ref()?;
        Some(Route::new(&h.quay(), &h.shore.as_ref()?.quay))
    }

    /// Ropes off. The car stays where it stands on the deck.
    pub fn cast_off(&mut self, pace: Pace) {
        let Some(route) = self.route().filter(|_| self.can_cross()) else {
            return;
        };
        let (Some(name), Some(h)) = (self.other_port(), &mut self.harbour) else {
            return;
        };
        let berth = Mount::of(h.ship.frame(), self.origin.origin());
        let pose = self.car.pose();
        self.crossing.car = (
            berth.to_local(pose.position),
            berth.turn.inverse() * pose.orientation,
        );
        h.convoy.leave_the_rest(&mut self.others);
        h.convoy.cast_off();
        h.cast_off(Voyage::new(route, pace));
        self.crossing.hoot = 3.5;
        self.car.leave(true);
        self.parked = true;
        self.inputs.vibrate(0.0, 0.0);
        self.ride();
        self.outing.say(fill(
            "Berangkat ke {}. Kamu boleh turun dan naik ke dek atas.",
            &[&name],
        ));
    }

    /// The car goes with the ship.
    fn ride(&mut self) {
        if let Some(ship) = self.afloat(1.0) {
            let (at, turn) = self.crossing.car;
            self.car.ride(&ship, &still_mount(), at, turn);
        }
    }

    /// One step of the physics under way.
    pub fn sail(&mut self, world: &Gd<World3D>, dt: f64) {
        let clock = self.clock;
        let day = self.atmosphere.day;
        let origin = self.origin.origin();
        let player = self.as_player();
        let Some(h) = &mut self.harbour else { return };
        let Some(v) = h.voyage_mut() else { return };
        let hours = v.advance(dt);
        let (frame, over, rush) = (v.frame(), v.is_over(), v.rush());
        let (film, turns) = (v.is_film(), v.wants_other_plane());
        let ends = v.ends();
        // Quiet water in the ports.
        let swell = (ends[0].min(ends[1]) / 90.0).clamp(0.0, 1.0) as f32;
        h.ship.sail(frame, swell);
        h.work(&[], origin, dt as f32);
        let shown = h.ship.mount(1.0, clock, origin);
        h.convoy.step(
            &mut self.others,
            &player,
            &shown,
            &still_mount(),
            world,
            dt as f32,
        );
        // The voyage keeps the time, not the usual clock.
        self.atmosphere.rush = rush.max(1.001);
        self.atmosphere.pass(hours);
        if self.atmosphere.day != day {
            self.atmosphere.new_day();
        }
        self.ride();
        let wish = if film || self.outing.menu.is_some() {
            Vec2::ZERO
        } else {
            self.inputs.walk_direction()
        };
        if let Some(w) = &mut self.outing.walker {
            let run = self.inputs.held("foot_run");
            w.step(wish, run, DVec2::ZERO, |_| true, dt as f32);
            // Through a gap in a railing somewhere: back beside the car.
            if w.position().up < still_mount().at.up + 2.0 {
                self.return_to_car();
            }
        }
        if turns && let Err(e) = self.reach_the_other_island() {
            godot_error!("{e}");
        }
        if over {
            self.land(false);
        }
    }

    /// Halfway. From here on everything counts in the plane of the island
    /// ahead. Only water is around, so nobody sees it.
    fn reach_the_other_island(&mut self) -> Result<(), String> {
        let Some(h) = &mut self.harbour else {
            return Ok(());
        };
        let Some(shore) = &h.shore else { return Ok(()) };
        let (folder, port, over) = (shore.folder.clone(), shore.port, shore.over());
        let manifest = shore.manifest.clone();
        let Some(v) = h.voyage_mut() else {
            return Ok(());
        };
        v.hand_over(over);
        let frame = v.frame();
        h.ship.jump(frame);
        self.open_island(&folder, manifest, frame.at, Some(port))?;
        self.ride();
        self.ride();
        Ok(())
    }

    /// Replaces the map. Everything of the old one is gone afterwards.
    fn open_island(
        &mut self,
        folder: &Path,
        manifest: RegionManifest,
        around: WorldPos,
        port: Option<usize>,
    ) -> Result<(), String> {
        let start = Instant::now();
        let atlas = read_atlas(folder)?;
        let world = self.parent.get_world_3d().ok_or("not in a world")?;
        self.origin = FloatingOrigin::new(around, ORIGIN_SHIFT_DISTANCE);
        let origin = self.origin.origin();
        self.projection = manifest.island.projection();
        self.atlas = atlas;
        self.others.leave();
        match &mut self.harbour {
            Some(h) => {
                h.settle(folder, &manifest, port, origin);
            }
            None => {
                self.harbour = Harbour::new(
                    folder,
                    &manifest,
                    self.parent.clone(),
                    world.get_space(),
                    origin,
                    self.streamer.look.clone(),
                )?;
            }
        }
        let streamer = Streamer::new(
            folder.to_owned(),
            manifest,
            self.parent.clone(),
            world.get_space(),
            origin,
            self.streamer.look.clone(),
        )?;
        let mut old = std::mem::replace(&mut self.streamer, streamer);
        old.close();
        self.scenery.move_to_origin(origin);
        self.scenery.rebuild();
        self.scenery.refresh();
        self.signals.move_to_origin(origin);
        self.last_view = around;
        self.crossing.switched_ms = start.elapsed().as_secs_f64() * 1000.0;
        Ok(())
    }

    /// The ramp goes down. `waits` keeps the car still for the loading screen.
    fn land(&mut self, waits: bool) {
        let feet = self.on_foot();
        let origin = self.origin.origin();
        let Some(h) = &mut self.harbour else { return };
        h.arrive(origin);
        h.convoy.land();
        let name = h.name().to_owned();
        // The ship has turned round in name only, so the car turns on it.
        let berth = Mount::of(h.ship.frame(), origin);
        let (at, turn) = self.crossing.car;
        let at = crate::convoy::turned(at);
        let turn = Quat::from_rotation_y(std::f32::consts::PI) * turn;
        self.car.ride(&berth, &berth, at, turn);
        self.car.ride(&berth, &berth, at, turn);
        if feet.is_none() && !waits {
            self.car.leave(false);
        }
        if let Some((at, yaw)) = feet {
            self.place_walker(at, yaw);
        }
        self.parked = true;
        self.crossing.arrived = true;
        self.crossing.hoot = if waits { 0.0 } else { 2.0 };
        self.crossing.stood = 0.0;
        self.atmosphere.rush = 1.0;
        self.scenery.refresh();
        self.outing
            .say(fill("Sampai di {}. Selamat jalan!", &[&name]));
    }

    /// Leaves out what is left of the voyage up to the other port.
    pub fn skip_ahead(&mut self) {
        if let Some(v) = self.harbour.as_mut().and_then(Harbour::voyage_mut) {
            v.skip();
        }
    }

    /// Everything a trip needs before the loading screen comes up.
    pub fn set_out(&mut self, trip: Trip) -> Result<(), String> {
        match trip {
            Trip::Ferry => {
                self.cast_off(Pace::Real);
                let Some(v) = self.harbour.as_mut().and_then(Harbour::voyage_mut) else {
                    return Ok(());
                };
                let hours = v.advance(f64::INFINITY);
                let frame = v.frame();
                if let Some(h) = &mut self.harbour {
                    h.ship.jump(frame);
                }
                self.atmosphere.pass(hours);
                self.reach_the_other_island()?;
                self.land(true);
                self.crossing.resumes = Some(Resume::OnDeck);
            }
            Trip::Road(to) => {
                if self.outing.walker.is_some() {
                    self.get_in();
                }
                let near = WorldPos::new(to.at.x, to.at.y, 0.0);
                match &to.folder {
                    Some(folder) => {
                        let manifest = read_manifest(folder)?;
                        if let Some(h) = &mut self.harbour {
                            h.convoy.clear(&mut self.others);
                        }
                        self.open_island(folder, manifest, near, Some(0))?;
                        let origin = self.origin.origin();
                        if let Some(h) = &mut self.harbour {
                            h.use_port(h.nearest(to.at).0, origin);
                        }
                    }
                    None => {
                        self.others.leave();
                        self.origin = FloatingOrigin::new(near, ORIGIN_SHIFT_DISTANCE);
                        let origin = self.origin.origin();
                        self.streamer.move_to_origin(origin);
                        self.scenery.move_to_origin(origin);
                        self.signals.move_to_origin(origin);
                        if let Some(h) = &mut self.harbour {
                            h.convoy.clear(&mut self.others);
                            h.use_port(h.nearest(to.at).0, origin);
                        }
                    }
                }
                self.atmosphere.pass(to.hours);
                let forward = self.car.forward();
                self.car.place(near, forward, Vec3::Y, self.origin.origin());
                self.car.leave(true);
                self.crossing.arrived = false;
                self.crossing.resumes = Some(Resume::OnRoad);
                self.outing
                    .say(fill("Sampai di {}. Selamat jalan!", &[&to.name]));
            }
        }
        Ok(())
    }

    /// The loading screen goes.
    pub fn resume(&mut self, how: Resume) {
        self.car.leave(false);
        if how == Resume::OnRoad {
            self.put_on_road();
        }
        self.parked = true;
        self.camera.snap(self.car.pose().orientation);
        self.last_view = self.player_position();
    }

    /// Places on both islands, for whoever does not want to drive there.
    pub fn choose_destination(&mut self) {
        let here = self.player_position().plane();
        let road = |km: f64| km * DETOUR / TRAVEL_KMH;
        let mut found: Vec<(f64, Destination)> = Vec::new();
        for place in &self.atlas.places {
            let at = DVec2::new(f64::from(place.at[0]), f64::from(place.at[1]));
            let km = at.distance(here) / 1000.0;
            let name = match place.kind {
                PlaceKind::Fuel => tr("SPBU").to_owned(),
                PlaceKind::Prayer => tr("Musholla").to_owned(),
                // Ports come with their names below.
                PlaceKind::Toilet | PlaceKind::Port => continue,
            };
            if km > 0.25 {
                let hours = road(km);
                found.push((
                    km,
                    Destination {
                        name,
                        folder: None,
                        at,
                        hours,
                    },
                ));
            }
        }
        if let Some(h) = &self.harbour {
            for (name, frame) in h.ports() {
                // On the road in front of the yard.
                let at = frame.to_world(Vec3::new(0.0, 0.0, 175.0)).plane();
                let km = at.distance(here) / 1000.0;
                if km > 0.25 {
                    let (name, hours) = (name.to_owned(), road(km));
                    found.push((
                        km,
                        Destination {
                            name,
                            folder: None,
                            at,
                            hours,
                        },
                    ));
                }
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found.truncate(5);
        let mut items: Vec<(String, Choice)> = found
            .iter()
            .enumerate()
            .map(|(i, (km, d))| {
                let km = format!("{km:.1}");
                (fill("{}, {} km", &[&d.name, &km]), Choice::Go(i))
            })
            .collect();
        let mut list: Vec<Destination> = found.into_iter().map(|f| f.1).collect();
        let shore = self.harbour.as_ref().and_then(|h| h.shore.as_ref());
        if let (Some(shore), Some(route)) = (shore, self.route()) {
            let spawn = shore.manifest.spawn;
            let km = here.distance(self.harbour.as_ref().map_or(here, |h| h.frame().at.plane()));
            items.push((
                fill("Naik feri ke {}", &[&shore.manifest.name]),
                Choice::Go(list.len()),
            ));
            list.push(Destination {
                name: shore.manifest.name.clone(),
                folder: Some(shore.folder.clone()),
                at: DVec2::new(spawn.east, spawn.north),
                hours: road(km / 1000.0) + 0.5 + Voyage::hours(&route),
            });
        }
        self.crossing.destinations = list;
        self.outing.menu = Some(Menu::new(tr("Perjalanan cepat"), items));
    }

    /// One of the pictures of the short version is on.
    pub fn film(&self) -> bool {
        self.voyage().is_some_and(Voyage::is_film)
    }

    pub fn film_dark(&self) -> f32 {
        self.voyage().map_or(0.0, Voyage::dark)
    }

    pub fn film_shot(&self, t: f32) -> Option<Shot> {
        let (eye, to) = self.voyage()?.camera()?;
        // Off the ship, so its rolling is seen.
        let mut mount = self.afloat(t)?;
        mount.turn = Quat::from_rotation_y(-self.ship_yaw());
        let way = mount.turn * (to - eye);
        Some(Shot {
            eye: mount.to_world(eye),
            yaw: way.x.atan2(-way.z),
            pitch: way.y.atan2(Vec2::new(way.x, way.z).length()),
            fov: 55.0,
        })
    }

    /// What the corner of the screen says about the sea.
    pub fn at_sea(&self) -> Option<String> {
        let h = self.harbour.as_ref()?;
        if let Some(v) = h.voyage() {
            let left = duration(v.left());
            let name = if v.handed_over {
                h.name().to_owned()
            } else {
                self.other_port()?
            };
            return Some(fill("Tiba di {} dalam {}", &[&name, &left]));
        }
        let (i, away) = h.nearest(self.player_position().plane());
        (away < 1200.0 && i == h.frame_index()).then(|| {
            let away = (away / 10.0).round() * 10.0;
            format!("{} {away:.0} m", h.name())
        })
    }

    /// How loud the engines of the ship are to somebody here.
    pub fn hears_ship(&self, p: WorldPos) -> f32 {
        let Some(h) = &self.harbour else { return 0.0 };
        let l = h.ship.frame().to_local(p).abs() - Vec3::new(9.0, 20.0, 52.0);
        let away = l.max(Vec3::ZERO).length();
        let work = if h.voyage().is_some() { 1.0 } else { 0.35 };
        work / (1.0 + (away / 18.0).powi(2))
    }

    /// Under the roof of the car deck.
    pub fn is_under_deck(&self, p: WorldPos) -> bool {
        let Some(h) = &self.harbour else { return false };
        let l = h.ship.frame().to_local(p);
        l.x.abs() < 7.4 && l.z.abs() < 52.0 && (3.0..8.4).contains(&l.y)
    }
}
