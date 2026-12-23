use std::sync::{Arc, LazyLock};

use rikka_cache::Cache;

use crate::front;
use crate::shapes::{self, SHARDS, shaped};
use crate::shaping::{LayoutRequest, TextShape};
use crate::text_layout::TextLayout;

const CACHE_BUDGET: usize = 24 * 1024 * 1024;

const MAX_LAYOUTS_PER_KEY: usize = 6;

const GOLDEN_GAMMA: u64 = 0x9e37_79b9_7f4a_7c15;

type Layouts = Vec<Arc<TextLayout>>;

static LAYOUT_CACHE: LazyLock<Cache<u64, Layouts>> =
    LazyLock::new(|| Cache::with_shards(CACHE_BUDGET, SHARDS));

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reuse {
    Compatible,
    Nearest,
}

#[must_use]
pub fn layout(shape: TextShape<'_>, width: Option<f32>) -> Arc<TextLayout> {
    layout_with(shape, width, Reuse::Compatible)
}

#[must_use]
pub fn layout_approx(shape: TextShape<'_>, width: Option<f32>) -> Arc<TextLayout> {
    layout_with(shape, width, Reuse::Nearest)
}

#[must_use]
pub fn recent_layout(shape: TextShape<'_>, width: Option<f32>) -> Option<Arc<TextLayout>> {
    let (key, request) = layout_key(&shape, width);
    recall(front_key(key, width), &shape, &request)
}

/// Drops the layouts, shapes and font instances that nothing asked for since the sweep before the
/// last one and that nothing else holds.
///
/// A host calls this now and then, so the caches keep what it shows and not all it ever showed.
pub fn sweep() {
    LAYOUT_CACHE.sweep(|widths| widths.iter().any(|layout| Arc::strong_count(layout) > 1));
    front::expire();
    shapes::sweep();
    rikka_text_layout::sweep();
}

fn layout_key(shape: &TextShape<'_>, width: Option<f32>) -> (u64, LayoutRequest) {
    let request = shape.layout_request(width);
    (request.digest(shape.shape_digest()), request)
}

fn matching<'a>(
    widths: &'a Layouts,
    shape: &'a TextShape<'_>,
    request: &'a LayoutRequest,
) -> impl Iterator<Item = &'a Arc<TextLayout>> {
    widths
        .iter()
        .filter(move |layout| layout.request().is_compatible(request) && layout.shaped().is(shape))
}

fn recall(
    front_key: u64,
    shape: &TextShape<'_>,
    request: &LayoutRequest,
) -> Option<Arc<TextLayout>> {
    front::recall(front_key, |layout| {
        layout.request().is_compatible(request)
            && layout.serves(request.width, false)
            && layout.shaped().is(shape)
    })
}

fn lookup(
    key: u64,
    shape: &TextShape<'_>,
    request: &LayoutRequest,
    reuse: Reuse,
) -> Option<Arc<TextLayout>> {
    let width = request.width;
    let front_key = front_key(key, width);
    if let Some(found) = recall(front_key, shape, request) {
        return Some(found);
    }
    let bits = width.map(f32::to_bits);
    let found = LAYOUT_CACHE
        .get_with(&key, |widths| {
            let exact = || {
                matching(widths, shape, request)
                    .find(|layout| layout.width().map(f32::to_bits) == bits)
            };
            let compatible =
                || matching(widths, shape, request).find(|layout| layout.serves(width, false));
            let near = || {
                matching(widths, shape, request)
                    .filter(|layout| layout.serves(width, true))
                    .min_by(|one, other| {
                        let gap = |layout: &Arc<TextLayout>| {
                            (layout.width().unwrap_or(f32::INFINITY)
                                - width.unwrap_or(f32::INFINITY))
                            .abs()
                        };
                        gap(one).total_cmp(&gap(other))
                    })
            };
            match reuse {
                Reuse::Compatible => exact().or_else(compatible),
                Reuse::Nearest => exact().or_else(compatible).or_else(near),
            }
            .cloned()
        })
        .flatten()?;
    if found.serves(width, false) {
        front::keep(front_key, &found);
    }
    Some(found)
}

fn front_key(key: u64, width: Option<f32>) -> u64 {
    let width = width.map_or(u64::MAX, |width| u64::from(width.to_bits()));
    key ^ width.wrapping_mul(GOLDEN_GAMMA)
}

fn store(key: u64, shape: &TextShape<'_>, layout: &Arc<TextLayout>) {
    let bits = layout.width().map(f32::to_bits);
    LAYOUT_CACHE.replace_with(key, |cached| {
        let mut widths: Layouts = Vec::with_capacity(MAX_LAYOUTS_PER_KEY);
        widths.push(Arc::clone(layout));
        if let Some(cached) = cached {
            widths.extend(
                matching(cached, shape, layout.request())
                    .filter(|kept| kept.width().map(f32::to_bits) != bits)
                    .take(MAX_LAYOUTS_PER_KEY - 1)
                    .cloned(),
            );
        }
        let bytes = widths.iter().map(|layout| layout.bytes()).sum();
        (widths, bytes)
    });
    front::keep(front_key(key, layout.width()), layout);
}

fn layout_with(shape: TextShape<'_>, width: Option<f32>, reuse: Reuse) -> Arc<TextLayout> {
    let (key, request) = layout_key(&shape, width);
    if let Some(found) = lookup(key, &shape, &request, reuse) {
        return found;
    }
    let layout = Arc::new(TextLayout::new(shaped(shape), request));
    store(key, &shape, &layout);
    layout
}
