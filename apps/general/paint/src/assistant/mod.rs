mod host;

use std::sync::Arc;

use paint_assistant::{ToolHost, functions, offering};
use rikka_app::Sender;
use rikka_app::prelude::*;
use rikka_assist::ToolRegistration;

use crate::paint::Paint;
use host::WindowToolHost;

pub(crate) fn seat(sender: Sender<Paint>, title: String) -> Option<ToolRegistration> {
    let host: Arc<dyn ToolHost> = Arc::new(WindowToolHost::new(sender));
    let seated = offering(tr!("paint.title").as_str()).and_then(|offering| {
        Ok(ToolRegistration::register(
            offering,
            title,
            functions(&host)?,
        )?)
    });
    seated
        .inspect_err(|error| tracing::warn!(%error, "failed to offer window tools"))
        .ok()
}
