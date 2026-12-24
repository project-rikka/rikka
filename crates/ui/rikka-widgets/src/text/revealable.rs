use rikka_symbols::MaterialSymbol;
use rikka_ui::{Align, IntoHandler, Length, Space, Styled, View};

use crate::blocks::flex::{Flex, row_of};
use crate::controls::button::button;
use crate::media::icon::icon;
use crate::text::text_field::TextField;

const GLYPH: f32 = 18.0;

/// A field for a secret, with a button beside it that shows or hides what is typed.
pub fn revealable<Marker>(
    field: TextField,
    revealed: bool,
    reveal: impl IntoHandler<(), (), Marker>,
) -> Flex {
    let eye = match revealed {
        true => MaterialSymbol::VISIBILITY_OFF,
        false => MaterialSymbol::VISIBILITY,
    };
    row_of([
        field.secret(!revealed).grow(1.0).build(),
        button(icon(eye).extent(Length::px(GLYPH)))
            .icon_only()
            .ghost()
            .on_press(reveal)
            .build(),
    ])
    .gap(Space::TIGHT)
    .align_items(Align::Center)
    .fill_width()
}
