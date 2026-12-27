//! Roads and places around the player, for the map in the corner.

use crate::drive_world::Drive;
use glam::DVec2;
use godot::prelude::*;
use map_format::PlaceKind;

/// The lines are measured from a corner of this grid, so they stay small.
const GRID: f64 = 2048.0;
/// Farther than the big map shows.
const RADIUS: f64 = 9000.0;

fn corner(p: DVec2) -> DVec2 {
    (p / GRID).round() * GRID
}

/// East is right and north is up, as on paper.
fn on_paper(p: DVec2, from: DVec2) -> Vector2 {
    Vector2::new((p.x - from.x) as f32, (from.y - p.y) as f32)
}

impl Drive {
    /// Changes when the lines have to be fetched again.
    fn map_version(&self) -> i64 {
        let c = corner(self.player_position().plane()) / GRID;
        c.x as i64 * 65_536 + c.y as i64
    }

    pub fn map_lines(&self) -> VarDictionary {
        let from = corner(self.player_position().plane());
        let metres = |p: [i32; 2]| DVec2::new(f64::from(p[0]), f64::from(p[1]));
        let near = |p: [i32; 2]| metres(p).distance_squared(from) < RADIUS * RADIUS;
        let mut roads = VarArray::new();
        for road in &self.streamer.island.atlas.roads {
            if !road.points.iter().any(|p| near(*p)) {
                continue;
            }
            let points: PackedVector2Array = road
                .points
                .iter()
                .map(|p| on_paper(metres(*p), from))
                .collect();
            let name = GString::from(&road.name);
            let line = vdict! { "points" => &points, "width" => road.width_m, "name" => &name };
            roads.push(&line.to_variant());
        }
        let mut stops = VarArray::new();
        for place in self
            .streamer
            .island
            .atlas
            .places
            .iter()
            .filter(|p| near(p.at))
        {
            let sign = match place.kind {
                PlaceKind::Fuel => "S",
                PlaceKind::Prayer => "M",
                PlaceKind::Toilet => "T",
                PlaceKind::Port => "F",
            };
            let at = on_paper(metres(place.at), from);
            stops.push(&vdict! { "sign" => sign, "at" => at }.to_variant());
        }
        vdict! { "roads" => &roads, "stops" => &stops }
    }

    /// Where things are on the map now.
    pub fn describe_map(&self, out: &mut VarDictionary) {
        let here = self.player_position().plane();
        let from = corner(here);
        let f = self.car.forward();
        let car_yaw = f.x.atan2(-f.z);
        let yaw = self.on_foot().map_or(car_yaw, |w| w.1);
        let mut set = |key: &str, value: Variant| out.set(key, &value);
        set("map_version", self.map_version().to_variant());
        set("map_at", on_paper(here, from).to_variant());
        set("map_yaw", yaw.to_variant());
        let car = self.car.pose().position.plane();
        set("map_car", on_paper(car, from).to_variant());
        set("map_car_yaw", car_yaw.to_variant());
        set("map_big", self.outing.big_map.to_variant());
    }
}
