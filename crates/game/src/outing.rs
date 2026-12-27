//! Everything besides driving: getting out, walking, stops, meals, sleep.

use crate::areas::Announcer;
use crate::camera::View;
use crate::car::Car;
use crate::controls::{menu_hints, typing_hints};
use crate::crossing::Trip;
use crate::custom::Look;
use crate::drive_world::Drive;
use crate::garage::{Garage, saved_look, saved_plate};
use crate::interlude::{Interlude, Shot, Sleep};
use crate::lang::{self, fill, is_english, tr};
use crate::photo::Photo;
use crate::stops::*;
use crate::streamer::Streamer;
use crate::traffic::{LEVELS, save_level};
use crate::voyage::Pace;
use crate::walker::Walker;
use geo::WorldPos;
use glam::{DVec2, Quat, Vec3};
use godot::prelude::*;
use map_format::ObjectKind;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use vehicle_core::{ControlFilter, FuelKind};

/// The driver's door, on the right, and where one stands after getting out.
const DOOR_REACH: f64 = 1.5;
/// The hose of a pump reaches a car this near.
const HOSE: f64 = 5.5;
const LITRES_PER_SECOND: f32 = 2.0;
const WAKE_AT: f64 = 5.5;
const MESSAGE_SECONDS: f32 = 6.0;
/// Stops within this distance are announced.
const SIGHT: f64 = 600.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Choice {
    GetOut,
    Garage,
    Map,
    Photo,
    /// More or fewer other vehicles.
    Traffic,
    MotionBlur,
    Smoke,
    SleepTillMorning,
    Nap,
    CallForFuel,
    FillUp,
    Fill(f32),
    Eat(Meal),
    /// Over the sea: all of it, in short, or not at all.
    Cross(Option<Pace>),
    AskCross,
    SkipAhead,
    /// Somewhere without driving there.
    Travel,
    Go(usize),
    Language,
    /// The same, and asks again how to start.
    StartLanguage,
    /// Back to where a map and a place are chosen.
    FirstScreen,
    Quit,
    Nothing,
}

/// Named in itself, for those who cannot read the current one.
const OTHER_LANGUAGE: [&str; 2] = ["Language: English", "Bahasa: Indonesia"];

pub struct Menu {
    pub title: String,
    pub items: Vec<(String, Choice)>,
    pub selected: usize,
}

impl Menu {
    pub fn new(title: &str, items: Vec<(String, Choice)>) -> Self {
        let mut items = items;
        items.push((tr("Batal").into(), Choice::Nothing));
        Self {
            title: title.into(),
            items,
            selected: 0,
        }
    }

    fn step(&mut self, by: isize) {
        let count = self.items.len() as isize;
        self.selected = (self.selected as isize + by).rem_euclid(count) as usize;
    }
}

/// What a press of "use" does here.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Offer {
    GetIn,
    At(Spot, WorldPos, f32),
}

/// Where to, when the player ends the drive.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Leaves {
    ForFirstScreen,
    Game,
}

#[derive(Default)]
pub struct Outing {
    /// Present while the player is on foot.
    pub walker: Option<Walker>,
    pub interlude: Option<Interlude>,
    pub menu: Option<Menu>,
    pub garage: Option<Garage>,
    pub photo: Option<Photo>,
    pub big_map: bool,
    pub leaves: Option<Leaves>,
    message: String,
    message_left: f32,
    /// Litres still to go in.
    filling: Option<f32>,
    filled: f32,
    washed: bool,
    prayed: Vec<(u32, Prayer)>,
    offer: Option<Offer>,
    nearby: String,
    nearby_age: f32,
    announcer: Announcer,
}

impl Outing {
    pub fn is_driving(&self) -> bool {
        self.walker.is_none() && self.interlude.is_none() && self.garage.is_none()
    }

    pub fn say(&mut self, text: impl Into<String>) {
        self.message = text.into();
        self.message_left = MESSAGE_SECONDS;
    }

    pub fn has_water(&self) -> f32 {
        match &self.interlude {
            Some(Interlude::Activity { what, .. }) if what.has_water() => 1.0,
            _ if self.filling.is_some() => 0.25,
            _ => 0.0,
        }
    }
}

impl Drive {
    /// The one the world is built around.
    pub fn player_position(&self) -> WorldPos {
        match self.on_foot() {
            Some((at, _)) => at,
            None => self.car.pose().position,
        }
    }

    /// Menus, walking around and interludes, once per drawn frame.
    pub fn live(&mut self, dt: f32) {
        self.outing.message_left -= dt;
        self.outing.nearby_age -= dt;
        if self.outing.nearby_age <= 0.0 {
            self.outing.nearby_age = 1.0;
            self.outing.nearby = self.stops_in_sight();
            // Where the sun stands depends on how far north this is.
            let here = self.projection.inverse(self.player_position().plane());
            self.atmosphere.latitude = here.lat;
        }
        self.name_the_area(dt);
        self.inputs.in_menu = self.outing.menu.is_some();
        let film = self.film();
        if film || self.outing.interlude.is_some() || self.outing.menu.is_some() {
            self.inputs.forget_mouse();
        }
        if film && self.inputs.pressed("menu_ok") {
            self.skip_ahead();
        }
        if film {
            // Nothing else until the picture is over.
        } else if self.outing.interlude.is_some() {
            self.play_interlude(dt);
        } else if self.outing.garage.is_some() {
            self.use_garage(dt);
        } else if self.outing.menu.is_some() {
            self.use_menu();
        } else if self.outing.walker.is_some() {
            self.look_around(dt);
            self.fill_tank(dt);
        } else if self.inputs.pressed("car_photo") {
            self.start_photo();
        } else if self.inputs.pressed("car_menu") {
            self.open_car_menu();
        }
    }

    /// Says where the player comes to, while nothing else covers the view.
    fn name_the_area(&mut self, dt: f32) {
        let o = &self.outing;
        let covered = self.film()
            || o.interlude.is_some()
            || o.garage.is_some()
            || o.photo.is_some()
            || o.menu.is_some()
            || o.big_map;
        // The sample map is an invented place.
        if covered || self.streamer.island.manifest.synthetic {
            return;
        }
        let at = self.player_position().plane();
        let place = self.projection.inverse(at);
        self.outing.announcer.update(at, place, f64::from(dt));
    }

    /// "Raizan (real life: Pajero Sport, Fortuner)"
    pub fn car_title(&self) -> String {
        self.car.params.title()
    }

    pub fn open_car_menu(&mut self) {
        if self.car.vehicle.telemetry().speed.abs() > 0.6 {
            self.outing.say(tr("Berhenti dulu."));
            return;
        }
        let morning = fill("Tidur sampai pagi, bangun {}", &[&clock(WAKE_AT)]);
        let bike = self.car.is_bike();
        let out = if bike {
            tr("Turun dari motor")
        } else {
            tr("Keluar dari mobil")
        };
        let mut items = vec![(out.to_owned(), Choice::GetOut)];
        if self.is_sailing() {
            items.push((
                tr("Lewati sisa penyeberangan").to_owned(),
                Choice::SkipAhead,
            ));
        } else if self.can_cross() {
            items.insert(0, (tr("Berlayar").to_owned(), Choice::AskCross));
        }
        if !bike && !self.is_sailing() {
            // Nobody sleeps on a motorcycle.
            items.push((morning, Choice::SleepTillMorning));
            items.push((tr("Istirahat dua jam").to_owned(), Choice::Nap));
        }
        if !self.is_sailing() {
            items.extend([
                (tr("Ganti dan kustom kendaraan").to_owned(), Choice::Garage),
                (tr("Perjalanan cepat").to_owned(), Choice::Travel),
            ]);
        }
        items.extend([
            (tr("Mode foto").to_owned(), Choice::Photo),
            (tr("Peta besar").to_owned(), Choice::Map),
            (
                fill("Lalu lintas: {}", &[&tr(LEVELS[self.others.level()])]),
                Choice::Traffic,
            ),
            (self.blur_title(), Choice::MotionBlur),
            (self.smoke_title(), Choice::Smoke),
            (
                OTHER_LANGUAGE[usize::from(is_english())].to_owned(),
                Choice::Language,
            ),
        ]);
        if self.car.vehicle.telemetry().fuel_l < 0.5 {
            items.push((
                tr("Telepon bantuan: minta diantar 10 liter").to_owned(),
                Choice::CallForFuel,
            ));
        }
        items.extend([
            (tr("Menu awal").to_owned(), Choice::FirstScreen),
            (tr("Keluar dari game").to_owned(), Choice::Quit),
        ]);
        self.outing.menu = Some(Menu::new(&self.car_title(), items));
    }

    /// Asked before the first metre.
    pub fn ask_before_start(&mut self) {
        self.outing.menu = Some(Menu {
            title: self.car_title(),
            items: vec![
                (tr("Langsung jalan").into(), Choice::Nothing),
                (tr("Pilih kendaraan dulu").into(), Choice::Garage),
                (
                    OTHER_LANGUAGE[usize::from(is_english())].into(),
                    Choice::StartLanguage,
                ),
            ],
            selected: 0,
        });
    }

    pub fn enter_garage(&mut self) {
        self.outing.garage = Some(Garage::new(&self.car.look, self.car.params.air_horns()));
        self.outing.big_map = false;
        self.parked = true;
        self.inputs.walk(true);
    }

    fn use_menu(&mut self) {
        let Some(menu) = &mut self.outing.menu else {
            return;
        };
        if self.inputs.pressed("menu_up") {
            menu.step(-1);
        }
        if self.inputs.pressed("menu_down") {
            menu.step(1);
        }
        if self.inputs.pressed("menu_back") {
            self.outing.menu = None;
        } else if self.inputs.pressed("menu_ok") {
            let choice = menu.items[menu.selected].1;
            self.outing.menu = None;
            self.choose(choice);
        }
    }

    fn blur_title(&self) -> String {
        let state = if self.blur.on { "nyala" } else { "mati" };
        fill("Blur gerak: {}", &[&tr(state)])
    }

    /// The same without the menu.
    pub fn switch_blur(&mut self) {
        self.blur.switch();
        let state = self.blur_title();
        self.outing.say(state);
    }

    fn smoke_title(&self) -> String {
        let state = if self.smoke.on { "nyala" } else { "mati" };
        fill("Asap knalpot: {}", &[&tr(state)])
    }

    pub fn switch_smoke(&mut self) {
        self.smoke.switch();
        let state = self.smoke_title();
        self.outing.say(state);
    }

    /// The menu stays open after a setting, to try the next one.
    fn reopen_at(&mut self, setting: fn(&Choice) -> bool) {
        self.open_car_menu();
        if let Some(menu) = &mut self.outing.menu {
            menu.selected = menu.items.iter().position(|i| setting(&i.1)).unwrap_or(0);
        }
    }

    pub fn choose(&mut self, choice: Choice) {
        match choice {
            Choice::Nothing => {}
            Choice::GetOut => self.get_out(),
            Choice::Garage => self.enter_garage(),
            Choice::Photo => self.start_photo(),
            Choice::Map => self.outing.big_map = !self.outing.big_map,
            Choice::Traffic => {
                let level = (self.others.level() + 1) % LEVELS.len();
                self.others.set_level(level);
                save_level(level);
                self.reopen_at(|c| matches!(c, Choice::Traffic));
            }
            Choice::MotionBlur => {
                self.blur.switch();
                self.reopen_at(|c| matches!(c, Choice::MotionBlur));
            }
            Choice::Smoke => {
                self.smoke.switch();
                self.reopen_at(|c| matches!(c, Choice::Smoke));
            }
            Choice::SleepTillMorning => {
                let hours = (WAKE_AT - self.atmosphere.hour).rem_euclid(24.0);
                self.sleep(if hours < 1.0 { hours + 24.0 } else { hours });
            }
            Choice::Nap => self.sleep(2.0),
            Choice::AskCross => self.ask_how_to_cross(),
            Choice::Cross(Some(pace)) => self.cast_off(pace),
            Choice::Cross(None) => self.crossing.trip = Some(Trip::Ferry),
            Choice::SkipAhead => self.skip_ahead(),
            Choice::Travel => self.choose_destination(),
            Choice::Go(i) => {
                let to = self.crossing.destinations.get(i).cloned();
                self.crossing.trip = to.map(Trip::Road);
            }
            Choice::Language => lang::switch(),
            Choice::FirstScreen => self.outing.leaves = Some(Leaves::ForFirstScreen),
            Choice::Quit => self.outing.leaves = Some(Leaves::Game),
            Choice::StartLanguage => {
                lang::switch();
                self.ask_before_start();
            }
            Choice::CallForFuel => {
                self.atmosphere.pass(0.75);
                self.car.vehicle.refuel(10.0);
                self.outing
                    .say(tr("Bantuan datang setelah 45 menit membawa 10 liter."));
            }
            Choice::FillUp => self.start_filling(f32::INFINITY),
            Choice::Fill(litres) => self.start_filling(litres),
            Choice::Eat(meal) => self.start(Activity::Eat(meal)),
        }
    }

    /// Standing room beside a door that nothing blocks.
    pub fn get_out(&mut self) {
        let q = self.car.pose().orientation;
        let spot = self
            .car
            .doors()
            .map(|door| self.car.beside(door))
            .into_iter()
            .find(|p| self.is_free(*p));
        let Some(mut at) = spot else {
            self.outing.say(tr("Tidak ada ruang untuk keluar di sini."));
            return;
        };
        self.car.leave(true);
        self.filter = ControlFilter::default();
        self.inputs.vibrate(0.0, 0.0);
        at.up = self.floor_below(at) + 0.05;
        // Look over the bonnet, a little away from the car.
        let f = q * Vec3::NEG_Z;
        let yaw = f.x.atan2(-f.z);
        self.outing.walker = Some(Walker::new(&mut self.parent));
        self.place_walker(at, yaw + 0.25);
        self.outing.offer = None;
        self.scenery.refresh();
        self.inputs.walk(true);
    }

    /// Another vehicle on the same spot. Its tank is as full as the old one's.
    pub fn change_car(&mut self, id: &'static str) {
        if id == self.car.id {
            return;
        }
        let old = &self.car;
        let share = old.vehicle.telemetry().fuel_l / old.params.fuel().tank_l;
        let mut car = match Car::new(id, Some(share), &mut self.parent) {
            Ok(car) => car,
            Err(e) => {
                godot_error!("{e}");
                return;
            }
        };
        car.set_look(
            saved_look(id).unwrap_or_else(|| Look::stock().with_air_horns(car.params.air_horns())),
        );
        if let Some(number) = saved_plate(id) {
            car.set_plate(number);
        }
        let q = old.pose().orientation;
        let road = old.beside(Vec3::NEG_Y * old.vehicle.ride_height());
        car.place(road, q * Vec3::NEG_Z, q * Vec3::Y, self.origin.origin());
        if let Some(world) = self.parent.get_world_3d() {
            car.enter(&world);
        }
        let mode = old.vehicle.telemetry().mode;
        car.vehicle.set_mode(mode);
        self.effects.follow(&mut car);
        self.car = car;
        self.camera.fit(&self.car.shape, self.car.is_bike());
        self.camera.snap(q);
    }

    fn is_free(&mut self, p: WorldPos) -> bool {
        use godot::classes::{PhysicsShapeQueryParameters3D, SphereShape3D};
        let Some(world) = self.parent.get_world_3d() else {
            return false;
        };
        let mut ball = SphereShape3D::new_gd();
        ball.set_radius(0.32);
        let mut query = PhysicsShapeQueryParameters3D::new_gd();
        query.set_shape(&ball);
        query.set_collision_mask(crate::streamer::OBSTACLE_LAYER | crate::car::CAR_LAYER);
        let at = self.solid_point(p) + Vec3::Y * 0.35;
        query.set_transform(Transform3D::new(
            Basis::IDENTITY,
            crate::convert::to_godot(at),
        ));
        world
            .get_direct_space_state()
            .is_some_and(|mut space| space.intersect_shape(&query).is_empty())
    }

    pub fn get_in(&mut self) {
        self.outing.walker = None;
        self.outing.filling = None;
        self.outing.offer = None;
        // Under way it stays where it is, with the engine off.
        if !self.is_sailing() {
            self.car.leave(false);
        }
        self.filter = ControlFilter::default();
        self.parked = true;
        self.camera.snap(self.car.pose().orientation);
        self.scenery.refresh();
        self.inputs.walk(false);
    }

    /// Beside the car again, for whoever got lost or stuck.
    pub fn return_to_car(&mut self) {
        let mut at = self.car.beside(self.car.doors()[0]);
        at.up = self.floor_below(at) + 0.05;
        let to = self.car.pose().position.plane() - at.plane();
        self.place_walker(at, to.x.atan2(to.y) as f32);
    }

    /// For tests: a view as in [`view_at`], with the feet on the floor there.
    pub fn stand_at(&mut self, place: &str) {
        let Some(shot) = view_at(&self.streamer, self.player_position(), place) else {
            return;
        };
        let origin = self.origin.origin();
        if let Some(w) = &mut self.outing.walker {
            let mut at = shot.eye;
            at.up += 0.45;
            w.place(at, shot.yaw, origin);
        }
        self.scenery.refresh();
    }

    /// For screenshots: begins on foot at a place.
    pub fn begin_on_foot(&mut self, place: &str) {
        self.get_out();
        self.stand_at(place);
    }

    pub fn face(&mut self, place: &str) {
        let shot = view_at(&self.streamer, self.player_position(), place);
        if let (Some(shot), Some(w)) = (shot, &mut self.outing.walker) {
            w.yaw = shot.yaw;
        }
    }

    pub fn park_at(&mut self, place: &str) {
        let Some(shot) = view_at(&self.streamer, self.player_position(), place) else {
            return;
        };
        let forward = Quat::from_rotation_y(-shot.yaw) * Vec3::NEG_Z;
        let mut at = shot.eye;
        // The concrete lies above the ground.
        at.up = self.streamer.ground_height(at.plane()).unwrap_or(at.up) + 0.2;
        self.car.place(at, forward, Vec3::Y, self.origin.origin());
        self.parked = true;
        self.camera.snap(self.car.pose().orientation);
        self.scenery.refresh();
    }

    fn look_around(&mut self, dt: f32) {
        let [right, up] = self.inputs.look_on_foot(dt);
        if let Some(w) = &mut self.outing.walker {
            w.turn(right, up);
        }
        if self.inputs.pressed("foot_photo") {
            self.start_photo();
            return;
        }
        if self.inputs.pressed("foot_map") {
            self.outing.big_map = !self.outing.big_map;
        }
        if self.inputs.pressed("foot_to_car") {
            self.return_to_car();
        }
        self.outing.offer = self.find_offer();
        if self.inputs.pressed("foot_use")
            && let Some(offer) = self.outing.offer
        {
            self.accept(offer);
        }
    }

    /// The thing in reach that the player looks at most directly.
    fn find_offer(&self) -> Option<Offer> {
        let (here, yaw) = self.on_foot()?;
        let looking = DVec2::new(f64::from(yaw.sin()), f64::from(yaw.cos()));
        let mut best: Option<(f64, Offer)> = None;
        let mut consider = |distance: f64, reach: f64, middle: DVec2, offer: Offer| {
            if distance >= reach {
                return;
            }
            let to = middle - here.plane();
            // Standing on it, any direction will do.
            let aside = 1.0 - to.normalize_or(looking).dot(looking);
            let score = distance / reach + aside * (to.length() / 0.5).min(1.0);
            if best.is_none_or(|b| score < b.0) {
                best = Some((score, offer));
            }
        };
        let car = self.car.pose().position.plane();
        for door in self.car.doors().into_iter().take(2) {
            let p = self.car.beside(door);
            // Not through the floor of the deck above.
            if (p.up - here.up).abs() < 2.4 {
                let away = p.plane().distance(here.plane());
                consider(away, DOOR_REACH, car, Offer::GetIn);
            }
        }
        for (spot, at, yaw, reach) in spots_near(&self.streamer, here, 40.0) {
            if (at.up - here.up).abs() < 1.6 {
                let p = at.plane();
                consider(
                    p.distance(here.plane()),
                    f64::from(reach),
                    p,
                    Offer::At(spot, at, yaw),
                );
            }
        }
        best.map(|b| b.1)
    }

    fn accept(&mut self, offer: Offer) {
        let (spot, at, _) = match offer {
            Offer::GetIn => return self.get_in(),
            Offer::At(spot, at, yaw) => (spot, at, yaw),
        };
        let hour = self.atmosphere.hour;
        match spot {
            Spot::Pump(kind) => {
                let car = self.car.pose().position.plane();
                let t = self.car.vehicle.telemetry();
                let room = self.car.params.fuel().tank_l - t.fuel_l;
                let wanted = pump_for(self.car.params.fuel().name);
                if self.outing.filling.take().is_some() {
                    self.outing.say(tr("Pengisian dihentikan."));
                } else if kind != wanted {
                    let right = pump_name(wanted);
                    self.outing.say(fill(
                        "Kendaraan ini memakai {}. Pakai pompa {}.",
                        &[&right, &right],
                    ));
                } else if car.distance(at.plane()) > HOSE {
                    self.outing
                        .say(tr("Selang tidak sampai. Dekatkan kendaraan ke pompa."));
                } else if room < 0.5 {
                    self.outing.say(tr("Tangki sudah penuh."));
                } else {
                    let mut items = vec![(
                        fill("Isi penuh, {} liter", &[&room.round()]),
                        Choice::FillUp,
                    )];
                    if room > 20.0 {
                        items.push((tr("Isi 20 liter").into(), Choice::Fill(20.0)));
                    }
                    let title = match kind {
                        Pump::Diesel => tr("Pompa solar"),
                        Pump::Petrol => tr("Pompa bensin 92"),
                    };
                    self.outing.menu = Some(Menu::new(title, items));
                }
            }
            Spot::Toilet => self.start(Activity::UseToilet),
            Spot::Sink => self.start(Activity::WashHands),
            Spot::Wudu => self.start(Activity::Wudu),
            Spot::Air => self.start(Activity::CheckTyres),
            Spot::Prayer => {
                let times = self.atmosphere.prayer_times();
                let (next, start) = times.next(hour);
                let next = fill("{} pukul {}", &[&next.name(), &clock(start)]);
                match times.current(hour) {
                    None => self.outing.say(fill("Belum masuk waktu. {}.", &[&next])),
                    Some(p) if self.outing.prayed.contains(&(self.prayer_day(p), p)) => self
                        .outing
                        .say(fill("Sudah sholat {}. Berikutnya {}.", &[&p.name(), &next])),
                    Some(_) if !self.outing.washed => self
                        .outing
                        .say(tr("Belum berwudu. Tempat wudu ada di samping musholla.")),
                    Some(p) => self.start(Activity::Pray(p)),
                }
            }
            Spot::Stall => {
                let items = Meal::STALL.map(|m| (m.name().to_owned(), Choice::Eat(m)));
                self.outing.menu = Some(Menu::new(tr("Warung"), items.into()));
            }
            Spot::Shop => {
                let items = Meal::SHOP.map(|m| (m.name().to_owned(), Choice::Eat(m)));
                self.outing.menu = Some(Menu::new(tr("Toko"), items.into()));
            }
        }
    }

    /// Isya lasts past midnight and still belongs to the day before.
    fn prayer_day(&self, p: Prayer) -> u32 {
        let late = p == Prayer::Isya && self.atmosphere.hour < 12.0;
        self.atmosphere.day - u32::from(late)
    }

    fn start(&mut self, what: Activity) {
        let Some(w) = &self.outing.walker else {
            return;
        };
        let mut at = w.position();
        let mut yaw = w.yaw;
        if let Some(Offer::At(spot, place, front)) = self.outing.offer {
            match spot {
                // Behind the niche's end of the room, facing Mecca.
                Spot::Prayer => {
                    at = place;
                    at.up = w.position().up;
                    yaw = front + PI;
                }
                Spot::Wudu | Spot::Sink => yaw = front + FRAC_PI_2,
                // On the bench, looking at the road.
                Spot::Stall => yaw = front,
                _ => {}
            }
        }
        self.outing.interlude = Some(Interlude::Activity {
            what,
            at,
            yaw,
            time: 0.0,
        });
    }

    fn sleep(&mut self, hours: f64) {
        let car = self.car.pose().position;
        let ground = self.streamer.ground_height(car.plane()).unwrap_or(car.up);
        self.car.leave(true);
        self.inputs.vibrate(0.0, 0.0);
        self.outing.interlude = Some(Interlude::Sleep(Sleep::new(
            (self.atmosphere.day, self.atmosphere.hour),
            hours,
            car,
            ground,
            |p| self.streamer.ground_height(p),
        )));
    }

    fn play_interlude(&mut self, dt: f32) {
        let skip = self.inputs.pressed("menu_ok") || self.inputs.pressed("menu_back");
        let Some(interlude) = &mut self.outing.interlude else {
            return;
        };
        if let (Interlude::Sleep(s), true) = (&mut *interlude, skip) {
            s.skip();
        }
        let over = interlude.advance(dt);
        match interlude {
            Interlude::Sleep(s) => {
                let day = self.atmosphere.day;
                // Counted in days, so that a night of more than 24 hours is one.
                let nights = f64::from(day - s.day);
                let left = s.hour() - (24.0 * nights + self.atmosphere.hour);
                self.atmosphere.pass(left.max(0.0));
                self.atmosphere.rush = s.rush().max(1.001);
                if self.atmosphere.day != day {
                    self.atmosphere.new_day();
                }
                if over {
                    self.wake_up();
                }
            }
            &mut Interlude::Activity { what, .. } => {
                let (seconds, minutes) = what.duration();
                self.atmosphere
                    .pass(minutes / 60.0 * f64::from(dt / seconds));
                if over {
                    self.finish(what);
                }
            }
        }
    }

    fn wake_up(&mut self) {
        self.outing.interlude = None;
        self.outing.washed = false;
        self.atmosphere.rush = 1.0;
        self.car.leave(false);
        self.parked = true;
        self.camera.snap(self.car.pose().orientation);
        let hour = self.atmosphere.hour;
        let greeting = match hour {
            h if h < 10.5 => tr("Selamat pagi"),
            h if h < 15.0 => tr("Selamat siang"),
            h if h < 18.3 => tr("Selamat sore"),
            _ => tr("Selamat malam"),
        };
        self.outing.say(fill(
            "{}. Hari ke-{}, pukul {}. {}.",
            &[
                &greeting,
                &self.atmosphere.day,
                &clock(hour),
                &self.atmosphere.weather.name(),
            ],
        ));
        self.save_journey();
    }

    fn finish(&mut self, what: Activity) {
        self.outing.interlude = None;
        let text = match what {
            Activity::UseToilet => {
                self.outing.washed = false;
                tr("Lega. Wastafel ada di ujung.").to_owned()
            }
            Activity::WashHands => tr("Tangan bersih.").to_owned(),
            Activity::Wudu => {
                self.outing.washed = true;
                tr("Wudu selesai.").to_owned()
            }
            Activity::Pray(p) => {
                let day = self.prayer_day(p);
                self.outing.prayed.push((day, p));
                fill("Sholat {} selesai.", &[&p.name()])
            }
            Activity::Eat(m) => fill("{} habis. Siap jalan lagi.", &[&m.name()]),
            Activity::CheckTyres => tr("Angin keempat ban sudah pas.").to_owned(),
        };
        self.outing.say(text);
    }

    fn start_filling(&mut self, litres: f32) {
        let t = self.car.vehicle.telemetry();
        let room = self.car.params.fuel().tank_l - t.fuel_l;
        self.outing.filling = Some(litres.min(room));
        self.outing.filled = 0.0;
    }

    fn fill_tank(&mut self, dt: f32) {
        let Some(left) = self.outing.filling else {
            return;
        };
        let added = self.car.vehicle.refuel((LITRES_PER_SECOND * dt).min(left));
        self.outing.filled += added;
        let left = left - added;
        self.outing.filling = (left > 0.001 && added > 0.0).then_some(left);
        let filled = self.outing.filled;
        let name = fuel_name(self.car.params.fuel().name);
        let litres = format!("{filled:.1}");
        let text = if self.outing.filling.is_some() {
            fill("Mengisi {}: {} liter", &[&name, &litres])
        } else {
            fill("Selesai: {} liter {}.", &[&litres, &name])
        };
        self.outing.say(text);
    }

    /// The camera when it does not follow the car.
    pub fn free_shot(&self, t: f32) -> Option<Shot> {
        if let Some(p) = &self.outing.photo {
            return Some(p.shot());
        }
        if let Some(shot) = self.film_shot(t) {
            return Some(shot);
        }
        if let Some(shot) = self.outing.interlude.as_ref().and_then(Interlude::shot) {
            return Some(shot);
        }
        if let Some(g) = &self.outing.garage {
            let f = self.car.forward();
            return Some(g.shot(
                self.car.pose().position,
                self.car.beside(self.car.shape.eyes),
                f.x.atan2(-f.z),
                self.car.shape.size,
            ));
        }
        let (eye, yaw) = self.eyes_on_foot(t)?;
        Some(Shot {
            eye,
            yaw,
            pitch: self.outing.walker.as_ref()?.pitch,
            fov: 70.0,
        })
    }

    /// Ears in the cabin, for the sound.
    pub fn is_inside(&self) -> bool {
        self.camera.view == View::Cabin && self.outing.is_driving()
    }

    fn stops_in_sight(&self) -> String {
        let here = self.player_position();
        let mut found: Vec<(f64, &str)> = Vec::new();
        for (chunk, o) in self.streamer.objects_near(here.plane(), SIGHT) {
            let name = match o.kind {
                ObjectKind::FuelStation => tr("SPBU"),
                ObjectKind::PrayerRoom | ObjectKind::Surau => tr("Musholla"),
                ObjectKind::Restroom => tr("Toilet"),
                _ => continue,
            };
            let at = o.position.to_world(chunk.origin());
            let distance = at.plane().distance(here.plane());
            match found.iter_mut().find(|f| f.1 == name) {
                Some(f) => f.0 = f.0.min(distance),
                None => found.push((distance, name)),
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        let stops = found
            .iter()
            .map(|(d, name)| format!("{name} {:.0} m", (d / 10.0).round() * 10.0));
        self.at_sea()
            .into_iter()
            .chain(stops)
            .collect::<Vec<_>>()
            .join("  |  ")
    }

    fn prompt(&self) -> String {
        if let Some(p) = &self.outing.photo {
            return p.caption();
        }
        if self.outing.menu.is_some() || self.outing.interlude.is_some() {
            return String::new();
        }
        let action = match self.outing.offer {
            Some(Offer::GetIn) if self.car.is_bike() => tr("Naik motor"),
            Some(Offer::GetIn) => tr("Masuk mobil"),
            Some(Offer::At(spot, ..)) => match spot {
                Spot::Pump(_) if self.outing.filling.is_some() => tr("Hentikan pengisian"),
                Spot::Pump(Pump::Diesel) => tr("Pompa solar"),
                Spot::Pump(Pump::Petrol) => tr("Pompa bensin 92 (real life: Pertamax)"),
                Spot::Toilet => tr("Pakai toilet"),
                Spot::Sink => tr("Cuci tangan"),
                Spot::Wudu => tr("Berwudu"),
                Spot::Prayer => tr("Sholat"),
                Spot::Stall => tr("Pesan makan atau minum"),
                Spot::Shop => tr("Beli minum dan camilan"),
                Spot::Air => tr("Periksa angin ban"),
            },
            None => return String::new(),
        };
        format!("{}  {action}", self.inputs.name_of("foot_use"))
    }

    /// Adds what the HUD shows besides driving.
    pub fn describe(&self, out: &mut VarDictionary) {
        let o = &self.outing;
        let text = |s: &str| GString::from(s).to_variant();
        let mut set = |key: &str, value: Variant| out.set(key, &value);
        let film = self.film();
        let mode = match (&o.interlude, &o.walker) {
            _ if o.photo.is_some() => "photo",
            _ if film => "film",
            (Some(_), _) => "film",
            _ if o.garage.is_some() => "garage",
            (None, Some(_)) => "foot",
            _ => "car",
        };
        set("mode", text(mode));
        set("prompt", text(&self.prompt()));
        let message = if o.message_left > 0.0 {
            o.message.as_str()
        } else {
            ""
        };
        set("message", text(message));
        let shooting = o.photo.as_ref().is_some_and(Photo::is_shooting);
        set("shooting", shooting.to_variant());
        set("nearby", text(&o.nearby));
        set("area_count", o.announcer.count.to_variant());
        if let Some(area) = o.announcer.area() {
            let line = if area.is_city {
                "Kota di {}"
            } else {
                "Kabupaten di {}"
            };
            set("area", text(&area.name.to_uppercase()));
            set("area_line", text(&fill(line, &[&area.province])));
        }
        let dark = o.interlude.as_ref().map_or(0.0, Interlude::dark);
        let dark = dark.max(self.film_dark());
        set("dark", dark.to_variant());
        let caption = match &o.interlude {
            Some(Interlude::Sleep(_)) => {
                format!("{}  {}", self.inputs.name_of("menu_ok"), tr("lewati"))
            }
            Some(Interlude::Activity { what, .. }) => what.doing(),
            None if film => format!("{}  {}", self.inputs.name_of("menu_ok"), tr("lewati")),
            None => String::new(),
        };
        set("caption", text(&caption));
        let sleeping = film || matches!(o.interlude, Some(Interlude::Sleep(_)));
        set("sleeping", sleeping.to_variant());
        set("day", i64::from(self.atmosphere.day).to_variant());
        let (title, items, selected) = match &o.menu {
            Some(m) => (
                m.title.as_str(),
                m.items.iter().map(|i| GString::from(&i.0)).collect(),
                m.selected as i64,
            ),
            None => ("", PackedStringArray::new(), 0),
        };
        let (title, items, selected) = match &o.garage {
            Some(g) => {
                let (rows, selected) = g.rows(
                    self.car.id,
                    &self.car.params,
                    &self.car.look,
                    &self.car.plate,
                    self.sound.own_horn,
                );
                let rows = rows.iter().map(GString::from).collect();
                (tr("Garasi"), rows, selected as i64)
            }
            None => (title, items, selected),
        };
        let swatches = o.garage.as_ref().map_or_else(PackedColorArray::new, |g| {
            g.swatches(self.car.id, &self.car.params, &self.car.look)
        });
        set("menu_swatches", swatches.to_variant());
        let hints = if self.inputs.is_typing() {
            typing_hints(self.inputs.device())
        } else {
            menu_hints(self.inputs.device(), o.garage.is_some())
        };
        set("menu_hints", text(&hints));
        set("menu_title", text(title));
        set("menu_items", items.to_variant());
        set("menu_selected", selected.to_variant());
        let times = self.atmosphere.prayer_times();
        let (next, start) = times.next(self.atmosphere.hour);
        set("prayer", text(&format!("{} {}", next.name(), clock(start))));
    }
}

fn pump_name(p: Pump) -> &'static str {
    match p {
        Pump::Diesel => tr("solar"),
        Pump::Petrol => tr("bensin 92"),
    }
}

fn pump_for(fuel: FuelKind) -> Pump {
    match fuel {
        FuelKind::Diesel => Pump::Diesel,
        FuelKind::Petrol => Pump::Petrol,
    }
}

pub fn fuel_name(fuel: FuelKind) -> &'static str {
    pump_name(pump_for(fuel))
}

fn beside(base: WorldPos, yaw: f32, right: f32, front: f32, up: f32) -> WorldPos {
    let p = Quat::from_rotation_y(-yaw) * Vec3::new(right, up, -front);
    WorldPos::new(
        base.east + f64::from(p.x),
        base.north - f64::from(p.z),
        base.up + f64::from(p.y),
    )
}

/// For screenshots: a view placed at the nearest building of a kind, written
/// as KIND:RIGHT:FRONT:HEIGHT:TURN:PITCH in metres and degrees. A turn of 0
/// looks out of the front of the building.
pub fn view_at(streamer: &Streamer, here: WorldPos, text: &str) -> Option<Shot> {
    let (kind, numbers) = text.split_once(':')?;
    let n: Vec<f32> = numbers.split(':').flat_map(str::parse).collect();
    let [right, front, up, turn, pitch] = n[..] else {
        return None;
    };
    let (chunk, o) = streamer
        .objects_near(here.plane(), 3000.0)
        .filter(|(_, o)| format!("{:?}", o.kind) == kind)
        .min_by(|a, b| {
            let distance = |x: &(geo::ChunkId, &map_format::ObjectPlacement)| {
                let p = x.1.position.to_world(x.0.origin());
                p.plane().distance(here.plane())
            };
            distance(a).total_cmp(&distance(b))
        })?;
    let yaw = f32::from(o.yaw) / 65536.0 * TAU;
    let base = o.position.to_world(chunk.origin());
    Some(Shot {
        eye: beside(base, yaw, right, front, up),
        yaw: yaw + turn.to_radians(),
        pitch: pitch.to_radians(),
        fov: 70.0,
    })
}

/// Spots of buildings around: what, where, the building's yaw and the reach.
fn spots_near(streamer: &Streamer, here: WorldPos, radius: f64) -> Vec<(Spot, WorldPos, f32, f32)> {
    let mut out = Vec::new();
    for (chunk, o) in streamer.objects_near(here.plane(), radius) {
        let base = o.position.to_world(chunk.origin());
        let yaw = f32::from(o.yaw) / 65536.0 * TAU;
        for &([right, front], reach, spot) in spots(o.kind) {
            let at = beside(base, yaw, right, front, 0.0);
            out.push((spot, at, yaw, reach));
        }
    }
    out
}
