use paint_assistant::{CanvasStep, Cropping};
use paint_document::{Area, Edit, Region, Reshape};
use rikka_types::Color;

use super::{Composer, Refusal, refused};

const MAX_SIDE: u32 = 300_000;

impl Composer<'_> {
    pub(super) fn canvas(&mut self, step: CanvasStep) -> Result<(), Refusal> {
        let edit = self.reshaped(step)?;
        self.apply(&edit)
    }

    fn reshaped(&self, step: CanvasStep) -> Result<Edit, Refusal> {
        let (width, height) = self.size();
        let canvas = self.area();
        let extension = match self.document.is_opaque() {
            true => Color::WHITE,
            false => Color::TRANSPARENT,
        };
        Ok(match step {
            CanvasStep::Crop(cropping) => {
                let region = match cropping {
                    Cropping::Rect(rect) => {
                        Region::rectangle(Area::new(rect.left, rect.top, rect.width, rect.height))
                    }
                    Cropping::Selection => self.document.selection().clone(),
                }
                .clipped(canvas);
                if region.is_empty() {
                    return Err(refused(match cropping {
                        Cropping::Selection => "nothing is selected; give `rect`",
                        Cropping::Rect(_) => "the crop lies outside the canvas",
                    }));
                }
                Edit::Crop(region)
            }
            CanvasStep::Resize {
                width: asked_width,
                height: asked_height,
                resampling,
            } => {
                let (width, height) = proportional(asked_width, asked_height, width, height);
                fits(width, height)?;
                Edit::Reshape(Reshape::Resize {
                    width,
                    height,
                    resampling,
                })
            }
            CanvasStep::Extend {
                width: asked_width,
                height: asked_height,
                anchor,
                fill,
            } => {
                let (width, height) =
                    (asked_width.unwrap_or(width), asked_height.unwrap_or(height));
                fits(width, height)?;
                Edit::Reshape(Reshape::CanvasSize {
                    width,
                    height,
                    anchor,
                    fill: fill.unwrap_or(extension),
                })
            }
            CanvasStep::Rotate {
                degrees,
                resampling,
                fill,
            } => Edit::Reshape(Reshape::Rotate {
                degrees,
                resampling,
                fill: fill.unwrap_or(extension),
            }),
            CanvasStep::Turn(turn) => Edit::Reshape(Reshape::Turn(turn)),
            CanvasStep::Flip(flip) => Edit::Reshape(Reshape::Flip(flip)),
            CanvasStep::Convert { profile, intent } => Edit::Convert { profile, intent },
        })
    }
}

fn proportional(
    width: Option<u32>,
    height: Option<u32>,
    from_width: u32,
    from_height: u32,
) -> (u32, u32) {
    let scaled = |value: u32, along: u32, across: u32| {
        ((f64::from(value) * f64::from(across) / f64::from(along.max(1))).round() as u32).max(1)
    };
    match (width, height) {
        (Some(width), Some(height)) => (width, height),
        (Some(width), None) => (width, scaled(width, from_width, from_height)),
        (None, Some(height)) => (scaled(height, from_height, from_width), height),
        (None, None) => (from_width, from_height),
    }
}

fn fits(width: u32, height: u32) -> Result<(), Refusal> {
    match width <= MAX_SIDE && height <= MAX_SIDE {
        true => Ok(()),
        false => Err(refused(format!(
            "{width}×{height} is larger than {MAX_SIDE} px on a side"
        ))),
    }
}
