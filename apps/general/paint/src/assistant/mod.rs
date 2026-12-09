mod host;

use std::sync::Arc;

use paint_assistant::{KIT, ToolHost, functions, offering};
use rikka_app::Sender;
use rikka_app::prelude::*;
use rikka_assist::ToolRegistration;

use crate::paint::Paint;
use host::WindowToolHost;

pub(crate) fn serve_relay() -> rikka_app::Result<()> {
    rikka_i18n::embedded!().build()?.install();
    if let Err(error) = KIT.relay(tr!("paint.title")) {
        tracing::error!(%error, "failed to relay Paint's tools");
        std::process::exit(1);
    }
    Ok(())
}

pub(crate) fn seat(sender: Sender<Paint>, title: String) -> Option<ToolRegistration> {
    let host: Arc<dyn ToolHost> = Arc::new(WindowToolHost::new(sender));
    let seated = offering(tr!("paint.title").as_str())
        .and_then(|offering| ToolRegistration::register(offering, title, functions(&host)?));
    seated
        .inspect_err(|error| tracing::warn!(%error, "failed to offer window tools"))
        .ok()
}
