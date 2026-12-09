mod host;

use std::sync::Arc;

use animator_assistant::{ToolHost, functions, offering};
use rikka_app::Sender;
use rikka_app::prelude::*;
use rikka_assist::ToolRegistration;

use crate::animator::Animator;
use host::WindowToolHost;

pub(crate) fn seat(sender: Sender<Animator>, title: String) -> Option<ToolRegistration> {
    let host: Arc<dyn ToolHost> = Arc::new(WindowToolHost::new(sender));
    let seat = offering(tr!("animator.title").as_str())
        .and_then(|offering| ToolRegistration::register(offering, title, functions(&host)?));
    seat.inspect_err(|error| tracing::warn!(%error, "failed to offer window tools"))
        .ok()
}
