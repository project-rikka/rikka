use std::sync::Arc;

use animator_assistant::{KIT, ToolError, ToolHost, ToolRequest, ToolResponse, functions};
use rikka_app::Sender;
use rikka_app::prelude::*;
use rikka_assist::ToolRegistration;
use rikka_tool::Progress;

use crate::animator::{Animator, Answer};

pub(crate) fn serve_relay() -> rikka_app::Result<()> {
    rikka_i18n::embedded!().build()?.install();
    if let Err(error) = KIT.relay(tr!("animator.title")) {
        tracing::error!(%error, "failed to relay Animator's tools");
        std::process::exit(1);
    }
    Ok(())
}

pub(crate) fn seat(sender: Sender<Animator>, title: String) -> Option<ToolRegistration> {
    let host: Arc<dyn ToolHost> = Arc::new(WindowToolHost { sender });
    KIT.seat(tr!("animator.title").as_str(), title, functions(&host))
}

struct WindowToolHost {
    sender: Sender<Animator>,
}

impl ToolHost for WindowToolHost {
    fn handle(&self, request: ToolRequest, progress: Progress) -> ToolResponse {
        let asked = rikka_assist::ask(
            |answer| {
                self.sender.send(move |animator: &mut Animator| {
                    animator.serve(request, Answer::new(answer, progress));
                })
            },
            None,
        );
        Box::pin(async move {
            asked
                .await
                .map_err(ToolError::host)?
                .map_err(ToolError::host)
        })
    }
}
