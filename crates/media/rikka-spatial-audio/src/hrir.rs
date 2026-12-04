use std::collections::HashMap;
use std::f32::consts::PI;
use std::path::Path;

use glam::Vec3;
use rikka_file_format::{BinaryFormat, Reader};
use rikka_shipped::Shipped;

use crate::error::Error;

const FORMAT: BinaryFormat = BinaryFormat::new("Rikka HRIR table", *b"RKHRTF\0\0");

const SHIPPED: Shipped = Shipped {
    variable: "RIKKA_HRTF_PATH",
    #[cfg(unix)]
    installed: "share/rikka/hrtf",
    #[cfg(windows)]
    installed: "hrtf",
};

const SHIPPED_TABLE: &str = "sadie-ii-d1.rhrtf";

const MEASUREMENT_BYTES: usize = 5 * 4;

const TRIANGLE_BYTES: usize = 3 * 4;

pub(crate) const MAX_SAMPLE_RATE: u32 = 768_000;

const MAX_TAPS: usize = 8192;

const MAX_MEASUREMENTS: usize = 1 << 20;

const COVERAGE_TOLERANCE: f32 = 1e-3;

#[derive(Clone, Debug, PartialEq)]
pub struct Hrir {
    pub onset: f32,
    pub taps: Vec<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Measurement {
    pub direction: Vec3,
    pub left: Hrir,
    pub right: Hrir,
}

#[derive(Clone, Debug)]
pub struct HrirSet {
    sample_rate: u32,
    measurements: Vec<Measurement>,
    triangles: Vec<[u32; 3]>,
    neighbours: Vec<[u32; 3]>,
}

impl HrirSet {
    pub fn new(
        sample_rate: u32,
        mut measurements: Vec<Measurement>,
        triangles: Vec<[u32; 3]>,
    ) -> Result<HrirSet, Error> {
        if sample_rate == 0 || sample_rate > MAX_SAMPLE_RATE {
            return Err(Error::SampleRate(sample_rate));
        }
        if measurements.len() < 4 || measurements.len() > MAX_MEASUREMENTS {
            return Err(Error::HrirSet("the measurement count is out of range"));
        }
        for measurement in &mut measurements {
            measurement.direction = measurement
                .direction
                .try_normalize()
                .ok_or(Error::HrirSet("a direction is zero or not finite"))?;
            for hrir in [&measurement.left, &measurement.right] {
                check_hrir(hrir)?;
            }
        }
        let directions: Vec<Vec3> = measurements.iter().map(|m| m.direction).collect();
        let neighbours = triangulation(&directions, &triangles).map_err(Error::HrirSet)?;
        Ok(HrirSet {
            sample_rate,
            measurements,
            triangles,
            neighbours,
        })
    }

    pub fn decode(bytes: &[u8]) -> Result<HrirSet, Error> {
        let mut input = Reader::new(bytes);
        FORMAT.read_header(&mut input)?;
        let sample_rate: u32 = input.get()?;
        let count = input.count32(MEASUREMENT_BYTES + 2 * 4)?;
        let length = input.get::<u32>()? as usize;
        if length == 0 || length > MAX_TAPS {
            return Err(Error::HrirSet("the tap count is out of range"));
        }
        let mut rows = Vec::with_capacity(count);
        for _ in 0..count {
            let row: [f32; 5] = [
                input.get()?,
                input.get()?,
                input.get()?,
                input.get()?,
                input.get()?,
            ];
            rows.push(row);
        }
        let triangle_count = input.count32(TRIANGLE_BYTES)?;
        let mut triangles = Vec::with_capacity(triangle_count);
        for _ in 0..triangle_count {
            triangles.push([input.get()?, input.get()?, input.get()?]);
        }
        let data = input.take(count * 2 * length * 4)?;
        input.finish()?;
        let mut responses = data
            .as_chunks::<4>()
            .0
            .iter()
            .copied()
            .map(f32::from_le_bytes);
        let mut next = |onset| Hrir {
            onset,
            taps: responses.by_ref().take(length).collect(),
        };
        let measurements = rows
            .into_iter()
            .map(|[x, y, z, left, right]| Measurement {
                direction: Vec3::new(x, y, z),
                left: next(left),
                right: next(right),
            })
            .collect();
        HrirSet::new(sample_rate, measurements, triangles)
    }

    pub fn read(path: impl AsRef<Path>) -> Result<HrirSet, Error> {
        let path = path.as_ref();
        let bytes = std::fs::read(path).map_err(|source| Error::Read {
            path: path.to_owned(),
            source,
        })?;
        HrirSet::decode(&bytes)
    }

    pub fn shipped() -> Result<HrirSet, Error> {
        let path = SHIPPED
            .find(SHIPPED_TABLE)
            .ok_or(Error::NotInstalled(SHIPPED_TABLE))?;
        HrirSet::read(path)
    }

    #[must_use]
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    #[must_use]
    pub fn measurements(&self) -> &[Measurement] {
        &self.measurements
    }

    #[must_use]
    pub fn triangles(&self) -> &[[u32; 3]] {
        &self.triangles
    }

    pub(crate) fn neighbours(&self) -> &[[u32; 3]] {
        &self.neighbours
    }
}

fn check_hrir(hrir: &Hrir) -> Result<(), Error> {
    if hrir.taps.is_empty() || hrir.taps.len() > MAX_TAPS {
        return Err(Error::HrirSet("a response's tap count is out of range"));
    }
    if !hrir.taps.iter().all(|tap| tap.is_finite()) {
        return Err(Error::HrirSet(
            "a response holds a value that is not finite",
        ));
    }
    if !(hrir.onset.is_finite() && hrir.onset >= 0.0) {
        return Err(Error::HrirSet("an onset is negative or not finite"));
    }
    Ok(())
}

fn triangulation(
    directions: &[Vec3],
    triangles: &[[u32; 3]],
) -> Result<Vec<[u32; 3]>, &'static str> {
    let mut edges = HashMap::with_capacity(triangles.len() * 3);
    let mut coverage = 0.0_f64;
    for (index, triangle) in triangles.iter().enumerate() {
        let [a, b, c] = triangle.map(|vertex| directions.get(vertex as usize).copied());
        let (Some(a), Some(b), Some(c)) = (a, b, c) else {
            return Err("a triangle names a measurement that does not exist");
        };
        let determinant = a.dot(b.cross(c));
        if determinant <= 0.0 {
            return Err("a triangle is degenerate or wound clockwise");
        }
        coverage += f64::from(2.0 * determinant.atan2(1.0 + a.dot(b) + b.dot(c) + c.dot(a)));
        for corner in 0..3 {
            let edge = (triangle[(corner + 1) % 3], triangle[(corner + 2) % 3]);
            if edges.insert(edge, index as u32).is_some() {
                return Err("an edge is used twice in the same direction");
            }
        }
    }
    let sphere = 4.0 * f64::from(PI);
    if ((coverage - sphere) / sphere).abs() > f64::from(COVERAGE_TOLERANCE) {
        return Err("the triangles do not cover the sphere exactly once");
    }
    triangles
        .iter()
        .map(|triangle| {
            let mut across = [0; 3];
            for (corner, neighbour) in across.iter_mut().enumerate() {
                let reverse = (triangle[(corner + 2) % 3], triangle[(corner + 1) % 3]);
                *neighbour = *edges
                    .get(&reverse)
                    .ok_or("the triangulation is not closed")?;
            }
            Ok(across)
        })
        .collect()
}
