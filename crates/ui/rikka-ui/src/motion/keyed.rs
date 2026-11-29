use std::hash::Hash;

use rikka_animation::Motion;

use crate::motion::{Edge, Transition, drift, fade, fade_through, pop, shared_axis_y};
use crate::task::with_animation;
use crate::view::{Element, View};

fn keyed(key: impl Hash, view: impl View, transition: Transition) -> Element {
    view.build().keyed(key).transition(transition)
}

pub fn swap(key: impl Hash, view: impl View) -> Element {
    keyed(key, view, fade())
}

pub fn through(key: impl Hash, view: impl View) -> Element {
    keyed(key, view, fade_through())
}

pub fn roll(key: impl Hash, view: impl View) -> Element {
    keyed(key, view, shared_axis_y())
}

pub fn mark(key: impl Hash, view: impl View) -> Element {
    keyed(key, view, pop())
}

pub fn unfold(key: impl Hash, view: impl View) -> Element {
    keyed(key, view, drift(Edge::Top))
}

pub fn advance(key: impl Hash, view: impl View) -> Element {
    keyed(key, view, drift(Edge::Leading))
}

pub fn reshape() {
    with_animation(Motion::Standard, || ());
}
