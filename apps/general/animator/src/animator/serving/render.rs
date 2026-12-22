use std::path::PathBuf;
use std::time::Duration;

use animator_assistant::{RenderRequest, RenderView};
use animator_cast::Resolution;
use animator_stage::{Capture, CaptureResult, CaptureView, Picture};
use rikka_app::prelude::*;
use rikka_contact_sheet::{ContactSheet, Layout, Tile, tile_size};
use rikka_image::{Image, Png};
use rikka_tool::{Image as Shown, Media, Reply};
use rikka_types::PixelSize;
use tokio::sync::oneshot;

use super::camera::shot_of;
use super::{Answer, ServeError, ToolResult};
use crate::animator::Animator;

const WAIT: Duration = Duration::from_secs(300);

impl Animator {
    pub(super) fn render(
        &mut self,
        request: RenderRequest,
        heading: Option<String>,
        answer: Answer,
    ) {
        let frames = match request.frames.is_empty() {
            true => vec![self.transport.frame()],
            false => request.frames,
        };
        let view = capture_view(request.view);
        let resolution = self.output.resolution();
        let aspect = f64::from(resolution.width()) / f64::from(resolution.height().max(1));
        let layout = tile_size(
            frames.len(),
            aspect,
            tile_width(request.width.max(2), resolution),
        );
        let size = PixelSize::new(layout.width, layout.height);
        self.draw(frames, view, size, answer, move |pictures| {
            let drawn = sheet(pictures, layout);
            match (heading, drawn) {
                (None, drawn) => drawn,
                (Some(heading), Ok(reply)) => Ok(reply.prefaced(&format!("{heading}\n"))),
                (Some(heading), Err(error)) => Ok(unshown(&heading, &error)),
            }
        });
    }

    fn draw(
        &mut self,
        frames: Vec<u32>,
        view: CaptureView,
        size: PixelSize,
        answer: Answer,
        finish: impl FnOnce(Vec<Picture>) -> ToolResult + Send + 'static,
    ) {
        let (done, waiting) = oneshot::channel();
        {
            let mut stage = self.stage.lock();
            stage.capture(Capture {
                frames,
                view,
                size,
                done,
            });
            stage.watchers().repaint();
        }
        spawn(
            deliver(waiting, answer, finish),
            |_: &mut Animator, (): ()| skip_view(),
        );
    }

    pub(super) fn write_picture(
        &mut self,
        path: PathBuf,
        frame: Option<u32>,
        view: RenderView,
        answer: Answer,
    ) {
        let frame = self.frame_or_now(frame);
        let resolution = self.output.resolution();
        let size = PixelSize::new(resolution.width(), resolution.height());
        self.draw(
            vec![frame],
            capture_view(view),
            size,
            answer,
            move |pictures| {
                let picture = pictures.into_iter().next().ok_or(ServeError::StageClosed)?;
                let image = Image::from_rgba8(size.width, size.height, picture.rgba)?;
                rikka_fs::replace(&path, &image.encode(Png)?)?;
                Ok(Reply::new(format!(
                    "Wrote frame {frame}, {}×{}, to {}.",
                    size.width,
                    size.height,
                    path.display()
                )))
            },
        );
    }
}

fn capture_view(view: RenderView) -> CaptureView {
    match view {
        RenderView::Film => CaptureView::CameraMotion,
        RenderView::View => CaptureView::Free,
        RenderView::Placed(placement) => CaptureView::Shot(shot_of(&placement)),
    }
}

fn unshown(heading: &str, error: &ServeError) -> Reply {
    Reply::new(format!(
        "{heading}\nIt could not be shown: {}",
        animator_ui::error_chain(error)
    ))
}

async fn deliver(
    waiting: oneshot::Receiver<CaptureResult>,
    mut answer: Answer,
    finish: impl FnOnce(Vec<Picture>) -> ToolResult + Send + 'static,
) {
    let captured = tokio::select! {
        captured = tokio::time::timeout(WAIT, waiting) => captured,
        () = answer.unheard() => return,
    };
    let result = match captured {
        Ok(Ok(Ok(pictures))) => tokio::task::spawn_blocking(move || finish(pictures))
            .await
            .unwrap_or_else(|error| Err(ServeError::DrawingTask(error))),
        Ok(Ok(Err(error))) => Err(ServeError::Capture(error)),
        Ok(Err(_)) => Err(ServeError::StageClosed),
        Err(_) => Err(ServeError::RenderTimeout),
    };
    answer.send(result);
}

fn tile_width(longest: u32, output: Resolution) -> u32 {
    match output.is_portrait() {
        true => (longest * output.width() / output.height()).max(1),
        false => longest,
    }
}

fn sheet(pictures: Vec<Picture>, layout: Layout) -> ToolResult {
    let Layout {
        columns,
        width,
        height,
        ..
    } = layout;
    let frames: Vec<String> = pictures
        .iter()
        .map(|picture| picture.frame.to_string())
        .collect();
    let pouring: Vec<String> = pictures
        .iter()
        .filter(|picture| picture.liquid_pending)
        .map(|picture| picture.frame.to_string())
        .collect();
    let tiles = pictures
        .into_iter()
        .map(|picture| Tile {
            width,
            height,
            label: Some(format!("frame {}", picture.frame)),
            rgba: picture.rgba,
        })
        .collect();
    let png = ContactSheet::new(tiles, columns)
        .png()
        .map_err(ServeError::ContactSheet)?;
    let report = match frames.len() {
        1 => format!("Frame {}, {width}×{height}.", frames[0]),
        _ => format!(
            "Frames {} in {columns} columns, left to right and top to bottom, each {width}×{height}.",
            frames.join(", ")
        ),
    };
    let report = match pouring.is_empty() {
        true => report,
        false => format!(
            "{report} The liquid is still being computed at {}; render again later.",
            pouring.join(", ")
        ),
    };
    Ok(Reply::new(report).display(Shown::inline(Media::Png, png)))
}
