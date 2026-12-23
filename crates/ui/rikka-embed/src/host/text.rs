use std::ops::Range;

use rikka_compositor_seat::{Caret, ContentHint, ContentPurpose, seat};
use rikka_types::{Rect, TextTarget};

use crate::host::Host;

const NARROWEST_CARET: f32 = 1.0;

#[derive(Debug, Default)]
pub(super) struct Text {
    pub(super) caret: Option<Caret>,
    active: bool,
    secret: bool,
    sensitive: bool,
    session: u32,
}

impl Host {
    pub(super) fn compose_text_here(&mut self) {
        let person = self.seat;
        if !seat(self, person).host_input_method() {
            tracing::error!("embedded windows have no input method");
        }
    }

    pub(super) fn text_entered(&mut self, active: bool) {
        self.text.active = active;
        self.text.session = self.text.session.wrapping_add(1);
        self.stale = true;
    }

    pub(super) fn text_described(&mut self, hint: ContentHint, purpose: ContentPurpose) {
        self.text.secret = matches!(purpose, ContentPurpose::Password | ContentPurpose::Pin);
        self.text.sensitive = hint.contains(ContentHint::SENSITIVE_DATA);
        self.stale = true;
    }

    pub(super) fn text_target(&self) -> Option<TextTarget> {
        if !self.text.active || self.text.secret {
            return None;
        }
        let caret = self.text.caret.and_then(|caret| {
            let placed = self
                .placed
                .iter()
                .find(|placed| placed.surface == caret.surface)?;
            Some(self.fit.shown(Rect::new(
                (placed.location.x + caret.rect.loc.x) as f32,
                (placed.location.y + caret.rect.loc.y) as f32,
                (caret.rect.size.w as f32).max(NARROWEST_CARET),
                (caret.rect.size.h as f32).max(NARROWEST_CARET),
            )))
        });
        Some(TextTarget {
            caret: caret.unwrap_or(Rect::new(0.0, 0.0, NARROWEST_CARET, NARROWEST_CARET)),
            sensitive: self.text.sensitive,
            session: self.text.session,
        })
    }

    pub(super) fn preedit(&mut self, text: &str, cursor: Option<Range<usize>>) {
        let person = self.seat;
        seat(self, person).preedit(text, cursor);
    }

    pub(super) fn commit_text(&mut self, text: &str) {
        let person = self.seat;
        seat(self, person).commit_text(text);
    }
}
