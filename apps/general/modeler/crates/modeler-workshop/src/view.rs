use std::fmt::Write as _;
use std::sync::Arc;

use glam::{Mat4, Quat, Vec3};
use modeler_assistant::{ModeName, Ruling, ViewOrder};
use modeler_edit::{Side, SightFrom};
use modeler_figure::Bones;
use modeler_project::Reference;
use modeler_view::{Comparison, Mode, Picture, Shot, Staged, Subject, compare, hang, layout, rule};
use rikka_contact_sheet::{ContactSheet, GAP, MAX_SIDE, Tile, tile_size};
use rikka_image::Image;
use rikka_model::Bounds;
use rikka_rk3d::{ElementRef, Owner, TextureSlot};
use rikka_tool::Reply;
use rikka_types::PixelSize;

use crate::workshop::Desk;
use crate::{Told, listed, place, words};

const USUAL_WIDTH: u32 = 1200;
const USUAL_LAYOUT: u32 = 1024;
const NARROWEST: u32 = 256;
const MOST_VIEWS: usize = 8;

struct Sight {
    label: String,
    turn: Quat,
}

fn label(sight: SightFrom) -> String {
    Side::NAMES
        .iter()
        .find(|(_, side)| SightFrom::from(*side) == sight)
        .map_or_else(
            || format!("yaw {:.0}, pitch {:.0}", sight.yaw, sight.pitch),
            |(name, _)| (*name).to_owned(),
        )
}

fn sheet(tiles: Vec<(Picture, String)>, columns: u32, text: String) -> Told<Reply> {
    let tiles = tiles
        .into_iter()
        .map(|(picture, label)| Tile {
            width: picture.size.width,
            height: picture.size.height,
            rgba: picture.rgba,
            label: Some(label),
        })
        .collect();
    let png = ContactSheet::new(tiles, columns).png().map_err(words)?;
    Ok(Reply::new(text).image(rikka_tool::Image::png(png)))
}

fn spans(found: &Comparison) -> String {
    let mut text = format!(
        "\nOutlines agree on {:.0} % of their common area. Extent at heights, model | picture:",
        found.overlap * 100.0
    );
    let shown = |range: Option<[f32; 2]>| match range {
        Some([low, high]) => format!("{low:.3}…{high:.3}"),
        None => "nothing".to_owned(),
    };
    for span in &found.spans {
        let _ = write!(
            text,
            "\n{:.3}: {} | {}",
            span.at,
            shown(span.model),
            shown(span.reference)
        );
    }
    text
}

impl Desk {
    fn reference(&self, order: &ViewOrder) -> Told<Option<(Reference, Image)>> {
        let references = self.project()?.references();
        let Some(key) = &order.reference else {
            return match order.compare {
                true => Err("`compare` needs `reference`".to_owned()),
                false => Ok(None),
            };
        };
        let reference = references.get(key).ok_or_else(|| {
            format!(
                "there is no reference \"{key}\"; hung are {}",
                listed(references.keys())
            )
        })?;
        let image = rikka_image::read(&reference.bytes[..])
            .decode()
            .map_err(words)?;
        Ok(Some((reference.clone(), image)))
    }

    fn mode(&self, order: &ViewOrder) -> Told<Mode> {
        Ok(match order.mode {
            ModeName::Shaded => Mode::Shaded,
            ModeName::Clay => Mode::Clay,
            ModeName::Wire => Mode::Wire,
            ModeName::Parts => Mode::Parts,
            ModeName::Facing => Mode::Facing,
            ModeName::Checker => Mode::Checker,
            ModeName::Weights => {
                let name = order.bone.as_deref().ok_or("`weights` needs `bone`")?;
                let bone = Bones::of(&*self.document()?).named(name, None);
                Mode::Weights(bone.ok_or_else(|| format!("there is no bone \"{name}\""))?)
            }
        })
    }

    fn unwrapped(&self, order: &ViewOrder, name: &str) -> Told<Reply> {
        let material = ElementRef::named(name, &Owner::Body).map_err(words)?;
        let slot = order.slot.unwrap_or(TextureSlot::BaseColor);
        let side = tile_size(1, 1.0, order.width.unwrap_or(USUAL_LAYOUT).max(NARROWEST)).width;
        let picture = layout(&*self.document()?, &material, slot, side)?;
        let text = format!("The {slot:?} picture of {material} with its UV map.");
        sheet(vec![(picture, material.to_string())], 1, text)
    }

    pub(crate) fn view(&mut self, order: &ViewOrder) -> Told<Reply> {
        if let Some(material) = &order.uv {
            return self.unwrapped(order, material);
        }
        let reference = self.reference(order)?;
        let subject = Subject {
            outfit: self.outfit(order.outfit.as_ref())?,
            pose: order.pose.clone(),
            only: order.parts.clone(),
            mode: self.mode(order)?,
            ..Subject::new(self.document()?)
        };
        let staged = Staged::new(&subject)?;
        let mut sights: Vec<Sight> = order
            .from
            .iter()
            .map(|&sight| Sight {
                label: label(sight),
                turn: sight.turn(),
            })
            .collect();
        if sights.is_empty() {
            match &reference {
                Some((reference, _)) => sights.push(Sight {
                    label: "as the reference".to_owned(),
                    turn: reference.view.turn,
                }),
                None => sights.extend([Side::Front, Side::Quarter, Side::Back].map(|side| {
                    let sight = SightFrom::from(side);
                    Sight {
                        label: label(sight),
                        turn: sight.turn(),
                    }
                })),
            }
        }
        if sights.len() > MOST_VIEWS {
            return Err(format!(
                "{} views are too many; {MOST_VIEWS} fit",
                sights.len()
            ));
        }
        let (shots, columns) = shots(order, &sights, &staged, reference.as_ref())?;
        let surfaces = Arc::clone(staged.surfaces());
        let legend = staged.legend();
        let mut pictures = self.studio()?.shoot(staged, &shots)?;
        let mut text = String::new();
        for ((picture, shot), sight) in pictures.iter_mut().zip(&shots).zip(&sights) {
            let _ = write!(
                text,
                "{}{}: {:.3} m high around {}, one pixel is {:.2} mm",
                if text.is_empty() { "" } else { "\n" },
                sight.label,
                shot.height,
                place(shot.center),
                shot.scale() * 1000.0
            );
            if let Some((reference, image)) = &reference {
                if order.compare {
                    let found = compare(picture, shot, &surfaces, reference, image);
                    text.push_str(&spans(&found));
                } else {
                    let opacity = order.opacity.unwrap_or(0.5).clamp(0.0, 1.0);
                    hang(picture, shot, reference, image, opacity)?;
                }
            }
            let step = match order.grid {
                None | Some(Ruling::Shown(false)) => continue,
                Some(Ruling::Shown(true)) => None,
                Some(Ruling::Every(step)) if step > 0.0 => Some(step),
                Some(Ruling::Every(step)) => return Err(format!("`grid` is {step}")),
            };
            let step = rule(picture, shot, step)?;
            let _ = write!(text, ", lines every {step} m");
        }
        if subject.mode == Mode::Parts {
            let colors = legend
                .iter()
                .map(|(part, [r, g, b, _])| format!("{part} #{r:02x}{g:02x}{b:02x}"));
            let _ = write!(text, "\nColors: {}", listed(colors));
        }
        let labels = sights.into_iter().map(|sight| sight.label);
        sheet(pictures.into_iter().zip(labels).collect(), columns, text)
    }
}

/// Frames everything the views show at one size, and answers how many of them stand side by side.
fn shots(
    order: &ViewOrder,
    sights: &[Sight],
    staged: &Staged,
    reference: Option<&(Reference, Image)>,
) -> Told<(Vec<Shot>, u32)> {
    let width = order.width.unwrap_or(USUAL_WIDTH);
    if !(NARROWEST..=MAX_SIDE).contains(&width) {
        return Err(format!(
            "`width` is {width}; ask for {NARROWEST} to {MAX_SIDE}"
        ));
    }
    let bounds = match reference {
        Some((reference, _)) if order.at.is_none() && order.height.is_none() => {
            let view = &reference.view;
            let half = (view.turn * Vec3::new(view.width, view.height, 0.0) * 0.5).abs();
            staged.bounds().union(Bounds {
                min: view.center - half,
                max: view.center + half,
            })
        }
        _ => staged.bounds(),
    };
    let wide = sights
        .iter()
        .map(|sight| {
            let across = bounds
                .transformed(Mat4::from_quat(sight.turn.inverse()))
                .size();
            across.x / across.y.max(1e-3)
        })
        .fold(0.0, f32::max);
    let aspect = match order.height {
        Some(_) => 1.0,
        None => f64::from(wide.clamp(0.5, 1.6)),
    };
    let columns = tile_size(sights.len(), aspect, width).columns;
    let tile = tile_size(
        sights.len(),
        aspect,
        (width - GAP * (columns - 1)) / columns,
    );
    let size = PixelSize::new(tile.width, tile.height);
    let shots = sights
        .iter()
        .map(|sight| {
            let mut shot = Shot::around(bounds, sight.turn, size);
            if let Some(at) = order.at {
                shot.center = Vec3::from(at);
            }
            shot.height = order.height.unwrap_or(shot.height).max(1e-3);
            shot
        })
        .collect();
    Ok((shots, columns))
}
