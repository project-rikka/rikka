use std::sync::{Arc, LazyLock};

use rikka_cache::Cache;

use crate::shaped::{LineRequest, Shaped, ShapedLine};
use crate::shaping::TextShape;

const SHAPED_BUDGET: usize = 16 * 1024 * 1024;

const LINE_BUDGET: usize = 24 * 1024 * 1024;

pub(crate) const SHARDS: usize = 8;

static SHAPED_CACHE: LazyLock<Cache<u64, Arc<Shaped>>> =
    LazyLock::new(|| Cache::with_shards(SHAPED_BUDGET, SHARDS));

static LINE_CACHE: LazyLock<Cache<u64, Arc<ShapedLine>>> =
    LazyLock::new(|| Cache::with_shards(LINE_BUDGET, SHARDS));

#[must_use]
pub fn shaped(shape: TextShape<'_>) -> Arc<Shaped> {
    let key = shape.shape_digest();
    if let Some(found) = SHAPED_CACHE.get(&key).filter(|cached| cached.is(&shape)) {
        return found;
    }
    let shaped = Arc::new(Shaped::build(&shape, shape_line));
    SHAPED_CACHE.insert(key, Arc::clone(&shaped), shaped.bytes());
    shaped
}

pub(crate) fn sweep() {
    SHAPED_CACHE.sweep(|shaped| Arc::strong_count(shaped) > 1);
    LINE_CACHE.sweep(|line| Arc::strong_count(line) > 1);
}

fn shape_line(request: LineRequest<'_>) -> Arc<ShapedLine> {
    let key = request.digest();
    if let Some(found) = LINE_CACHE.get(&key).filter(|cached| cached.is(&request)) {
        return found;
    }
    let shaped = Arc::new(request.shape());
    LINE_CACHE.insert(key, Arc::clone(&shaped), shaped.bytes);
    shaped
}

const _: () = {
    const fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Shaped>();
    assert_send_sync::<crate::text_layout::TextLayout>();
    const fn assert_send<T: Send>() {}
    assert_send::<crate::glyph_raster::GlyphRaster>();
};
