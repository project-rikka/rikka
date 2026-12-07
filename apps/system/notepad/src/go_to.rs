use rikka_app::prelude::*;
use rikka_widgets::column;

use crate::notepad::Notepad;

const WIDTH: f32 = 360.0;
const PADDING: f32 = 20.0;

pub(crate) struct GoTo {
    field: TextDocument,
}

impl GoTo {
    pub(crate) fn new(line: usize) -> GoTo {
        let field = TextDocument::new(line.to_string());
        field.select_all();
        GoTo { field }
    }

    pub(crate) fn line(&self, count: usize) -> Option<usize> {
        let line = self.field.text().trim().parse::<usize>().ok()?;
        (1..=count).contains(&line).then(|| line - 1)
    }
}

pub(crate) fn sheet(go_to: &GoTo, count: usize) -> Sheet {
    let typed = !go_to.field.text().trim().is_empty();
    let valid = go_to.line(count).is_some();
    let content = column! {
        text(tr!("notepad.go-to.title")).label().semibold();
        text_field(&go_to.field)
            .placeholder(tr!("notepad.go-to.range", last = count))
            .error(typed && !valid)
            .autofocus(true)
            .on_submit(Notepad::go_to)
            .fill_width();
        row! {
            spacer().grow(1.0);
            button(text(tr!("notepad.go-to.cancel")))
                .ghost()
                .on_press(Notepad::dismiss_go_to);
            button(text(tr!("notepad.go-to.accept")))
                .primary()
                .enabled(valid)
                .on_press(Notepad::go_to);
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width();
    }
    .gap(Space::ROOMY)
    .padding(PADDING)
    .fill_width();
    rikka_widgets::sheet(content)
        .width(WIDTH)
        .on_dismiss(Notepad::dismiss_go_to)
}
