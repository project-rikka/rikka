use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use rikka_app::prelude::*;
use rikka_contact_sheet::{ContactSheet, Layout, Tile, tile_size};
use rikka_image_edit::Imaging;
use rikka_tool::{Image, Media, Reply};
use rikka_types::{CancelToken, PixelSize};
use video_editor_assistant::{Clock, Frames, MOST_FRAMES, Source, Span, Time, ViewOrder};
use video_editor_project::{Project, Rate};
use video_editor_render::{Request, Sequence};

use super::reads::{Resolved, answered};
use super::{Answer, ServeResult, reply};
use crate::editor::VideoEditor;

struct Glimpse {
    frame: i64,
    label: String,
}

impl VideoEditor {
    pub(super) fn show_frames(&mut self, order: ViewOrder, answer: Answer) {
        skip_view();
        match &order.source {
            Source::Program => self.show_program(&order, answer),
            Source::Media(media) => match self.resolve(media) {
                Ok(resolved) => self.show_media(&order, resolved, answer),
                Err(refusal) => reply(answer, Err(refusal)),
            },
        }
    }

    pub(super) fn show_landed(&mut self, order: &ViewOrder, landed: String, answer: Answer) {
        let unshown = |landed: &str, reason: &str| {
            Reply::new(format!(
                "{landed}\nThe change landed but is not shown: {reason}."
            ))
        };
        match self.program_frames(order) {
            Ok(draw) => spawn_blocking(
                move || {
                    let shown = match draw() {
                        Ok(shown) => shown.prefaced(&format!("{landed}\n")),
                        Err(reason) => unshown(&landed, &reason),
                    };
                    (Ok(shown), answer)
                },
                answered,
            ),
            Err(reason) => reply(answer, Ok(unshown(&landed, &reason))),
        }
    }

    fn show_program(&mut self, order: &ViewOrder, answer: Answer) {
        match self.program_frames(order) {
            Ok(draw) => spawn_blocking(move || (draw(), answer), answered),
            Err(refusal) => reply(answer, Err(refusal)),
        }
    }

    fn program_frames(
        &self,
        order: &ViewOrder,
    ) -> Result<impl FnOnce() -> ServeResult + Send + 'static, String> {
        let project = Arc::clone(self.project());
        if project.is_empty() {
            return Err("the timeline is empty".to_owned());
        }
        let clock = self.clock();
        let shown = chosen(&order.frames, &clock, Some(&project))?;
        let compute = rikka_picture::SharedGpu::published_compute()
            .ok_or("no GPU is ready to render frames")?;
        let imaging = Imaging::shared(&compute);
        let format = project.format();
        let layout = tile_size(
            shown.len(),
            f64::from(format.width) / f64::from(format.height.max(1)),
            order.width,
        );
        Ok(move || rendered(&project, &shown, layout, &imaging, &clock))
    }

    fn show_media(&mut self, order: &ViewOrder, resolved: Resolved, answer: Answer) {
        let rate = self.project().rate();
        let frames = order.frames.clone();
        let width = order.width;
        spawn_blocking(
            move || (stills(&resolved, &frames, rate, width), answer),
            answered,
        );
    }
}

fn spread(span: std::ops::Range<i64>, count: u32) -> Vec<i64> {
    let length = span.end - span.start;
    let count = i64::from(count).min(length).max(1);
    (0..count)
        .map(|index| span.start + length * (2 * index + 1) / (2 * count))
        .collect()
}

fn chosen(
    frames: &Frames,
    clock: &Clock,
    program: Option<&Project>,
) -> Result<Vec<Glimpse>, String> {
    let last = (clock.end - 1).max(0);
    let whole = Span {
        from: Time::Start,
        to: Time::End,
    };
    let labelled = |frame: i64| Glimpse {
        frame,
        label: clock.timecode(frame),
    };
    Ok(match frames {
        Frames::At(times) => times
            .iter()
            .map(|time| Ok(labelled(time.frame(clock)?.min(last))))
            .collect::<Result<Vec<_>, String>>()?,
        Frames::Spread { span, count } => {
            spread(span.as_ref().unwrap_or(&whole).frames(clock)?, *count)
                .into_iter()
                .map(labelled)
                .collect()
        }
        Frames::Cuts { span } => {
            let project =
                program.ok_or("`cuts` reads the program; use Shots for cuts inside a file")?;
            let span = span.as_ref().unwrap_or(&whole).frames(clock)?;
            let cuts: Vec<i64> = project
                .edit_frames()
                .into_iter()
                .filter(|cut| *cut > span.start.max(0) && *cut < span.end.min(clock.end))
                .take(MOST_FRAMES as usize / 2)
                .collect();
            if cuts.is_empty() {
                return Err("there is no edit point in that span".to_owned());
            }
            cuts.into_iter()
                .flat_map(|cut| {
                    [
                        Glimpse {
                            frame: cut - 1,
                            label: format!("before {}", clock.timecode(cut)),
                        },
                        Glimpse {
                            frame: cut,
                            label: format!("after {}", clock.timecode(cut)),
                        },
                    ]
                })
                .collect()
        }
    })
}

pub(super) fn file_sheet(
    path: &Path,
    moments: &[(Duration, String)],
    width: u32,
) -> Result<(Vec<u8>, Layout), String> {
    let mut stills = rikka_video::Stills::open(path).map_err(|error| error.to_string())?;
    let info = stills.info();
    let layout = tile_size(
        moments.len(),
        f64::from(info.width) / f64::from(info.height.max(1)),
        width,
    );
    stills.set_max_size(PixelSize::new(layout.width, layout.height));
    let mut tiles = Vec::with_capacity(moments.len());
    for (at, label) in moments {
        let still = stills
            .still(*at, Duration::ZERO)
            .map_err(|error| format!("{label} cannot be read: {error}"))?;
        let (tile_width, tile_height) = still.image.dimensions();
        tiles.push(Tile {
            width: tile_width,
            height: tile_height,
            rgba: still.image.into_rgba8(),
            label: Some(label.clone()),
        });
    }
    let png = ContactSheet::new(tiles, layout.columns)
        .png()
        .map_err(|error| error.to_string())?;
    Ok((png, layout))
}

fn rendered(
    project: &Arc<Project>,
    shown: &[Glimpse],
    layout: Layout,
    imaging: &Imaging,
    clock: &Clock,
) -> ServeResult {
    let mut sequence = Sequence::new(imaging.clone(), CancelToken::new());
    let mut tiles = Vec::with_capacity(shown.len());
    for frame in shown {
        let request =
            Request::new(Arc::clone(project), frame.frame).sized(layout.width, layout.height);
        let composite = sequence
            .render(&request)
            .map_err(|error| format!("frame {} could not be drawn: {error}", frame.frame))?
            .ok_or("drawing was cancelled")?;
        let rgba = composite
            .picture
            .to_rgba8()
            .map_err(|error| format!("frame {} could not be read: {error}", frame.frame))?;
        tiles.push(Tile {
            width: layout.width,
            height: layout.height,
            rgba,
            label: Some(frame.label.clone()),
        });
    }
    let png = ContactSheet::new(tiles, layout.columns)
        .png()
        .map_err(|error| error.to_string())?;
    let frames: Vec<String> = shown.iter().map(|frame| clock.stamp(frame.frame)).collect();
    Ok(Reply::new(format!(
        "{} frame(s) of the program, {}×{} each, {} per row, left to right and top to bottom: {}.",
        shown.len(),
        layout.width,
        layout.height,
        layout.columns,
        frames.join(", ")
    ))
    .display(Image::inline(Media::Png, png)))
}

fn stills(resolved: &Resolved, frames: &Frames, rate: Rate, width: u32) -> ServeResult {
    let path: &PathBuf = &resolved.path;
    let media = match &resolved.media {
        Some(media) => media.clone(),
        None => {
            crate::probe::footage(path).map_err(|error| format!("{}: {error}", path.display()))?
        }
    };
    if media.picture().is_none() {
        return Err(format!("{} has no picture", path.display()));
    }
    let clock = Clock::of_media(rate, media.frames(rate));
    let shown = chosen(frames, &clock, None)?;
    let moments: Vec<(Duration, String)> = shown
        .iter()
        .map(|frame| (rate.start_of(frame.frame), frame.label.clone()))
        .collect();
    let (png, layout) = file_sheet(path, &moments, width)?;
    let labels: Vec<&str> = shown.iter().map(|frame| frame.label.as_str()).collect();
    Ok(Reply::new(format!(
        "{} frame(s) of {}, times in the file, {} per row: {}.",
        shown.len(),
        path.display(),
        layout.columns,
        labels.join(", ")
    ))
    .display(Image::inline(Media::Png, png)))
}
