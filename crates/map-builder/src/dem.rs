//! Elevation rasters and the projected 8 m height field built from them.

use crate::bare::{self, BareGround};
use crate::coast::{Coast, Rows};
use crate::mapped::BuiltUp;
use crate::{Result, in_file};
use geo::{LatLon, Mercator};
use glam::DVec2;
use map_format::BASE_SPACING;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use tiff::decoder::{Decoder, DecodingResult, Limits};
use tiff::encoder::{Compression, TiffEncoder, colortype::Gray32Float};
use tiff::tags::Tag;

const NODATA: f32 = -32_767.0;
/// Anything outside this range is a missing value, whatever the file says.
const PLAUSIBLE: std::ops::Range<f32> = -500.0..9000.0;
/// Rasters with larger pixels, in degrees, are read along curves instead of
/// straight lines, which would leave visible creases in the ground.
const COARSE_STEP: f64 = 0.0002;
/// Land inside the mapped coastline is at least this high, in metres.
const LOWEST_LAND: f64 = 0.6;

/// One raster in geographic coordinates.
#[derive(Clone, Debug)]
pub struct DemSheet {
    pub width: usize,
    pub height: usize,
    /// Centre of the north-west pixel.
    pub north_west: LatLon,
    /// Pixel size in degrees, both positive.
    pub step: LatLon,
    /// Row-major from the north-west. `NAN` marks missing values.
    pub values: Vec<f32>,
}

impl DemSheet {
    pub fn read(path: &Path) -> Result<Self> {
        let file = in_file(File::open(path), path)?;
        in_file(Self::decode(BufReader::new(file)), path)
    }

    fn decode(reader: impl std::io::Read + std::io::Seek) -> Result<Self> {
        let text = |e: tiff::TiffError| e.to_string();
        let mut d = Decoder::new(reader)
            .map_err(text)?
            .with_limits(Limits::unlimited());
        let (width, height) = d.dimensions().map_err(text)?;
        let scale = d
            .get_tag_f64_vec(Tag::ModelPixelScaleTag)
            .map_err(|_| "not a GeoTIFF: no pixel scale".to_owned())?;
        let tie = d
            .get_tag_f64_vec(Tag::ModelTiepointTag)
            .map_err(|_| "not a GeoTIFF: no tie point".to_owned())?;
        if scale.len() < 2 || tie.len() < 6 || scale[0] <= 0.0 || scale[1] <= 0.0 {
            return Err("unsupported georeferencing".into());
        }
        let keys = d
            .get_tag_u16_vec(Tag::GeoKeyDirectoryTag)
            .unwrap_or_default();
        let key = |id: u16| {
            keys.chunks_exact(4)
                .skip(1)
                .find(|k| k[0] == id && k[1] == 0)
                .map(|k| k[3])
        };
        if key(1024).is_some_and(|model| model != 2) {
            return Err("elevation must be in geographic WGS84 coordinates (EPSG:4326)".into());
        }
        // 1 = value covers the pixel area (tie point on its corner), 2 = on the centre.
        let half = if key(1025) == Some(2) { 0.0 } else { 0.5 };
        let nodata = d
            .get_tag_ascii_string(Tag::GdalNodata)
            .ok()
            .and_then(|s| s.trim_matches(['\0', ' ']).parse::<f32>().ok());
        let values: Vec<f32> = match d.read_image().map_err(text)? {
            DecodingResult::F32(v) => v,
            DecodingResult::F64(v) => v.into_iter().map(|v| v as f32).collect(),
            DecodingResult::I16(v) => v.into_iter().map(f32::from).collect(),
            DecodingResult::I32(v) => v.into_iter().map(|v| v as f32).collect(),
            DecodingResult::U16(v) => v.into_iter().map(f32::from).collect(),
            _ => return Err("unsupported sample type".into()),
        };
        if values.len() != width as usize * height as usize {
            return Err("expected a single band".into());
        }
        Ok(Self {
            width: width as usize,
            height: height as usize,
            north_west: LatLon::new(
                tie[4] + (tie[1] - half) * scale[1],
                tie[3] + (half - tie[0]) * scale[0],
            ),
            step: LatLon::new(scale[1], scale[0]),
            values: values
                .into_iter()
                .map(|v| {
                    if Some(v) == nodata || !PLAUSIBLE.contains(&v) {
                        f32::NAN
                    } else {
                        v
                    }
                })
                .collect(),
        })
    }

    pub fn write(&self, path: &Path) -> Result<()> {
        let file = in_file(File::create(path), path)?;
        in_file(self.encode(BufWriter::new(file)), path)
    }

    fn encode(&self, writer: impl std::io::Write + std::io::Seek) -> tiff::TiffResult<()> {
        let values: Vec<f32> = self
            .values
            .iter()
            .map(|v| if v.is_nan() { NODATA } else { *v })
            .collect();
        let mut tiff = TiffEncoder::new(writer)?.with_compression(Compression::Deflate(
            tiff::encoder::compression::DeflateLevel::Best,
        ));
        let mut image = tiff.new_image::<Gray32Float>(self.width as u32, self.height as u32)?;
        let e = image.encoder();
        let corner = [
            self.north_west.lon - self.step.lon / 2.0,
            self.north_west.lat + self.step.lat / 2.0,
        ];
        e.write_tag(
            Tag::ModelPixelScaleTag,
            &[self.step.lon, self.step.lat, 0.0][..],
        )?;
        e.write_tag(
            Tag::ModelTiepointTag,
            &[0.0, 0.0, 0.0, corner[0], corner[1], 0.0][..],
        )?;
        // Geographic model, pixel-is-area, EPSG:4326.
        let keys: [u16; 16] = [1, 1, 0, 3, 1024, 0, 1, 2, 1025, 0, 1, 1, 2048, 0, 1, 4326];
        e.write_tag(Tag::GeoKeyDirectoryTag, &keys[..])?;
        e.write_tag(Tag::GdalNodata, format!("{NODATA}").as_str())?;
        image.write_data(&values)
    }

    /// Bilinear height, with a weight that falls to zero at the sheet's edge so
    /// overlapping sheets blend. `None` where there is no data.
    fn sample(&self, p: LatLon) -> Option<(f64, f64)> {
        let x = (p.lon - self.north_west.lon) / self.step.lon;
        let y = (self.north_west.lat - p.lat) / self.step.lat;
        let (last_x, last_y) = ((self.width - 1) as f64, (self.height - 1) as f64);
        // Adjacent sheets without overlap are half a pixel away from each other.
        if x < -0.5 || y < -0.5 || x > last_x + 0.5 || y > last_y + 0.5 {
            return None;
        }
        let edge = (x + 0.5)
            .min(y + 0.5)
            .min(last_x + 0.5 - x)
            .min(last_y + 0.5 - y);
        let (x, y) = (x.clamp(0.0, last_x), y.clamp(0.0, last_y));
        let (x0, y0) = (x as usize, y as usize);
        let (fx, fy) = (x - x0 as f64, y - y0 as f64);
        if self.step.lat > COARSE_STEP
            && let Some(height) = self.cubic(x0, y0, fx, fy)
        {
            return Some((height, edge.min(8.0) + 1e-6));
        }
        let (mut sum, mut weight) = (0.0, 0.0);
        for (dx, wx) in [(0, 1.0 - fx), (1, fx)] {
            for (dy, wy) in [(0, 1.0 - fy), (1, fy)] {
                let i = (y0 + dy).min(self.height - 1) * self.width + (x0 + dx).min(self.width - 1);
                let v = self.values[i];
                if !v.is_nan() {
                    sum += f64::from(v) * wx * wy;
                    weight += wx * wy;
                }
            }
        }
        (weight >= 0.5).then(|| (sum / weight, edge.min(8.0) + 1e-6))
    }

    /// Catmull-Rom over the 16 pixels around, if all of them have a value.
    fn cubic(&self, x0: usize, y0: usize, fx: f64, fy: f64) -> Option<f64> {
        let weights = |t: f64| {
            [
                t * (-0.5 + t * (1.0 - 0.5 * t)),
                1.0 + t * t * (-2.5 + 1.5 * t),
                t * (0.5 + t * (2.0 - 1.5 * t)),
                t * t * (-0.5 + 0.5 * t),
            ]
        };
        let clamp = |i: usize, k: usize, last: usize| (i + k).saturating_sub(1).min(last);
        let (wx, wy) = (weights(fx), weights(fy));
        let mut sum = 0.0;
        for (j, wy) in wy.iter().enumerate() {
            let row = clamp(y0, j, self.height - 1) * self.width;
            for (i, wx) in wx.iter().enumerate() {
                let v = self.values[row + clamp(x0, i, self.width - 1)];
                sum += f64::from(v) * wx * wy;
            }
        }
        (!sum.is_nan()).then_some(sum)
    }
}

/// Cells along the side of a block, see [`HeightField`].
const BLOCK: usize = 512;
/// The invented sea floor falls over this many cells and is level further out,
/// so nothing beyond them matters to it.
const SEA_FLOOR: usize = 37;

/// Heights on the island plane at every multiple of 8 m, after gap filling.
///
/// A whole island has thousands of millions of them. They are worked out in
/// blocks where somebody asks, and only the [`KEPT`] last used blocks stay.
/// What a block holds does not depend on which others are there. Whoever asks
/// in many places should go through them in a spatial order, see
/// [`crate::in_parallel_near`].
pub struct HeightField {
    /// Tells the fields apart in [`RECENT`].
    number: u64,
    grid: Grid,
    source: Source,
    bare: BareGround,
    max_hole_cells: usize,
    kept: Mutex<Kept>,
    /// What was found in every block that was ever worked out.
    stats: Mutex<BTreeMap<usize, DemStats>>,
}

/// Blocks in memory, about 2 MB each.
const KEPT: usize = 192;

#[derive(Default)]
struct Kept {
    /// Counts the questions, to know which block was not needed for longest.
    now: u64,
    blocks: BTreeMap<usize, (u64, Arc<OnceLock<Block>>)>,
}

/// Field and block number, and the block.
type Recent = (u64, usize, Arc<OnceLock<Block>>);

thread_local! {
    /// The last blocks this thread used, latest first, without asking anybody.
    static RECENT: RefCell<Vec<Recent>> = const { RefCell::new(Vec::new()) };
}

/// Which cells there are.
#[derive(Clone, Copy, Debug)]
struct Grid {
    /// Index of the south-west sample; sample `i` is at `i * 8 m`.
    first: [i64; 2],
    columns: usize,
    rows: usize,
}

/// Some cells of the grid, counted from its corner.
#[derive(Clone, Copy, Debug)]
struct Window {
    column: usize,
    row: usize,
    columns: usize,
    rows: usize,
}

struct Block {
    window: Window,
    heights: Vec<f64>,
}

enum Source {
    Sheets {
        sheets: Vec<DemSheet>,
        projection: Mercator,
        /// Only where the coast is mapped.
        sea: Option<Rows>,
    },
    #[cfg(test)]
    Function(Box<dyn Fn(DVec2) -> Option<f64> + Send + Sync>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DemStats {
    pub filled_holes: usize,
    pub filled_cells: usize,
    pub sea_cells: usize,
}

impl Grid {
    fn around(min: DVec2, max: DVec2) -> Self {
        const MARGIN: i64 = 16;
        let low = (min / BASE_SPACING).floor();
        let high = (max / BASE_SPACING).ceil();
        let first = [low.x as i64 - MARGIN, low.y as i64 - MARGIN];
        Self {
            first,
            columns: (high.x as i64 + MARGIN - first[0] + 1) as usize,
            rows: (high.y as i64 + MARGIN - first[1] + 1) as usize,
        }
    }

    fn place(&self, column: usize, row: usize) -> DVec2 {
        let [x, y] = self.first;
        DVec2::new((x + column as i64) as f64, (y + row as i64) as f64) * BASE_SPACING
    }

    fn neighbours(&self, (c, r): Cell) -> impl Iterator<Item = Cell> + use<> {
        let (columns, rows) = (self.columns as i64, self.rows as i64);
        [(-1i64, 0i64), (1, 0), (0, -1), (0, 1)]
            .into_iter()
            .filter_map(move |(dc, dr)| {
                let (c, r) = (c as i64 + dc, r as i64 + dr);
                (c >= 0 && r >= 0 && c < columns && r < rows).then_some((c as usize, r as usize))
            })
    }

    /// How many blocks lie side by side.
    fn blocks(&self) -> [usize; 2] {
        [self.columns, self.rows].map(|n| n.div_ceil(BLOCK))
    }
}

/// Column and row in the grid.
type Cell = (usize, usize);

impl Window {
    fn index(&self, (c, r): Cell) -> Option<usize> {
        let (c, r) = (c.checked_sub(self.column)?, r.checked_sub(self.row)?);
        (c < self.columns && r < self.rows).then_some(r * self.columns + c)
    }

    fn cell(&self, index: usize) -> Cell {
        (
            self.column + index % self.columns,
            self.row + index / self.columns,
        )
    }
}

impl HeightField {
    /// Covers `min..max` (plane metres) plus a margin. Where the coast is
    /// mapped it decides what is sea, whatever height the raster gives there.
    pub(crate) fn from_sheets(
        sheets: Vec<DemSheet>,
        coast: &Coast,
        projection: &Mercator,
        min: DVec2,
        max: DVec2,
        max_hole_cells: usize,
    ) -> Self {
        let grid = Grid::around(min, max);
        let sea =
            (!coast.is_empty()).then(|| coast.rows(grid.place(0, 0), BASE_SPACING, grid.rows));
        let source = Source::Sheets {
            sheets,
            projection: *projection,
            sea,
        };
        Self::new(grid, source, max_hole_cells)
    }

    #[cfg(test)]
    pub(crate) fn from_fn(
        min: DVec2,
        max: DVec2,
        max_hole_cells: usize,
        height: impl Fn(DVec2) -> Option<f64> + Send + Sync + 'static,
    ) -> Self {
        let source = Source::Function(Box::new(height));
        Self::new(Grid::around(min, max), source, max_hole_cells)
    }

    fn new(grid: Grid, source: Source, max_hole_cells: usize) -> Self {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        Self {
            number: COUNT.fetch_add(1, Ordering::Relaxed),
            grid,
            source,
            max_hole_cells,
            bare: BareGround::default(),
            kept: Mutex::default(),
            stats: Mutex::default(),
        }
    }

    /// Takes the roofs of dense cities off the ground. Before anybody asks for
    /// a height, because heights are kept.
    pub(crate) fn clear_cities(&mut self, city: &BuiltUp) {
        let every = (bare::SPACING / BASE_SPACING) as i64;
        let found = BareGround::find(city, |first, side| {
            let first = [0, 1].map(|i| first[i] * every - self.grid.first[i]);
            let mut out = Vec::with_capacity(side * side);
            for r in 0..side as i64 {
                for c in 0..side as i64 {
                    let (c, r) = (first[0] + c * every, first[1] + r * every);
                    let columns = 0..self.grid.columns as i64;
                    let inside = columns.contains(&c) && (0..self.grid.rows as i64).contains(&r);
                    out.push(if inside {
                        self.measured((c as usize, r as usize))
                    } else {
                        f64::NAN
                    });
                }
            }
            out
        });
        self.bare = found;
    }

    /// Square metres of city whose ground is an estimate.
    pub fn cleared(&self) -> f64 {
        self.bare.area()
    }

    fn measured(&self, (column, row): Cell) -> f64 {
        self.raw(Window {
            column,
            row,
            columns: 1,
            rows: 1,
        })[0]
    }

    /// Of all blocks that were needed at some time.
    pub fn stats(&self) -> DemStats {
        let all = self.stats.lock().expect("no panic while counting");
        all.values().fold(DemStats::default(), |a, b| DemStats {
            filled_holes: a.filled_holes + b.filled_holes,
            filled_cells: a.filled_cells + b.filled_cells,
            sea_cells: a.sea_cells + b.sea_cells,
        })
    }

    /// Is there a sheet for this place? Without one it becomes sea.
    pub fn is_covered(&self, p: DVec2) -> bool {
        match &self.source {
            Source::Sheets {
                sheets, projection, ..
            } => {
                let at = projection.inverse(p);
                sheets.iter().any(|s| s.sample(at).is_some())
            }
            #[cfg(test)]
            Source::Function(_) => true,
        }
    }

    /// Heights as the source has them; not a number where it has none.
    fn raw(&self, window: Window) -> Vec<f64> {
        let mut out = Vec::with_capacity(window.columns * window.rows);
        let place = |c, r| self.grid.place(window.column + c, window.row + r);
        match &self.source {
            Source::Sheets {
                sheets,
                projection,
                sea,
            } => {
                let columns = 0..window.columns;
                let xs: Vec<f64> = columns.map(|c| place(c, 0).x).collect();
                let lons: Vec<f64> = xs.iter().map(|&x| projection.longitude(x)).collect();
                for r in 0..window.rows {
                    let y = place(0, r).y;
                    let lat = projection.latitude(y);
                    for (&x, &lon) in xs.iter().zip(&lons) {
                        if sea.as_ref().is_some_and(|s| s.is_sea(window.row + r, x)) {
                            out.push(f64::NAN);
                            continue;
                        }
                        let at = LatLon::new(lat, lon);
                        let (mut sum, mut weight) = (0.0, 0.0);
                        for (h, w) in sheets.iter().filter_map(|s| s.sample(at)) {
                            sum += h * w;
                            weight += w;
                        }
                        let bare = |h: f64| self.bare.height(DVec2::new(x, y), h);
                        // `max` would turn a gap into land.
                        out.push(match (weight > 0.0, sea) {
                            (false, _) => f64::NAN,
                            (true, None) => bare(sum / weight),
                            (true, Some(_)) => bare(sum / weight).max(LOWEST_LAND),
                        });
                    }
                }
            }
            #[cfg(test)]
            Source::Function(height) => {
                for r in 0..window.rows {
                    out.extend(
                        (0..window.columns).map(|c| height(place(c, r)).unwrap_or(f64::NAN)),
                    );
                }
            }
        }
        out
    }

    /// Calls `f` with a block, from memory or worked out anew.
    fn with_block<R>(&self, index: usize, f: impl FnOnce(&Block) -> R) -> R {
        RECENT.with_borrow_mut(|recent| {
            let found = recent
                .iter()
                .position(|r| (r.0, r.1) == (self.number, index));
            match found {
                Some(0) => {}
                Some(i) => recent.swap(0, i),
                None => {
                    recent.truncate(3);
                    recent.insert(0, (self.number, index, self.fetch(index)));
                }
            }
            f(recent[0].2.get().expect("fetched"))
        })
    }

    fn fetch(&self, index: usize) -> Arc<OnceLock<Block>> {
        let cell = {
            let mut kept = self.kept.lock().expect("no panic while looking");
            kept.now += 1;
            let now = kept.now;
            let (used, cell) = kept.blocks.entry(index).or_default();
            *used = now;
            let cell = cell.clone();
            if kept.blocks.len() > KEPT {
                let oldest = kept.blocks.iter().min_by_key(|b| b.1.0).map(|b| *b.0);
                oldest.map(|i| kept.blocks.remove(&i));
            }
            cell
        };
        cell.get_or_init(|| {
            let (block, stats) = self.work_out(index);
            let mut all = self.stats.lock().expect("no panic while counting");
            all.insert(index, stats);
            block
        });
        cell
    }

    /// One block with one more row and column, so that each place between
    /// samples lies in a single block.
    fn work_out(&self, index: usize) -> (Block, DemStats) {
        let across = self.grid.blocks()[0];
        let (column, row) = (index % across * BLOCK, index / across * BLOCK);
        let own = Window {
            column,
            row,
            columns: (BLOCK + 1).min(self.grid.columns - column),
            rows: (BLOCK + 1).min(self.grid.rows - row),
        };
        let first = [column, row].map(|i| i.saturating_sub(SEA_FLOOR));
        let window = Window {
            column: first[0],
            row: first[1],
            columns: (column + own.columns + SEA_FLOOR).min(self.grid.columns) - first[0],
            rows: (row + own.rows + SEA_FLOOR).min(self.grid.rows) - first[1],
        };
        let mut heights = self.raw(window);
        let counted =
            |(c, r): Cell| (column..column + BLOCK).contains(&c) && (row..row + BLOCK).contains(&r);
        let stats = self.fill_gaps(window, &mut heights, counted);
        let mut out = Vec::with_capacity(own.columns * own.rows);
        for r in 0..own.rows {
            let start = window.index((own.column, own.row + r)).expect("inside");
            out.extend(&heights[start..start + own.columns]);
        }
        let block = Block {
            window: own,
            heights: out,
        };
        (block, stats)
    }

    /// Small enclosed gaps are interpolated from their rim. Everything else
    /// without data is sea and gets an invented, gently sloping floor.
    fn fill_gaps(
        &self,
        window: Window,
        heights: &mut [f64],
        counted: impl Fn(Cell) -> bool,
    ) -> DemStats {
        let mut stats = DemStats::default();
        let mut seen = vec![false; heights.len()];
        let mut sea = Vec::new();
        for start in 0..heights.len() {
            if seen[start] || !heights[start].is_nan() {
                continue;
            }
            let mut gap = vec![start];
            seen[start] = true;
            let (mut touches_edge, mut goes_on) = (false, false);
            let mut next = 0;
            while next < gap.len() {
                let i = gap[next];
                next += 1;
                let mut count = 0;
                for cell in self.grid.neighbours(window.cell(i)) {
                    count += 1;
                    let Some(j) = window.index(cell) else {
                        goes_on = true;
                        continue;
                    };
                    if !seen[j] && heights[j].is_nan() {
                        seen[j] = true;
                        gap.push(j);
                    }
                }
                touches_edge |= count < 4;
            }
            let hole = if touches_edge || gap.len() > self.max_hole_cells {
                None
            } else if goes_on {
                self.whole_hole(window, heights, window.cell(start))
            } else {
                Some(gap.iter().map(|&i| window.cell(i)).collect())
            };
            match hole {
                None => sea.extend(gap),
                Some(hole) => {
                    if counted(hole[0]) {
                        stats.filled_holes += 1;
                        stats.filled_cells += hole.len();
                    }
                    self.interpolate(window, heights, &hole);
                }
            }
        }
        stats.sea_cells = sea.iter().filter(|&&i| counted(window.cell(i))).count();
        lay_sea_floor(window, heights, &sea);
        stats
    }

    /// Is there no data at a cell, which may lie outside the window?
    fn missing(&self, window: Window, heights: &[f64], cell: Cell) -> bool {
        self.height_of(window, heights, cell).is_nan()
    }

    fn height_of(&self, window: Window, heights: &[f64], cell: Cell) -> f64 {
        match window.index(cell) {
            Some(i) => heights[i],
            None => self.measured(cell),
        }
    }

    /// All cells of a gap that leaves the window, in the order in which one
    /// finds them from the first. Nothing if it is no hole after all.
    fn whole_hole(&self, window: Window, heights: &[f64], start: Cell) -> Option<Vec<Cell>> {
        let around = |start: Cell| {
            let mut gap = vec![start];
            let mut seen = BTreeSet::from([start]);
            let mut next = 0;
            while next < gap.len() {
                let mut count = 0;
                for cell in self.grid.neighbours(gap[next]) {
                    count += 1;
                    if !seen.contains(&cell) && self.missing(window, heights, cell) {
                        seen.insert(cell);
                        gap.push(cell);
                    }
                }
                next += 1;
                if count < 4 || gap.len() > self.max_hole_cells {
                    return None;
                }
            }
            Some(gap)
        };
        // The same start for every block that the hole touches.
        let first = around(start)?.into_iter().min_by_key(|&(c, r)| (r, c))?;
        around(first)
    }

    fn interpolate(&self, window: Window, heights: &mut [f64], gap: &[Cell]) {
        let place: BTreeMap<Cell, usize> = gap.iter().copied().zip(0..).collect();
        // Cells of the gap by number, and fixed heights on its rim.
        let around: Vec<Vec<std::result::Result<usize, f64>>> = gap
            .iter()
            .map(|&cell| {
                let near = self.grid.neighbours(cell);
                near.map(|n| match place.get(&n) {
                    Some(&i) => Ok(i),
                    None => Err(self.height_of(window, heights, n)),
                })
                .collect()
            })
            .collect();
        let mut filled = vec![f64::NAN; gap.len()];
        // Layer by layer inwards for a start value, then relax to a smooth surface.
        let mut open: Vec<usize> = (0..gap.len()).collect();
        while !open.is_empty() {
            let known: Vec<(usize, f64)> = open
                .iter()
                .filter_map(|&i| {
                    let near = around[i]
                        .iter()
                        .map(|n| n.map_or_else(|h| h, |j| filled[j]));
                    let near: Vec<f64> = near.filter(|h| !h.is_nan()).collect();
                    (!near.is_empty()).then(|| (i, near.iter().sum::<f64>() / near.len() as f64))
                })
                .collect();
            for &(i, h) in &known {
                filled[i] = h;
            }
            open.retain(|&i| filled[i].is_nan());
        }
        for _ in 0..200 {
            for i in 0..gap.len() {
                let near = around[i]
                    .iter()
                    .map(|n| n.map_or_else(|h| h, |j| filled[j]));
                filled[i] = near.sum::<f64>() / 4.0;
            }
        }
        for (&cell, h) in gap.iter().zip(filled) {
            if let Some(i) = window.index(cell) {
                heights[i] = h;
            }
        }
    }

    /// Where a place lies among the samples: cell and the way to the next one.
    fn locate(&self, p: DVec2) -> (Cell, [f64; 2]) {
        let Grid {
            first,
            columns,
            rows,
        } = self.grid;
        let x = (p.x / BASE_SPACING - first[0] as f64).clamp(0.0, (columns - 1) as f64);
        let y = (p.y / BASE_SPACING - first[1] as f64).clamp(0.0, (rows - 1) as f64);
        let (c, r) = ((x as usize).min(columns - 2), (y as usize).min(rows - 2));
        ((c, r), [x - c as f64, y - r as f64])
    }

    fn block_of(&self, (c, r): Cell) -> usize {
        r / BLOCK * self.grid.blocks()[0] + c / BLOCK
    }

    /// Bilinear height; positions outside are clamped to the edge.
    pub fn sample(&self, p: DVec2) -> f64 {
        let (cell, part) = self.locate(p);
        self.with_block(self.block_of(cell), |b| b.sample(cell, part))
    }
}

impl Block {
    fn sample(&self, (c, r): Cell, [fx, fy]: [f64; 2]) -> f64 {
        let i = self.window.index((c, r)).expect("the block of this cell");
        let at = |i: usize| self.heights[i];
        let north = i + self.window.columns;
        let low = at(i) + (at(i + 1) - at(i)) * fx;
        let high = at(north) + (at(north + 1) - at(north)) * fx;
        low + (high - low) * fy
    }
}

/// Falls with the distance to land in cells, along the grid.
fn lay_sea_floor(window: Window, heights: &mut [f64], sea: &[usize]) {
    let near = |i: usize| {
        let (c, r) = (i % window.columns, i / window.columns);
        let west = (c > 0).then(|| i - 1);
        let east = (c + 1 < window.columns).then_some(i + 1);
        let south = (r > 0).then(|| i - window.columns);
        let north = (r + 1 < window.rows).then_some(i + window.columns);
        [west, east, south, north].into_iter().flatten()
    };
    let mut steps = vec![u32::MAX; heights.len()];
    let shore = |&i: &usize| near(i).any(|j| !heights[j].is_nan());
    let mut ring: Vec<usize> = sea.iter().copied().filter(shore).collect();
    ring.iter().for_each(|&i| steps[i] = 1);
    let mut distance = 1;
    while !ring.is_empty() {
        distance += 1;
        let mut outer = Vec::new();
        for &i in &ring {
            for j in near(i) {
                if heights[j].is_nan() && steps[j] == u32::MAX {
                    steps[j] = distance;
                    outer.push(j);
                }
            }
        }
        ring = outer;
    }
    for &i in sea {
        let metres = f64::from(steps[i].min(1000)) * BASE_SPACING;
        heights[i] = -(0.3 + metres * 0.05).min(15.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geo::Island;
    use std::io::Cursor;

    fn sheet(columns: usize, west: f64, offset: f32) -> DemSheet {
        let step = 0.27 / 3600.0;
        DemSheet {
            width: columns,
            height: 40,
            north_west: LatLon::new(-8.6, west),
            step: LatLon::new(step, step),
            values: (0..columns * 40)
                .map(|i| 100.0 + (i / columns) as f32 + offset)
                .collect(),
        }
    }

    #[test]
    fn geotiff_round_trip_keeps_values_position_and_gaps() {
        let mut s = sheet(30, 105.5, 0.0);
        s.values[77] = f32::NAN;
        let mut file = Cursor::new(Vec::new());
        s.encode(&mut file).unwrap();
        let back = DemSheet::decode(Cursor::new(file.into_inner())).unwrap();
        assert_eq!((back.width, back.height), (30, 40));
        assert!((back.north_west.lat - s.north_west.lat).abs() < 1e-10);
        assert!((back.north_west.lon - s.north_west.lon).abs() < 1e-10);
        for (a, b) in s.values.iter().zip(&back.values) {
            assert!(a == b || (a.is_nan() && b.is_nan()));
        }
    }

    #[test]
    fn adjacent_sheets_leave_no_gap_and_no_step() {
        let step = 0.27 / 3600.0;
        // The second sheet starts exactly where the first ends, 2 m higher.
        let sheets = [sheet(30, 105.5, 0.0), sheet(30, 105.5 + 27.0 * step, 2.0)];
        let y = -8.6 - 20.0 * step;
        let mut previous: Option<f64> = None;
        for i in 0..560 {
            let p = LatLon::new(y, 105.5 + f64::from(i) * 0.1 * step);
            let (mut sum, mut weight) = (0.0, 0.0);
            for (h, w) in sheets.iter().filter_map(|s| s.sample(p)) {
                sum += h * w;
                weight += w;
            }
            assert!(weight > 0.0, "gap at {i}");
            let h = sum / weight;
            if let Some(before) = previous {
                assert!((h - before).abs() < 0.2, "step of {} at {i}", h - before);
            }
            previous = Some(h);
        }
    }

    #[test]
    fn small_holes_are_filled_and_open_gaps_become_sea() {
        let field = HeightField::from_fn(DVec2::ZERO, DVec2::splat(800.0), 50, |p| {
            let hole = p.distance(DVec2::new(600.0, 400.0)) < 25.0;
            (p.x > 200.0 && !hole).then_some(p.x / 10.0)
        });
        let filled = field.sample(DVec2::new(600.0, 400.0));
        assert_eq!(field.stats().filled_holes, 1);
        assert!((filled - 60.0).abs() < 0.5, "{filled}");
        assert!(field.sample(DVec2::new(190.0, 400.0)) < 0.0);
        assert!(field.sample(DVec2::new(0.0, 400.0)) < field.sample(DVec2::new(190.0, 400.0)));
    }

    #[test]
    fn coarse_rasters_are_read_along_a_curve() {
        let step = 1.0 / 3600.0;
        let mut s = sheet(40, 105.5, 0.0);
        s.step = LatLon::new(step, step);
        // A round hill: its top lies between four pixels.
        let hill = |x: f64, y: f64| 100.0 - (x - 19.5).powi(2) - (y - 19.5).powi(2);
        s.values = (0..1600)
            .map(|i| hill((i % 40) as f64, (i / 40) as f64) as f32)
            .collect();
        let at = |x: f64, y: f64| {
            let p = LatLon::new(s.north_west.lat - y * step, 105.5 + x * step);
            s.sample(p).unwrap().0
        };
        for (x, y) in [(19.5, 19.5), (12.25, 20.75), (18.0, 17.0)] {
            assert!((at(x, y) - hill(x, y)).abs() < 1e-3, "{}", at(x, y));
        }
        let before = at(5.0, 5.0);
        s.values[0] = f32::NAN;
        assert_eq!(s.sample(s.north_west).map(|v| v.0), None);
        assert!((before - hill(5.0, 5.0)).abs() < 1e-3);
    }

    #[test]
    fn projected_field_matches_the_raster() {
        let projection = Island::Java.projection();
        let s = sheet(60, 105.5, 0.0);
        let p = LatLon::new(-8.6 - 20.0 * s.step.lat, 105.5 + 30.0 * s.step.lon);
        let q = projection.forward(p);
        let field = HeightField::from_sheets(vec![s], &Coast::default(), &projection, q, q, 0);
        assert!(
            (field.sample(q) - 120.0).abs() < 0.05,
            "{}",
            field.sample(q)
        );
    }
}
