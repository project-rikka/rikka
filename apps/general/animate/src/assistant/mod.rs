mod host;

use std::sync::Arc;

use animate_assistant::{ToolHost, functions, offering};
use rikka_app::Sender;
use rikka_app::prelude::*;
use rikka_assist::ToolRegistration;

use crate::animate::Animate;
use host::WindowToolHost;

pub(crate) fn seat(sender: Sender<Animate>, title: String) -> Option<ToolRegistration> {
    let host: Arc<dyn ToolHost> = Arc::new(WindowToolHost::new(sender));
    let seat = offering(tr!("animate.title").as_str()).and_then(|offering| {
        Ok(ToolRegistration::register(
            offering,
            title,
            functions(&host)?,
        )?)
    });
    seat.inspect_err(|error| tracing::warn!(%error, "failed to offer window tools"))
        .ok()
}
