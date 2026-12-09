mod host;

use std::sync::Arc;

use animator_assistant::{KIT, ToolHost, functions, offering};
use rikka_app::Sender;
use rikka_app::prelude::*;
use rikka_assist::ToolRegistration;

use crate::animator::Animator;
use host::WindowToolHost;

pub(crate) fn serve_relay() -> rikka_app::Result<()> {
    rikka_i18n::embedded!().build()?.install();
    if let Err(error) = KIT.relay(tr!("animator.title")) {
        tracing::error!(%error, "failed to relay Animator's tools");
        std::process::exit(1);
    }
    Ok(())
}

pub(crate) fn seat(sender: Sender<Animator>, title: String) -> Option<ToolRegistration> {
    let host: Arc<dyn ToolHost> = Arc::new(WindowToolHost::new(sender));
    let seat = offering(tr!("animator.title").as_str())
        .and_then(|offering| ToolRegistration::register(offering, title, functions(&host)?));
    seat.inspect_err(|error| tracing::warn!(%error, "failed to offer window tools"))
        .ok()
}
