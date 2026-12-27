use crate::{TerrainTile, UNIT};
use geo::{ChunkId, WorldPos};
use glam::{DVec2, Vec3};

/// Point relative to the chunk's south-west corner, in [`UNIT`]s.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct QPoint {
    pub east: i32,
    pub north: i32,
    pub up: i32,
}

impl QPoint {
    /// Rounds on the island-wide grid first, so every chunk agrees on the result.
    pub fn from_world(p: WorldPos, chunk_origin: DVec2) -> Self {
        let global = |v: f64| (v / UNIT).round() as i64;
        Self {
            east: (global(p.east) - global(chunk_origin.x)) as i32,
            north: (global(p.north) - global(chunk_origin.y)) as i32,
            up: global(p.up) as i32,
        }
    }

    pub fn to_world(self, chunk_origin: DVec2) -> WorldPos {
        WorldPos::new(
            chunk_origin.x + f64::from(self.east) * UNIT,
            chunk_origin.y + f64::from(self.north) * UNIT,
            f64::from(self.up) * UNIT,
        )
    }

    /// Chunk-local engine axes: `+X` east, `+Y` up, `-Z` north.
    pub fn to_local(self) -> Vec3 {
        let u = UNIT as f32;
        Vec3::new(
            self.east as f32 * u,
            self.up as f32 * u,
            -(self.north as f32) * u,
        )
    }
}

/// Everything the game needs for one 512 m square.
#[derive(Clone, Debug, PartialEq)]
pub struct Chunk {
    pub id: ChunkId,
    /// Invented data. The game must label it as such.
    pub synthetic: bool,
    pub terrain: TerrainTile,
    pub roads: Vec<RoadStrip>,
    pub junctions: Vec<JunctionPatch>,
    pub lanes: Vec<LanePiece>,
    pub water: Vec<WaterSurface>,
    pub objects: Vec<ObjectPlacement>,
    /// Each span belongs to the chunk of its first pole.
    pub power_spans: Vec<PowerSpan>,
    pub rails: Vec<RailSpan>,
    /// Junctions with traffic lights whose middle lies in this chunk.
    pub signals: Vec<SignalPlan>,
    pub tolls: Vec<TollGate>,
    pub signs: Vec<RoadSign>,
}

/// Matches the OSM `highway` hierarchy. Order is importance, highest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum RoadClass {
    Motorway,
    Trunk,
    Primary,
    Secondary,
    Tertiary,
    Residential,
    Service,
    Track,
}

impl RoadClass {
    pub const ALL: [Self; 8] = [
        Self::Motorway,
        Self::Trunk,
        Self::Primary,
        Self::Secondary,
        Self::Tertiary,
        Self::Residential,
        Self::Service,
        Self::Track,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum RoadSurface {
    Asphalt,
    Concrete,
    Gravel,
    Dirt,
}

impl RoadSurface {
    pub const ALL: [Self; 4] = [Self::Asphalt, Self::Concrete, Self::Gravel, Self::Dirt];
}

/// Which road attributes were guessed because the source had no tag.
pub mod estimated {
    pub const LANES: u8 = 1;
    pub const WIDTH: u8 = 2;
    pub const SURFACE: u8 = 4;
    pub const MAXSPEED: u8 = 8;
}

/// Per-station flags.
pub mod station_flags {
    pub const BRIDGE: u8 = 1;
    pub const TUNNEL: u8 = 2;
    /// Inside a junction: no edge lines.
    pub const JUNCTION: u8 = 4;
    pub const ONEWAY: u8 = 8;
    /// The centre line is solid: too little is visible ahead to overtake. The
    /// two flags below open it for one direction.
    pub const NO_PASSING: u8 = 16;
    /// Only with [`NO_PASSING`]: drivers who move with the stations have a
    /// dashed line beside the solid one and may still overtake.
    pub const PASSING_WITH: u8 = 32;
    /// The same for drivers who move against the stations.
    pub const PASSING_AGAINST: u8 = 64;
    /// Only with [`ONEWAY`] or without [`NO_PASSING`]: another road runs into
    /// this one from the left or shares the bridge with it, so there is no edge
    /// line and no railing. One-way roads have no centre line to describe.
    pub const OPEN_LEFT: u8 = PASSING_WITH;
    pub const OPEN_RIGHT: u8 = PASSING_AGAINST;
    /// Lanes end here at traffic lights: a stop line is painted for them.
    pub const STOP_LINE: u8 = 128;
}

/// Part of a road whose quads belong to this chunk. Quads are never cut at the
/// chunk edge: each belongs to the chunk that contains its middle.
#[derive(Clone, Debug, PartialEq)]
pub struct RoadStrip {
    pub road: u32,
    pub class: RoadClass,
    pub surface: RoadSurface,
    pub lanes: u8,
    pub estimated: u8,
    pub first_station: u32,
    pub stations: Vec<Station>,
}

/// One cross-section of the road.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Station {
    pub center: QPoint,
    /// Unit vector to the right of the road direction (east, north), times 32767.
    pub right: [i16; 2],
    /// Half of the width of all lanes, in [`UNIT`]s.
    pub half_width: u16,
    /// Left and right shoulder, from the edge of the lanes.
    pub shoulder: [u16; 2],
    /// How much of the left and right shoulder is paved like the lanes.
    pub paved: [u16; 2],
    /// Height of the left and right edge of the lanes relative to the centre,
    /// in [`UNIT`]s. Paved shoulders go on with the same slope.
    pub edge_rise: [i16; 2],
    pub flags: u8,
    /// Distance from the start of the road in metres.
    pub along: f32,
}

impl Station {
    pub fn right_vec(&self) -> DVec2 {
        DVec2::new(f64::from(self.right[0]), f64::from(self.right[1])) / 32767.0
    }

    /// Road direction (east, north).
    pub fn forward_vec(&self) -> DVec2 {
        let r = self.right_vec();
        DVec2::new(-r.y, r.x)
    }

    pub fn half_width_m(&self) -> f64 {
        f64::from(self.half_width) * UNIT
    }

    /// From the centre line to the left and right end of the pavement, hard
    /// shoulders included.
    pub fn paved_width_m(&self) -> [f64; 2] {
        self.paved
            .map(|p| self.half_width_m() + f64::from(p) * UNIT)
    }

    pub fn has(&self, flag: u8) -> bool {
        self.flags & flag != 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum PatchPart {
    Pavement,
    Shoulder,
    Skirt,
}

impl PatchPart {
    pub const ALL: [Self; 3] = [Self::Pavement, Self::Shoulder, Self::Skirt];
}

/// Flared surface where a side road meets a through road. Triangles are
/// counter-clockwise seen from above.
#[derive(Clone, Debug, PartialEq)]
pub struct JunctionPatch {
    pub road: u32,
    pub surface: RoadSurface,
    pub vertices: Vec<(QPoint, PatchPart)>,
    pub indices: Vec<u16>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum LaneKind {
    Drive,
    /// Path through a junction from one lane to another.
    Connector,
}

impl LaneKind {
    pub const ALL: [Self; 2] = [Self::Drive, Self::Connector];
}

/// What a driver obeys at the end of a lane piece.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaneControl {
    /// Keeps the right of way, or no junction follows.
    Free,
    GiveWay,
    /// Stops at the end unless its group of the junction's [`SignalPlan`] is green.
    Signal(u8),
}

/// [`LanePiece::junction`] of lanes that lead through or up to none.
pub const NO_JUNCTION: u32 = u32::MAX;

/// Reference to a lane piece in any chunk of the same island.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LaneRef {
    pub chunk: (i32, i32),
    pub lane: u32,
    pub piece: u16,
}

/// Part of a lane centre line inside one chunk, ordered in driving direction.
#[derive(Clone, Debug, PartialEq)]
pub struct LanePiece {
    pub lane: u32,
    pub piece: u16,
    pub kind: LaneKind,
    pub road: u32,
    pub speed_limit_kmh: u8,
    pub width_cm: u16,
    /// Junction a connector lies in, or that the end of this piece leads up to.
    pub junction: u32,
    pub control: LaneControl,
    pub points: Vec<QPoint>,
    /// For each step between two points: may be left to the right to overtake.
    pub passing: Vec<bool>,
    /// Where traffic can continue. The first point of each target equals the
    /// last point of this piece.
    pub next: Vec<LaneRef>,
}

/// Lights and timing of one junction. The phases repeat for ever on a running
/// clock of simulated seconds, not on the time of day, which jumps when the
/// player sleeps and may run faster. At second 0 the plan is already `offset_s`
/// into its first phase. [`SignalPlan::light`] tells what a group sees.
#[derive(Clone, Debug, PartialEq)]
pub struct SignalPlan {
    pub junction: u32,
    pub middle: QPoint,
    pub offset_s: u8,
    pub yellow_s: u8,
    /// Everything is red for this long after each yellow.
    pub clear_s: u8,
    pub phases: Vec<SignalPhase>,
    pub heads: Vec<SignalHead>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SignalPhase {
    /// Bit `g` set: group `g` has green.
    pub groups: u8,
    pub green_s: u8,
}

/// A pole with lights, seen by drivers who move along `yaw`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SignalHead {
    /// Foot of the pole.
    pub position: QPoint,
    /// Clockwise from north, in 1/65536 of a turn.
    pub yaw: u16,
    pub group: u8,
    /// With an arm that reaches over the road.
    pub over_road: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum WaterKind {
    Sea,
    River,
    Lake,
}

impl WaterKind {
    pub const ALL: [Self; 3] = [Self::Sea, Self::River, Self::Lake];
}

/// Flat water covering some of the 64 x 64 base cells.
#[derive(Clone, Debug, PartialEq)]
pub struct WaterSurface {
    pub kind: WaterKind,
    pub level: i32,
    /// One `u64` per row from south to north, bit 0 is the western cell.
    pub cells: Vec<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u16)]
pub enum ObjectKind {
    BridgePier,
    GuidePost,
    PowerPole,
    HouseGable,
    HouseHip,
    Warung,
    HouseModern,
    HouseStilts,
    /// Wooden houses that are typical of Lampung, Sunda and West Sumatra.
    HouseLampung,
    HouseSunda,
    HouseMinang,
    Shophouse,
    Workshop,
    Kiosk,
    GuardPost,
    FenceWall,
    FenceWood,
    StreetLamp,
    Banner,
    Bench,
    Paving,
    FuelStation,
    PrayerRoom,
    /// A prayer room with the horned roof of West Sumatra.
    Surau,
    Restroom,
    /// Warehouse, school or market hall.
    Hall,
    Coconut,
    CoconutYoung,
    Banana,
    TreeRound,
    TreeWide,
    TreeTall,
    Bush,
    // New kinds come last: maps that players already have store the numbers.
    /// Mapped buildings of about five storeys and more. The size of these is
    /// that of the whole building in centimetres, with all looks made up.
    TowerGlass,
    TowerOffice,
    TowerFlats,
    TowerHotel,
    /// A lamp on a mast of its own beside a large road in a city. The arm
    /// reaches to the right of its yaw, like that of [`Self::StreetLamp`].
    LampPost,
    /// Mapped buildings that are low but too large for any model, sized like a
    /// tower: shops and markets, and factories and warehouses.
    BlockShops,
    BlockWorks,
    /// Pieces of a strip along a road, see [`ObjectPlacement::strip_size`]: a
    /// raised pavement for people on foot, and a planted bed with a hedge.
    Walk,
    Hedge,
}

impl ObjectKind {
    pub const ALL: [Self; 42] = [
        Self::BridgePier,
        Self::GuidePost,
        Self::PowerPole,
        Self::HouseGable,
        Self::HouseHip,
        Self::Warung,
        Self::HouseModern,
        Self::HouseStilts,
        Self::HouseLampung,
        Self::HouseSunda,
        Self::HouseMinang,
        Self::Shophouse,
        Self::Workshop,
        Self::Kiosk,
        Self::GuardPost,
        Self::FenceWall,
        Self::FenceWood,
        Self::StreetLamp,
        Self::Banner,
        Self::Bench,
        Self::Paving,
        Self::FuelStation,
        Self::PrayerRoom,
        Self::Surau,
        Self::Restroom,
        Self::Hall,
        Self::Coconut,
        Self::CoconutYoung,
        Self::Banana,
        Self::TreeRound,
        Self::TreeWide,
        Self::TreeTall,
        Self::Bush,
        Self::TowerGlass,
        Self::TowerOffice,
        Self::TowerFlats,
        Self::TowerHotel,
        Self::LampPost,
        Self::BlockShops,
        Self::BlockWorks,
        Self::Walk,
        Self::Hedge,
    ];

    pub fn is_plant(self) -> bool {
        (Self::Coconut..=Self::Bush).contains(&self)
    }

    pub fn is_tower(self) -> bool {
        self.storey_m().is_some()
    }

    /// From floor to floor in a tower. A guess that both the height of a
    /// building with a known number of storeys and its rows of windows use.
    pub fn storey_m(self) -> Option<f64> {
        Some(match self {
            Self::TowerGlass => 4.0,
            Self::TowerOffice => 3.8,
            Self::TowerFlats => 3.1,
            Self::TowerHotel => 3.4,
            Self::BlockShops => 4.8,
            Self::BlockWorks => 7.0,
            _ => return None,
        })
    }

    /// Is it one of the large low buildings? Those are towers as well, see
    /// [`Self::is_tower`]: boxes as large as the building.
    pub fn is_block(self) -> bool {
        matches!(self, Self::BlockShops | Self::BlockWorks)
    }

    /// Models have their own size; other kinds are unit boxes to be stretched.
    pub fn is_model(self) -> bool {
        self >= Self::PowerPole && self != Self::Paving && !self.is_tower() && !self.is_strip()
    }

    /// Drawn by [`crate::strips_mesh`].
    pub fn is_strip(self) -> bool {
        matches!(self, Self::Walk | Self::Hedge)
    }
}

impl ObjectPlacement {
    /// The size of a piece of a strip: its width, the rise from one end to the
    /// other in the direction of its yaw, and its length on the plane, all in
    /// metres. Its position is the middle of its surface.
    pub fn strip_size(wide: f64, rise: f64, long: f64) -> [u16; 3] {
        let cm = |v: f64| (v * 100.0).round();
        [
            cm(wide) as u16,
            (cm(rise) + 32_768.0) as u16,
            cm(long) as u16,
        ]
    }

    /// The other way round.
    pub fn strip_m(&self) -> [f64; 3] {
        let [wide, rise, long] = self.size_cm.map(f64::from);
        [wide / 100.0, (rise - 32_768.0) / 100.0, long / 100.0]
    }
}

/// Wires between two poles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PowerSpan {
    /// Feet of the poles.
    pub from: QPoint,
    pub to: QPoint,
    /// Directions of the two poles, like [`ObjectPlacement::yaw`].
    pub yaw: [u16; 2],
}

/// Piece of a guard rail between two cross-sections of a road.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RailSpan {
    /// Where the rail meets the shoulder.
    pub from: QPoint,
    pub to: QPoint,
    /// Directions toward the road at both ends, like [`ObjectPlacement::yaw`].
    pub yaw: [u16; 2],
    /// Nothing follows: `to` needs a post as well.
    pub last: bool,
}

/// Toll plaza: one roof over the booths of one or both directions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TollGate {
    /// Middle of the roof, at the height of the highest pavement below it.
    pub position: QPoint,
    /// Driving direction of the first islands, like [`ObjectPlacement::yaw`].
    pub yaw: u16,
    /// Half the length of the roof across the road.
    pub half_width_cm: u16,
    /// From the middle of one island to that of the next.
    pub pitch_cm: u16,
    /// Of the place, without the words for "toll gate". May be empty.
    pub name: String,
    pub islands: Vec<TollIsland>,
}

/// One island. Its booth and barrier serve the lane on its left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TollIsland {
    /// Middle of the island on the pavement.
    pub position: QPoint,
    /// Driving direction, like [`ObjectPlacement::yaw`].
    pub yaw: u16,
    /// Rise of the road in this direction, in thousandths.
    pub grade: i8,
    /// Without one it only stands beside the last lane.
    pub booth: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum SignKind {
    /// `value` km/h.
    SpeedLimit,
    LeastSpeed,
    BendLeft,
    BendRight,
    /// First to the left, or first to the right.
    BendsLeft,
    BendsRight,
    /// Board before an exit, `value` metres ahead. The first line is the name
    /// of the exit, the others are the places it leads to.
    ExitAhead,
    /// The same where the ramp begins, with an arrow.
    Exit,
    /// Before a fork of ramps: where the left and the right one lead.
    GuideLeft,
    GuideRight,
    /// Exits that follow: lines come in pairs of a name and whole kilometres.
    Distances,
    /// `value` metres before a toll gate; the line is its name.
    TollAhead,
    /// `value` is the kilometre.
    KmPost,
}

impl SignKind {
    pub const ALL: [Self; 13] = [
        Self::SpeedLimit,
        Self::LeastSpeed,
        Self::BendLeft,
        Self::BendRight,
        Self::BendsLeft,
        Self::BendsRight,
        Self::ExitAhead,
        Self::Exit,
        Self::GuideLeft,
        Self::GuideRight,
        Self::Distances,
        Self::TollAhead,
        Self::KmPost,
    ];
}

/// A traffic sign beside a road.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoadSign {
    pub kind: SignKind,
    /// Where its post stands, at the height of the edge of the pavement. The
    /// ground may be lower.
    pub position: QPoint,
    /// Driving direction of those who read it, like [`ObjectPlacement::yaw`].
    pub yaw: u16,
    pub value: u16,
    pub lines: Vec<String>,
}

/// Placement of an instanced object. `position` is the bottom centre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ObjectPlacement {
    pub kind: ObjectKind,
    pub position: QPoint,
    /// Clockwise from north, in 1/65536 of a turn.
    pub yaw: u16,
    /// Width, height and depth in centimetres; for models their scale in percent.
    pub size_cm: [u16; 3],
}

/// Land classes stored per terrain vertex.
pub mod land {
    pub const SEA_FLOOR: u8 = 0;
    pub const SAND: u8 = 1;
    pub const GRASS: u8 = 2;
    pub const FOREST: u8 = 3;
    pub const FARMLAND: u8 = 4;
    pub const ROCK: u8 = 5;
    pub const VERGE: u8 = 6;
    /// Concrete and paving stones between the buildings of a city.
    pub const PAVED: u8 = 7;
    pub const COUNT: u8 = 8;
}
