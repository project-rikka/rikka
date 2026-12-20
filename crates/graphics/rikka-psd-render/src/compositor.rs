use std::ops::Range;

use rikka_psd::{
    BlendMode, Depth, Document, Effects, Encoded, Layer, Node, NodePath, Rect, Result, RgbaImage,
};

use crate::raster::Raster;
use crate::render::{Backdrop, Renderer};

/// Renders a document again after edits, drawing only what changed since the last render.
///
/// An unchanged document gives the last result; a change to one layer's pixels redraws from that
/// layer up over a kept [`Backdrop`]; and when every node draws pixel by pixel (no layer effects,
/// vector masks or strokes, fill layers, feathered masks or Dissolve), only the rows the change
/// crosses are drawn again. Any other change renders everything. The result always equals
/// [`Renderer::render`] bit for bit.
#[derive(Default)]
pub struct Compositor {
    last: Option<Last>,
}

struct Last {
    document: Document,
    raster: Raster,
    local: bool,
    backdrop: Option<Backdrop>,
}

enum Change {
    Unchanged,
    Pixels { layer: NodePath, rows: Range<i32> },
    Other,
}

impl Compositor {
    #[must_use]
    pub fn new() -> Compositor {
        Compositor::default()
    }

    pub fn render(&mut self, document: &Document) -> Result<&Raster> {
        let renderer = Renderer::new(document);
        let change = self
            .last
            .as_ref()
            .map_or(Change::Other, |last| changed(&last.document, document));
        let next = match (change, self.last.take()) {
            (Change::Unchanged, Some(last)) => last,
            (Change::Pixels { layer, rows }, Some(last)) => {
                let backdrop = match last.backdrop.filter(|kept| *kept.layer() == layer) {
                    Some(kept) => kept,
                    None => renderer.backdrop(&layer)?,
                };
                let raster = match last.local {
                    true => {
                        let mut raster = last.raster;
                        let band = Rect::new(0, rows.start, document.width as i32, rows.end);
                        if !band.is_empty() {
                            raster.copy_from(&renderer.render_band_over(&backdrop, band)?);
                        }
                        raster
                    }
                    false => renderer.render_over(&backdrop)?,
                };
                Last {
                    document: document.clone(),
                    raster,
                    local: last.local,
                    backdrop: Some(backdrop),
                }
            }
            _ => Last {
                document: document.clone(),
                raster: renderer.render()?,
                local: draws_locally(&document.layers),
                backdrop: None,
            },
        };
        Ok(&self.last.insert(next).raster)
    }

    /// [`Compositor::render`] converted like [`crate::render_rgba`].
    pub fn render_rgba(&mut self, document: &Document) -> Result<RgbaImage> {
        let raster = self.render(document)?;
        Ok(Renderer::new(document).to_rgba(raster))
    }
}

impl std::fmt::Debug for Compositor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Compositor")
            .field("rendered", &self.last.is_some())
            .finish_non_exhaustive()
    }
}

fn changed(before: &Document, now: &Document) -> Change {
    let same_frame = before.width == now.width
        && before.height == now.height
        && before.depth == now.depth
        && before.color_mode == now.color_mode
        && before.color_mode_data == now.color_mode_data
        && before.merged_alpha == now.merged_alpha
        && before.global_mask == now.global_mask
        && before.info == now.info
        && before.resources == now.resources;
    if !same_frame {
        return Change::Other;
    }
    if before.layers.is_empty() || now.layers.is_empty() {
        return match before.layers == now.layers && before.composite == now.composite {
            true => Change::Unchanged,
            false => Change::Other,
        };
    }
    let mut found = None;
    if !compare(&before.layers, &now.layers, None, now.depth, &mut found) {
        return Change::Other;
    }
    match found {
        None => Change::Unchanged,
        Some((layer, rows)) => {
            let height = now.height as i32;
            Change::Pixels {
                layer,
                rows: rows.start.clamp(0, height)..rows.end.clamp(0, height),
            }
        }
    }
}

fn compare(
    before: &[Node],
    now: &[Node],
    parent: Option<&NodePath>,
    depth: Depth,
    found: &mut Option<(NodePath, Range<i32>)>,
) -> bool {
    if before.len() != now.len() {
        return false;
    }
    for (index, (one, other)) in before.iter().zip(now).enumerate() {
        let path = parent.map_or_else(|| NodePath::root(index), |parent| parent.child(index));
        match (one, other) {
            (Node::Group(one), Node::Group(other)) => {
                if one.layer != other.layer
                    || one.end != other.end
                    || !compare(&one.children, &other.children, Some(&path), depth, found)
                {
                    return false;
                }
            }
            (Node::Layer(one), Node::Layer(other)) => {
                if one == other {
                    continue;
                }
                if found.is_some() {
                    return false;
                }
                let Some(rows) = changed_rows(one, other, depth) else {
                    return false;
                };
                *found = Some((path, rows));
            }
            _ => return false,
        }
    }
    true
}

fn changed_rows(before: &Layer, now: &Layer, depth: Depth) -> Option<Range<i32>> {
    let pixels_only = before.legacy_name == now.legacy_name
        && before.blend_mode == now.blend_mode
        && before.opacity == now.opacity
        && before.clipping == now.clipping
        && before.flags == now.flags
        && before.mask == now.mask
        && before.blending_ranges == now.blending_ranges
        && before.info == now.info;
    if !pixels_only {
        return None;
    }
    let same_channels = before.channels.len() == now.channels.len()
        && before
            .channels
            .iter()
            .zip(&now.channels)
            .all(|(one, other)| one.id == other.id);
    if before.bounds != now.bounds || !same_channels {
        let spanned = before.bounds.union(&now.bounds);
        return Some(spanned.top..spanned.bottom);
    }
    let mut rows: Option<Range<i32>> = None;
    for (one, other) in before.channels.iter().zip(&now.channels) {
        let bounds = now.channel_bounds(one.id);
        let Some(local) = differing_rows(&one.data, &other.data, bounds, depth) else {
            continue;
        };
        let spanned = bounds.top + local.start as i32..bounds.top + local.end as i32;
        rows = Some(match rows {
            Some(known) => known.start.min(spanned.start)..known.end.max(spanned.end),
            None => spanned,
        });
    }
    Some(rows.unwrap_or(0..0))
}

fn differing_rows(
    before: &Encoded,
    now: &Encoded,
    bounds: Rect,
    depth: Depth,
) -> Option<Range<u32>> {
    if before == now {
        return None;
    }
    let height = bounds.height();
    let every = Some(0..height);
    let rows: Vec<bool> = match (before, now) {
        (
            Encoded::Rle {
                rows: one,
                packed: first,
            },
            Encoded::Rle {
                rows: other,
                packed: second,
            },
        ) if one.len() >= height as usize && other.len() >= height as usize => {
            let starts = |counts: &[u32], packed: &[u8]| {
                let mut offset = 0usize;
                let mut starts = Vec::with_capacity(height as usize + 1);
                starts.push(0);
                for &count in &counts[..height as usize] {
                    offset = (offset + count as usize).min(packed.len());
                    starts.push(offset);
                }
                starts
            };
            let (one, other) = (starts(one, first), starts(other, second));
            (0..height as usize)
                .map(|y| first[one[y]..one[y + 1]] != second[other[y]..other[y + 1]])
                .collect()
        }
        (Encoded::Raw(first), Encoded::Raw(second)) => {
            let row_bytes = depth.row_bytes(bounds.width()).max(1);
            (0..height as usize)
                .map(|y| raw_row(first, y, row_bytes) != raw_row(second, y, row_bytes))
                .collect()
        }
        _ => return every,
    };
    let first = rows.iter().position(|differs| *differs)?;
    let last = rows.iter().rposition(|differs| *differs).unwrap_or(first);
    Some(first as u32..last as u32 + 1)
}

fn raw_row(data: &[u8], y: usize, row_bytes: usize) -> &[u8] {
    let start = (y * row_bytes).min(data.len());
    &data[start..((y + 1) * row_bytes).min(data.len())]
}

fn draws_locally(nodes: &[Node]) -> bool {
    nodes.iter().all(|node| match node {
        Node::Group(group) => {
            group.blend_mode() != BlendMode::Dissolve
                && layer_draws_locally(&group.layer)
                && draws_locally(&group.children)
        }
        Node::Layer(layer) => layer_draws_locally(layer),
    })
}

fn layer_draws_locally(layer: &Layer) -> bool {
    let feathered = layer.mask.is_some_and(|mask| {
        let parameters = &mask.parameters;
        parameters.user_feather.is_some_and(|feather| feather > 0.0)
            || parameters
                .vector_feather
                .is_some_and(|feather| feather > 0.0)
    });
    layer.blend_mode != BlendMode::Dissolve
        && !feathered
        && layer
            .effects()
            .is_none_or(|effects| !Effects::has_visible(&effects))
        && layer.vector_mask().is_none()
        && layer.vector_stroke().is_none()
        && layer.fill().is_none()
}
