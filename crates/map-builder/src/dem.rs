//! Elevation rasters and the projected 8 m height field built from them.

use crate::coast::Coast;
use crate::{Result, in_file};
use geo::{LatLon, Mercator};
use glam::DVec2;
use map_format::BASE_SPACING;
use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::path::Path;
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

/// Heights on the island plane at every multiple of 8 m, after gap filling.
#[derive(Clone, Debug)]
pub struct HeightField {
    /// Index of the south-west sample; sample `i` is at `i * 8 m`.
    first: [i64; 2],
    columns: usize,
    rows: usize,
    heights: Vec<f64>,
    pub stats: DemStats,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DemStats {
    pub filled_holes: usize,
    pub filled_cells: usize,
    pub sea_cells: usize,
}

impl HeightField {
    /// Covers `min..max` (plane metres) plus a margin. Where the coast is
    /// mapped it decides what is sea, whatever height the raster gives there.
    pub(crate) fn from_sheets(
        sheets: &[DemSheet],
        coast: &Coast,
        projection: &Mercator,
        min: DVec2,
        max: DVec2,
        max_hole_cells: usize,
    ) -> Self {
        let mut field = Self::raw(min, max, |p| {
            let at = projection.inverse(p);
            let (mut sum, mut weight) = (0.0, 0.0);
            for (h, w) in sheets.iter().filter_map(|s| s.sample(at)) {
                sum += h * w;
                weight += w;
            }
            (weight > 0.0).then(|| sum / weight)
        });
        if !coast.is_empty() {
            let corner = DVec2::new(field.first[0] as f64, field.first[1] as f64) * BASE_SPACING;
            let sea = coast.grid(corner, BASE_SPACING, field.columns, field.rows);
            for (h, sea) in field.heights.iter_mut().zip(sea) {
                // `max` would turn a gap into land.
                *h = if sea || h.is_nan() {
                    f64::NAN
                } else {
                    h.max(LOWEST_LAND)
                };
            }
        }
        field.fill_gaps(max_hole_cells);
        field
    }

    #[cfg(test)]
    pub(crate) fn from_fn(
        min: DVec2,
        max: DVec2,
        max_hole_cells: usize,
        height: impl Fn(DVec2) -> Option<f64>,
    ) -> Self {
        let mut field = Self::raw(min, max, height);
        field.fill_gaps(max_hole_cells);
        field
    }

    /// Without heights where there is no data.
    fn raw(min: DVec2, max: DVec2, height: impl Fn(DVec2) -> Option<f64>) -> Self {
        const MARGIN: i64 = 16;
        let low = (min / BASE_SPACING).floor();
        let high = (max / BASE_SPACING).ceil();
        let first = [low.x as i64 - MARGIN, low.y as i64 - MARGIN];
        let columns = (high.x as i64 + MARGIN - first[0] + 1) as usize;
        let rows = (high.y as i64 + MARGIN - first[1] + 1) as usize;
        let mut field = Self {
            first,
            columns,
            rows,
            heights: Vec::with_capacity(columns * rows),
            stats: DemStats::default(),
        };
        for r in 0..rows {
            for c in 0..columns {
                let p = DVec2::new((first[0] + c as i64) as f64, (first[1] + r as i64) as f64)
                    * BASE_SPACING;
                field.heights.push(height(p).unwrap_or(f64::NAN));
            }
        }
        field
    }

    fn neighbours(&self, i: usize) -> impl Iterator<Item = usize> + use<> {
        let (c, r) = (i % self.columns, i / self.columns);
        let (columns, rows) = (self.columns, self.rows);
        [(-1i64, 0i64), (1, 0), (0, -1), (0, 1)]
            .into_iter()
            .filter_map(move |(dc, dr)| {
                let (c, r) = (c as i64 + dc, r as i64 + dr);
                (c >= 0 && r >= 0 && c < columns as i64 && r < rows as i64)
                    .then(|| r as usize * columns + c as usize)
            })
    }

    /// Small enclosed gaps are interpolated from their rim. Everything else
    /// without data is sea and gets an invented, gently sloping floor.
    fn fill_gaps(&mut self, max_hole_cells: usize) {
        let n = self.heights.len();
        let mut seen = vec![false; n];
        let mut sea = Vec::new();
        for start in 0..n {
            if seen[start] || !self.heights[start].is_nan() {
                continue;
            }
            let mut gap = vec![start];
            seen[start] = true;
            let mut touches_edge = false;
            let mut next = 0;
            while next < gap.len() {
                let i = gap[next];
                next += 1;
                let mut count = 0;
                for j in self.neighbours(i) {
                    count += 1;
                    if !seen[j] && self.heights[j].is_nan() {
                        seen[j] = true;
                        gap.push(j);
                    }
                }
                touches_edge |= count < 4;
            }
            if touches_edge || gap.len() > max_hole_cells {
                sea.extend(gap);
            } else {
                self.stats.filled_holes += 1;
                self.stats.filled_cells += gap.len();
                self.interpolate(&gap);
            }
        }
        self.stats.sea_cells = sea.len();
        self.lay_sea_floor(&sea);
    }

    fn interpolate(&mut self, gap: &[usize]) {
        // Layer by layer inwards for a start value, then relax to a smooth surface.
        let mut open: Vec<usize> = gap.to_vec();
        while !open.is_empty() {
            let known: Vec<(usize, f64)> = open
                .iter()
                .filter_map(|&i| {
                    let around: Vec<f64> = self
                        .neighbours(i)
                        .map(|j| self.heights[j])
                        .filter(|h| !h.is_nan())
                        .collect();
                    (!around.is_empty())
                        .then(|| (i, around.iter().sum::<f64>() / around.len() as f64))
                })
                .collect();
            for &(i, h) in &known {
                self.heights[i] = h;
            }
            open.retain(|&i| self.heights[i].is_nan());
        }
        for _ in 0..200 {
            for &i in gap {
                let sum: f64 = self.neighbours(i).map(|j| self.heights[j]).sum();
                self.heights[i] = sum / 4.0;
            }
        }
    }

    fn lay_sea_floor(&mut self, sea: &[usize]) {
        let mut steps = vec![u32::MAX; self.heights.len()];
        let mut ring: Vec<usize> = sea
            .iter()
            .copied()
            .filter(|&i| self.neighbours(i).any(|j| !self.heights[j].is_nan()))
            .collect();
        ring.iter().for_each(|&i| steps[i] = 1);
        let mut distance = 1;
        while !ring.is_empty() {
            distance += 1;
            let mut outer = Vec::new();
            for &i in &ring {
                for j in self.neighbours(i) {
                    if self.heights[j].is_nan() && steps[j] == u32::MAX {
                        steps[j] = distance;
                        outer.push(j);
                    }
                }
            }
            ring = outer;
        }
        for &i in sea {
            let metres = if steps[i] == u32::MAX {
                1e4
            } else {
                f64::from(steps[i]) * BASE_SPACING
            };
            self.heights[i] = -(0.3 + metres * 0.05).min(15.0);
        }
    }

    fn at(&self, c: usize, r: usize) -> f64 {
        self.heights[r * self.columns + c]
    }

    /// Bilinear height; positions outside are clamped to the edge.
    pub fn sample(&self, p: DVec2) -> f64 {
        let x = (p.x / BASE_SPACING - self.first[0] as f64).clamp(0.0, (self.columns - 1) as f64);
        let y = (p.y / BASE_SPACING - self.first[1] as f64).clamp(0.0, (self.rows - 1) as f64);
        let (c, r) = (
            (x as usize).min(self.columns - 2),
            (y as usize).min(self.rows - 2),
        );
        let (fx, fy) = (x - c as f64, y - r as f64);
        let south = self.at(c, r) + (self.at(c + 1, r) - self.at(c, r)) * fx;
        let north = self.at(c, r + 1) + (self.at(c + 1, r + 1) - self.at(c, r + 1)) * fx;
        south + (north - south) * fy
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
        assert_eq!(field.stats.filled_holes, 1);
        let filled = field.sample(DVec2::new(600.0, 400.0));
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
        let field = HeightField::from_sheets(&[s], &Coast::default(), &projection, q, q, 0);
        assert!(
            (field.sample(q) - 120.0).abs() < 0.05,
            "{}",
            field.sample(q)
        );
    }
}
