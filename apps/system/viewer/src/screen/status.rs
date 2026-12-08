use rikka_app::prelude::*;
use rikka_file_admin::Admin;

use crate::viewer::Viewer;

#[derive(Debug)]
pub(crate) struct StatusView {
    symbol: MaterialSymbol,
    message: Label,
    elevates: bool,
}

impl StatusView {
    pub(crate) fn unsupported() -> Self {
        Self {
            symbol: MaterialSymbol::BROKEN_IMAGE,
            message: tr!("viewer.status.unsupported"),
            elevates: false,
        }
    }

    pub(crate) fn cannot_read(error: &std::io::Error) -> Self {
        if Admin::can_lift(error) {
            return Self {
                symbol: MaterialSymbol::LOCK,
                message: tr!("viewer.status.denied"),
                elevates: true,
            };
        }
        Self {
            symbol: MaterialSymbol::ERROR,
            message: unreadable(error),
            elevates: false,
        }
    }

    pub(crate) fn text_only() -> Self {
        Self {
            symbol: MaterialSymbol::SHIELD_PERSON,
            message: tr!("viewer.status.admin-text-only"),
            elevates: false,
        }
    }

    pub(crate) fn empty() -> Self {
        Self {
            symbol: MaterialSymbol::VISIBILITY,
            message: tr!("viewer.status.empty"),
            elevates: false,
        }
    }

    pub(crate) fn stage(&self) -> Element {
        let page = status_page(self.symbol, self.message.clone());
        let page = match self.elevates {
            true => page.action(
                button(text(tr!("viewer.status.open-as-admin")))
                    .primary()
                    .on_press(Viewer::open_as_admin),
            ),
            false => page,
        };
        motion::swap(self.message.to_string(), page.grow(1.0))
    }
}

pub(crate) fn unreadable(error: &dyn std::error::Error) -> Label {
    let mut reason = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        reason = format!("{reason}: {cause}");
        source = cause.source();
    }
    tr!("viewer.status.unreadable", reason = reason.as_str())
}

pub(crate) fn too_large(width: u32, height: u32) -> Label {
    tr!("viewer.status.too_large", width = width, height = height)
}
