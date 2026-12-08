use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use rikka_theme::{Ground, Theme};
use rikka_theme_wallpaper::{Painting, ThemeWallpaper};
use rikka_types::{Rect, Size};
use rikka_ui::{Fetch, fetch_blocking};

use crate::FIT;

const CELLS: u32 = 48;
const SAMPLED: u32 = 96;

#[derive(Clone, Debug, PartialEq)]
pub struct Luminance {
    columns: u32,
    rows: u32,
    natural: Size,
    cells: Arc<[f32]>,
}

impl Luminance {
    #[must_use]
    pub fn from_rgba8(width: u32, height: u32, pixels: &[u8]) -> Option<Luminance> {
        let (wide, tall) = (width as usize, height as usize);
        if wide == 0 || tall == 0 || pixels.len() != wide * tall * 4 {
            return None;
        }
        let longest = width.max(height);
        let columns = (width * CELLS).div_ceil(longest).clamp(1, width);
        let rows = (height * CELLS).div_ceil(longest).clamp(1, height);
        let linear: Vec<f32> = (0..=u8::MAX)
            .map(|encoded| rikka_types::srgb::to_linear(f32::from(encoded) / 255.0))
            .collect();
        let column_of: Vec<usize> = (0..width).map(|x| cell_of(x, width, columns)).collect();
        let mut sums = vec![0.0_f32; (columns * rows) as usize];
        let mut counts = vec![0_u32; (columns * rows) as usize];
        for (y, line) in (0..height).zip(pixels.chunks_exact(wide * 4)) {
            let first = cell_of(y, height, rows) * columns as usize;
            for (&[red, green, blue, alpha], column) in
                line.as_chunks::<4>().0.iter().zip(&column_of)
            {
                let light = rikka_types::srgb::luminance(
                    [red, green, blue].map(|encoded| linear[usize::from(encoded)]),
                );
                sums[first + column] += light * f32::from(alpha) / 255.0;
                counts[first + column] += 1;
            }
        }
        let cells = sums
            .iter()
            .zip(&counts)
            .map(|(sum, count)| sum / count_f32(*count))
            .collect();
        Some(Luminance {
            columns,
            rows,
            natural: Size::new(count_f32(width), count_f32(height)),
            cells,
        })
    }

    #[must_use]
    pub fn ground(&self, region: Rect, screen: Size) -> Ground {
        let shown = FIT.place(
            Rect::new(0.0, 0.0, screen.width, screen.height),
            self.natural,
        );
        let columns = span(
            region.min_x(),
            region.max_x(),
            shown.min_x(),
            shown.width(),
            self.columns,
        );
        let rows = span(
            region.min_y(),
            region.max_y(),
            shown.min_y(),
            shown.height(),
            self.rows,
        );
        let (mut darkest, mut brightest) = (f32::MAX, f32::MIN);
        for row in rows {
            for column in columns.clone() {
                let light = self.cells[row * self.columns as usize + column];
                darkest = darkest.min(light);
                brightest = brightest.max(light);
            }
        }
        Ground::new(darkest, brightest)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FirstFrame {
    pub(crate) path: PathBuf,
    pub(crate) modified: Option<SystemTime>,
}

pub(crate) fn of_first_frame(frame: &FirstFrame) -> Option<Luminance> {
    let path = frame.path.clone();
    match fetch_blocking(frame.clone(), move || read_first_frame(&path)) {
        Fetch::Ready(luminance) => Some((*luminance).clone()),
        Fetch::Loading | Fetch::Failed(_) => None,
    }
}

fn read_first_frame(path: &Path) -> Result<Luminance, String> {
    let frame =
        rikka_media::still_with_max_size(path, rikka_media::PixelSize::new(SAMPLED, SAMPLED))
            .map_err(|error| {
                tracing::warn!(
                    "failed to read the first frame of {}: {error}",
                    path.display()
                );
                error.to_string()
            })?;
    let (width, height) = frame.dimensions();
    Luminance::from_rgba8(width, height, &frame.into_rgba8())
        .ok_or_else(|| format!("the first frame of {} is empty", path.display()))
}

pub(crate) fn of_theme(wallpaper: ThemeWallpaper, theme: &Theme) -> Option<Luminance> {
    let natural = wallpaper.natural_size();
    let scale = count_f32(SAMPLED) / natural.width.max(natural.height);
    let [width, height] = [natural.width, natural.height].map(|side| whole(side * scale));
    let painting = ThemeWallpaper::new(width, height).painting(theme);
    match fetch_blocking(painting, move || measure(painting, width, height)) {
        Fetch::Ready(luminance) => Some((*luminance).clone()),
        Fetch::Loading | Fetch::Failed(_) => None,
    }
}

fn measure(painting: Painting, width: u32, height: u32) -> Result<Luminance, String> {
    let pixels = painting.read_rgba8().map_err(|error| {
        tracing::warn!("failed to read the theme wallpaper back: {error}");
        error.to_string()
    })?;
    Luminance::from_rgba8(width, height, &pixels)
        .ok_or_else(|| format!("the theme wallpaper read back {} bytes", pixels.len()))
}

fn cell_of(at: u32, extent: u32, cells: u32) -> usize {
    at as usize * cells as usize / extent as usize
}

fn span(from: f32, to: f32, origin: f32, extent: f32, cells: u32) -> Range<usize> {
    if extent <= 0.0 {
        return 0..cells as usize;
    }
    let cell = |edge: f32| (edge - origin) / extent * count_f32(cells);
    let first = clamped(cell(from).floor(), cells);
    let last = clamped(cell(to).ceil() - 1.0, cells).max(first);
    first..last + 1
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the cell index is clamped into the grid first"
)]
fn clamped(cell: f32, cells: u32) -> usize {
    cell.clamp(0.0, count_f32(cells - 1)) as usize
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a rendition side is a small positive pixel count"
)]
fn whole(side: f32) -> u32 {
    side.round().max(1.0) as u32
}

#[expect(
    clippy::cast_precision_loss,
    reason = "picture sides and cell counts stay far below 2^24"
)]
fn count_f32(count: u32) -> f32 {
    count as f32
}
