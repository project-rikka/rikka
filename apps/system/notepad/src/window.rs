use std::path::PathBuf;

use rikka_app::prelude::*;

use crate::note::Note;
use crate::notepad::Notepad;
use crate::{caption, view};

const SIZE: (f32, f32) = (860.0, 600.0);
const SMALLEST: (f32, f32) = (420.0, 280.0);

pub(crate) fn opening(paths: Vec<PathBuf>) -> Window<Notepad> {
    described(Window::new(
        move |sender: Sender<Notepad>| Notepad::opening(sender, paths),
        view::view,
    ))
}

pub(crate) fn blank() -> Window<Notepad> {
    opening(Vec::new())
}

pub(crate) fn holding(note: Note) -> Window<Notepad> {
    described(Window::new(
        move |sender: Sender<Notepad>| Notepad::holding(sender, note),
        view::view,
    ))
}

fn described(window: Window<Notepad>) -> Window<Notepad> {
    window
        .title_from(Notepad::window_title)
        .size(SIZE.0, SIZE.1)
        .min_size(SMALLEST.0, SMALLEST.1)
        .caption(caption::bar)
        .on_start(Notepad::start)
        .on_open(Notepad::opened_with)
        .on_close_request(Notepad::ask_to_close_window)
}
