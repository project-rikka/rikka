use rikka_app::prelude::*;

pub(super) fn open_outside(address: String) {
    spawn_blocking(
        move || {
            if let Err(error) = rikka_open::open_link(&address) {
                tracing::warn!(%error, "failed to open link outside");
            }
        },
        |(): ()| skip_view(),
    );
}
