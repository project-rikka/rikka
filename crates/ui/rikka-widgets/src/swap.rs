use std::hash::Hash;

use rikka_ui::{PaintCtx, motion};

const ARRIVING: &str = "swap.arriving";
const LEAVING: &str = "swap.leaving";

#[derive(Debug)]
#[doc(hidden)]
pub struct Swap<T> {
    shown: Option<T>,
    leaving: Option<T>,
    arrived: f32,
    left: f32,
}

impl<T> Default for Swap<T> {
    fn default() -> Self {
        Self {
            shown: None,
            leaving: None,
            arrived: 1.0,
            left: 0.0,
        }
    }
}

impl<T: Clone + PartialEq> Swap<T> {
    pub(crate) fn advance<'s, K: Hash>(
        &'s mut self,
        ctx: &mut PaintCtx<'_>,
        key: K,
        current: &T,
    ) -> impl Iterator<Item = (&'s T, f32)> + use<'s, T, K> {
        let changed = self.shown.as_ref().map(|shown| shown != current);
        if changed.is_none() {
            self.shown = Some(current.clone());
        }
        if changed == Some(true) || self.is_swapping() {
            ctx.motion_scope(key, |ctx| {
                if changed == Some(true) {
                    self.turn(ctx, current);
                }
                self.arrived = ctx.progress(ARRIVING, true, motion::POP, motion::POP_OUT);
                if self.leaving.is_some() {
                    self.left = ctx.progress(LEAVING, false, motion::POP, motion::POP_OUT);
                    if self.left <= 0.0 {
                        self.leaving = None;
                    }
                }
            });
        }
        let left = self.left;
        let arrived = self.arrived;
        self.leaving
            .iter()
            .map(move |leaving| (leaving, left))
            .chain(self.shown.iter().map(move |shown| (shown, arrived)))
    }

    pub(crate) fn forget(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn shown(&self) -> Option<&T> {
        self.shown.as_ref()
    }

    pub(crate) fn settle(&mut self, current: &T) {
        if self.shown.as_ref() != Some(current) {
            *self = Self {
                shown: Some(current.clone()),
                ..Self::default()
            };
        }
    }

    pub(crate) fn is_swapping(&self) -> bool {
        self.leaving.is_some() || self.arrived < 1.0
    }

    fn turn(&mut self, ctx: &mut PaintCtx<'_>, current: &T) {
        let (arrive_from, leave_from) = match self.leaving.as_ref() == Some(current) {
            true => (self.left, self.arrived),
            false => (0.0, self.arrived),
        };
        self.leaving = self.shown.replace(current.clone());
        ctx.jump(ARRIVING, arrive_from);
        ctx.jump(LEAVING, leave_from);
    }
}
