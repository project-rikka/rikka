use desk_layout::visualizer::Backing;
use rikka_theme::Corner;
use rikka_types::Size as Extent;
use rikka_ui::motion::{Wipe, wipe};
use rikka_ui::{Element, Length, Space, Styled, View, palette};
use rikka_widgets::{column, container, spacer};

use crate::widgets::Mode;
use crate::widgets::body::body;

pub(crate) const INSET: Space = Space::ROOMY;

pub(super) const INNER: Corner = Corner::Item;

const BORDER: f32 = 1.0;

#[must_use]
pub(crate) fn card(
    extent: Extent,
    mode: Mode,
    backing: Backing,
    view: impl Fn() -> Element + 'static,
) -> Element {
    let (width, height) = (Length::px(extent.width), Length::px(extent.height));
    let ground = (backing == Backing::Card).then(|| {
        container(spacer())
            .surface()
            .border(BORDER, palette().outline)
            .pane()
            .radius(Corner::Window)
            .width(width)
            .height(height)
            .position(0.0, 0.0)
            .transition(wipe(Wipe::Up))
    });
    let clip = match backing {
        Backing::Card => Corner::Window.radius(),
        Backing::Bare => 0.0,
    };
    let content = container(body(mode == Mode::Shown, view).width(width).height(height))
        .radius(clip)
        .clip_content()
        .width(width)
        .height(height)
        .position(0.0, 0.0);
    column! {
        if let Some(ground) = ground {
            ground;
        }
        content;
    }
    .width(width)
    .height(height)
    .build()
}

#[must_use]
pub(super) fn padded(content: impl View) -> Element {
    container(content).padding(INSET).fill().build()
}
