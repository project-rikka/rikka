use std::sync::Arc;

use proton_vaults::Logo;
use rikka_app::prelude::*;

use crate::pane;

const PICTURED: &str = "pictured";
const LOGO_INSET: f32 = 6.0;

pub(crate) fn emblem(name: &str, tint: Color, logo: Option<&Logo>) -> Container {
    container(column_of(vec![
        avatar(name.to_owned())
            .tint(tint)
            .extent(pane::AVATAR)
            .position(0.0, 0.0)
            .build(),
        Element::new(Pictured {
            logo: logo.cloned(),
        })
        .size(pane::AVATAR, pane::AVATAR)
        .position(0.0, 0.0),
    ]))
    .size(pane::AVATAR, pane::AVATAR)
}

struct Pictured {
    logo: Option<Logo>,
}

impl Widget for Pictured {
    type State = ();

    fn paint(&self, _held: &mut (), ctx: &mut PaintCtx<'_>) {
        let shown = ctx.presence(
            PICTURED,
            self.logo.is_some(),
            motion::ARRIVAL,
            motion::ARRIVAL,
        );
        let Some(logo) = &self.logo else {
            return;
        };
        let disc = ctx.bounds();
        ctx.with_opacity(shown, |ctx| {
            ctx.draw_circle(disc.center(), disc.width(), Color::WHITE);
            ctx.draw_image(
                ImageFit::Contain.place(disc.inflate(-LOGO_INSET), logo.size()),
                ImageSource::Bytes(Arc::clone(&logo.bytes)),
            );
        });
    }

    fn same(&self, other: &Self) -> bool {
        match (&self.logo, &other.logo) {
            (Some(logo), Some(other)) => logo.is_same(other),
            (None, None) => true,
            _ => false,
        }
    }
}
