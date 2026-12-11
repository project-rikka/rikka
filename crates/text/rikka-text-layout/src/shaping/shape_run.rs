use std::cell::RefCell;
use std::ops::Range;

use rikka_text_shape::{Buffer, BufferFlags};
use rikka_text_unicode::{Script, TextAnalysis};

use crate::fonts::FaceInstance;
use crate::shaping::classify::{Classifier, INVISIBLE};
use crate::shaping::columns::{GlyphColumns, ShapedGlyph, flag};
use crate::style::Features;

thread_local! {
    static BUFFER: RefCell<Buffer> = RefCell::new(Buffer::new());
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Context {
    pub(crate) before: bool,
    pub(crate) after: bool,
}

impl Context {
    pub(crate) const FULL: Self = Self {
        before: true,
        after: true,
    };
}

#[derive(Clone, Debug)]
pub(crate) struct RunRequest<'a> {
    pub(crate) text: &'a str,
    pub(crate) range: Range<usize>,
    pub(crate) analysis: Option<&'a TextAnalysis>,
    pub(crate) face: &'a FaceInstance,
    pub(crate) script: Script,
    pub(crate) rtl: bool,
    pub(crate) context: Context,
    pub(crate) features: Features,
}

pub(crate) fn shape_run(request: &RunRequest<'_>, out: &mut GlyphColumns) {
    BUFFER.with(|buffer| shape_with(request, &mut buffer.borrow_mut(), out));
}

fn shape_with(request: &RunRequest<'_>, buffer: &mut Buffer, out: &mut GlyphColumns) {
    let RunRequest {
        text,
        ref range,
        analysis,
        face,
        script,
        rtl,
        context,
        features,
    } = *request;
    buffer.clear();
    let characters = analysis.map(|analysis| analysis.within(range.clone()));
    match characters {
        Some(characters) => buffer.push_characters(characters),
        None => buffer.push_str(&text[range.clone()], range.start as u32),
    }
    if context.before {
        buffer.set_pre_context(&text[..range.start]);
    }
    if context.after {
        buffer.set_post_context(&text[range.end..]);
    }
    let mut flags = BufferFlags::empty();
    if range.start == 0 {
        flags |= BufferFlags::BEGINNING_OF_TEXT;
    }
    if range.end == text.len() {
        flags |= BufferFlags::END_OF_TEXT;
    }
    buffer.set_flags(flags);
    face.plan(script, rtl, features).shape(buffer);
    let infos = buffer.glyph_infos();
    let positions = buffer.glyph_positions();
    let first = out.len();
    let count = infos.len();
    let scale = face.units_scale;
    let extra = face.extra_advance;
    out.reserve(count);
    let mut classifier = Classifier::new(text, characters.unwrap_or_default());
    for step in 0..count {
        let at = if rtl { count - 1 - step } else { step };
        let (info, position) = (&infos[at], &positions[at]);
        let cluster = info.cluster();
        let classified = classifier.classify(cluster as usize);
        let invisible = classified & INVISIBLE != 0;
        let advance = position.x_advance as f32 * scale;
        let unsafe_to_break = if info.unsafe_to_break() {
            flag::UNSAFE_TO_BREAK
        } else {
            0
        };
        out.push(ShapedGlyph {
            id: if invisible {
                face.space_glyph
            } else {
                info.glyph().0
            },
            advance: match (invisible, advance > 0.0) {
                (true, _) => 0.0,
                (false, true) => advance + extra,
                (false, false) => advance,
            },
            x_offset: position.x_offset as f32 * scale,
            y_offset: position.y_offset as f32 * scale,
            cluster,
            cluster_end: 0,
            flags: classified & !INVISIBLE | unsafe_to_break,
        });
    }
    fill_cluster_ends(out, first, range.end as u32);
}

fn fill_cluster_ends(out: &mut GlyphColumns, first: usize, end: u32) {
    let (clusters, cluster_ends) = out.cluster_ends_mut();
    let mut cluster_end = end;
    let mut current = None;
    for index in (first..clusters.len()).rev() {
        let cluster = clusters[index];
        if current != Some(cluster) {
            if let Some(later) = current {
                cluster_end = later;
            }
            current = Some(cluster);
        }
        cluster_ends[index] = cluster_end;
    }
}
