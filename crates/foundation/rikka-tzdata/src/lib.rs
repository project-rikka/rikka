//! The system's tzdata tables: countries (`iso3166.tab`) and zones with the coordinates of their
//! principal city (`zone.tab`).

use std::path::{Path, PathBuf};

const ROOT_ENV: &str = "TZDIR";

const ROOTS: [&str; 3] = [
    "/etc/zoneinfo",
    "/run/current-system/sw/share/zoneinfo",
    "/usr/share/zoneinfo",
];

const ZONES: &str = "zone.tab";
const COUNTRIES: &str = "iso3166.tab";
const COMMENT: char = '#';
const COLUMNS: char = '\t';
const MINUTES_PER_DEGREE: f64 = 60.0;
const SECONDS_PER_DEGREE: f64 = 3600.0;
const LATITUDE_DEGREE_DIGITS: usize = 2;
const LONGITUDE_DEGREE_DIGITS: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Country {
    /// ISO 3166-1 alpha-2, as `JP`.
    pub code: String,
    /// The English name tzdata gives.
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    /// The IANA name, as `Asia/Tokyo`.
    pub name: String,
    /// ISO 3166-1 alpha-2 code of the zone's country.
    pub country: String,
    /// Latitude of the zone's principal city in degrees, north positive.
    pub latitude: f64,
    /// Longitude of the zone's principal city in degrees, east positive.
    pub longitude: f64,
}

#[derive(Clone, Debug)]
pub struct Tzdata {
    root: PathBuf,
}

impl Tzdata {
    /// The installed tzdata: `$TZDIR`, then the usual system folders.
    #[must_use]
    pub fn find() -> Option<Tzdata> {
        std::env::var_os(ROOT_ENV)
            .map(PathBuf::from)
            .into_iter()
            .chain(ROOTS.into_iter().map(PathBuf::from))
            .find(|root| root.join(ZONES).is_file())
            .map(|root| Tzdata { root })
    }

    /// The tzdata in one folder.
    #[must_use]
    pub fn at(root: impl AsRef<Path>) -> Tzdata {
        Tzdata {
            root: root.as_ref().to_owned(),
        }
    }

    #[must_use]
    pub fn countries(&self) -> Vec<Country> {
        rows(&self.read(COUNTRIES))
            .filter_map(|row| row.split_once(COLUMNS))
            .map(|(code, name)| Country {
                code: code.to_owned(),
                name: name.trim().to_owned(),
            })
            .collect()
    }

    #[must_use]
    pub fn zones(&self) -> Vec<Zone> {
        rows(&self.read(ZONES)).filter_map(zone).collect()
    }

    #[must_use]
    pub fn zone(&self, name: &str) -> Option<Zone> {
        self.zones().into_iter().find(|zone| zone.name == name)
    }

    fn read(&self, table: &str) -> String {
        std::fs::read_to_string(self.root.join(table))
            .inspect_err(|error| tracing::warn!("failed to read tzdata {table}: {error}"))
            .unwrap_or_default()
    }
}

fn rows(table: &str) -> impl Iterator<Item = &str> {
    table
        .lines()
        .filter(|row| !row.starts_with(COMMENT) && !row.trim().is_empty())
}

fn zone(row: &str) -> Option<Zone> {
    let mut columns = row.split(COLUMNS);
    let country = columns.next()?;
    let (latitude, longitude) = coordinates(columns.next()?)?;
    let name = columns.next()?;
    Some(Zone {
        name: name.to_owned(),
        country: country.to_owned(),
        latitude,
        longitude,
    })
}

fn coordinates(text: &str) -> Option<(f64, f64)> {
    let split = text.get(1..)?.find(['+', '-'])? + 1;
    let (latitude, longitude) = text.split_at(split);
    Some((
        degrees(latitude, LATITUDE_DEGREE_DIGITS)?,
        degrees(longitude, LONGITUDE_DEGREE_DIGITS)?,
    ))
}

fn degrees(text: &str, degree_digits: usize) -> Option<f64> {
    let (sign, digits) = match text.split_at_checked(1)? {
        ("+", digits) => (1.0, digits),
        ("-", digits) => (-1.0, digits),
        _ => return None,
    };
    if !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let part = |from: usize, to: usize| digits.get(from..to)?.parse::<f64>().ok();
    let whole = part(0, degree_digits)?;
    let minutes = part(degree_digits, degree_digits + 2)?;
    let seconds = match digits.len() - degree_digits {
        2 => 0.0,
        4 => part(degree_digits + 2, degree_digits + 4)?,
        _ => return None,
    };
    Some(sign * (whole + minutes / MINUTES_PER_DEGREE + seconds / SECONDS_PER_DEGREE))
}
