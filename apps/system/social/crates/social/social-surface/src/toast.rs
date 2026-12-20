use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use rikka_symbols::MaterialSymbol;
use rikka_types::Color;
use rikka_ui::text::Label;
use rikka_ui::{Element, IntoHandler, Styled, Tracked, View, after_keyed};
use rikka_widgets::banner;

const LIFETIME: Duration = Duration::from_secs(4);

static SERIALS: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Toast {
    message: String,
    serial: u64,
}

impl Toast {
    fn new(message: String) -> Self {
        Self {
            message,
            serial: SERIALS.fetch_add(1, Ordering::Relaxed),
        }
    }

    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }
}

pub fn show<Hub: 'static>(
    hub: &mut Hub,
    key: &'static str,
    message: impl Into<String>,
    slot: fn(&mut Hub) -> &mut Tracked<Option<Toast>>,
) {
    let toast = Toast::new(message.into());
    let serial = toast.serial;
    slot(hub).set(Some(toast));
    after_keyed(key, LIFETIME, move |hub: &mut Hub| {
        let slot = slot(hub);
        if slot.as_ref().is_some_and(|toast| toast.serial == serial) {
            slot.set(None);
        }
    });
}

#[must_use]
pub fn view<Marker>(
    toast: Option<&Toast>,
    tint: Color,
    dismiss: impl Into<Label>,
    on_dismiss: impl IntoHandler<(), (), Marker>,
) -> Option<Element> {
    toast.map(|toast| {
        banner(toast.message.clone())
            .symbol(MaterialSymbol::INFO)
            .tint(tint)
            .on_dismiss(dismiss, on_dismiss)
            .fill_width()
            .any()
    })
}
