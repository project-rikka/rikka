use rikka_app::Sender;
use rikka_app::prelude::*;
use rikka_web::{EngineWindow, engine_view};
use rikka_widgets::{row, split};

use crate::shell::Shell;
use crate::widgets::glyph_button;

const HEADER: f32 = 32.0;
const GLYPH: f32 = 14.0;
const SHARE: f32 = 0.7;

#[derive(State, Debug)]
struct Dialog {
    #[untracked]
    window: EngineWindow,
}

impl Dialog {
    fn new(window: EngineWindow, sender: &Sender<Dialog>) -> Dialog {
        let sender = sender.clone();
        window.on_close(move || {
            let _ = sender.send(|_: &mut Dialog| request_window(WindowRequest::Close));
        });
        Dialog { window }
    }
}

fn dialog(dialog: &Dialog) -> Element {
    engine_view(&dialog.window).fill().any()
}

#[derive(State, Debug)]
pub(crate) struct SidePanel {
    shown: Tracked<Option<EngineWindow>>,
    share: Tracked<f32>,
    opened: Tracked<u64>,
}

impl SidePanel {
    pub(crate) fn new() -> SidePanel {
        SidePanel {
            shown: Tracked::new(None),
            share: Tracked::new(SHARE),
            opened: Tracked::new(0),
        }
    }

    fn close(&mut self) {
        self.shown.set(None);
    }

    fn close_if(&mut self, opened: u64) {
        if *self.opened == opened {
            self.close();
        }
    }
}

impl Shell {
    pub(crate) fn engine_window_opened(&mut self, window: EngineWindow) {
        if window.extension.is_none() {
            let size = window.size;
            open_window(
                Window::new(
                    move |sender: Sender<Dialog>| Dialog::new(window, &sender),
                    dialog,
                )
                .title(tr!("browser.title"))
                .size(size.width, size.height),
            );
            return;
        }
        let browser = self.browser();
        let owner = window
            .beside
            .as_ref()
            .and_then(|session| browser.tab_showing(session))
            .and_then(|tab| browser.model().windows.window_of(tab))
            .and_then(|owner| browser.sender(owner));
        if let Some(owner) = owner {
            let _ = owner.send(move |shell: &mut Shell| shell.show_side_panel(window));
        }
    }

    fn show_side_panel(&mut self, window: EngineWindow) {
        *self.side_panel.opened += 1;
        let opened = *self.side_panel.opened;
        if let Some(sender) = self.browser().sender(self.id()) {
            window.on_close(move || {
                let _ = sender.send(move |shell: &mut Shell| shell.side_panel.close_if(opened));
            });
        }
        self.side_panel.shown.set(Some(window));
    }
}

pub(crate) fn beside(shell: &Shell, page: Element) -> Element {
    let panel = &shell.side_panel;
    let Some(window) = panel.shown.as_ref() else {
        return page;
    };
    let title = window
        .extension
        .as_deref()
        .and_then(|extension| shell.browser().extensions().name(extension))
        .unwrap_or_default();
    let header = row! {
        text(title).caption().muted().no_wrap().grow(1.0).min_width(0.0);
        glyph_button(MaterialSymbol::CLOSE, GLYPH)
            .on_press(|panel: &mut SidePanel| panel.close());
    }
    .align_items(Align::Center)
    .padding(Inset::xy(Space::SNUG, Space::NONE))
    .height(HEADER)
    .shrink(0.0)
    .fill_width();
    let body = column_of([
        header.any(),
        engine_view(window).grow(1.0).fill_width().any(),
    ])
    .fill()
    .any()
    .keyed(("side-panel", *panel.opened))
    .transition(fade_scale());
    split(Axis::Horizontal, *panel.share, page, body)
        .on_resize(|panel: &mut SidePanel, share: f32| panel.share.set(share))
        .fill()
        .any()
}
