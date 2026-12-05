use std::hash::Hash;

use rikka_app::prelude::*;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Load<T> {
    #[default]
    Loading,
    Ready(T),
    Failed(String),
}

impl<T> Load<T> {
    pub(crate) fn ready(&self) -> Option<&T> {
        match self {
            Load::Ready(value) => Some(value),
            Load::Loading | Load::Failed(_) => None,
        }
    }

    pub(crate) fn ready_mut(&mut self) -> Option<&mut T> {
        match self {
            Load::Ready(value) => Some(value),
            Load::Loading | Load::Failed(_) => None,
        }
    }

    pub(crate) fn from_result(result: Result<T, String>) -> Load<T> {
        match result {
            Ok(value) => Load::Ready(value),
            Err(error) => Load::Failed(error),
        }
    }
}

pub(crate) fn loading<T, V: View>(load: &Load<T>, ready: impl FnOnce(&T) -> V) -> Element {
    loading_with(load, |value| ((), ready(value)))
}

pub(crate) fn loading_with<T, K: Hash, V: View>(
    load: &Load<T>,
    ready: impl FnOnce(&T) -> (K, V),
) -> Element {
    match load {
        Load::Loading => motion::swap(
            "loading",
            container(spinner().extent(Length::px(24.0)))
                .center()
                .padding(Inset::all(Space::WIDE))
                .fill_width(),
        ),
        Load::Failed(error) => motion::swap(
            ("failed", error.clone()),
            status_page(MaterialSymbol::ERROR, error.clone())
                .tint(palette().danger)
                .compact()
                .fill_width(),
        ),
        Load::Ready(value) => {
            let (key, view) = ready(value);
            motion::swap(("ready", key), view)
        }
    }
}
