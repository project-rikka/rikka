use std::sync::Arc;
use std::time::Duration;

use paint_assistant::{KIT, Order, ToolHost, ToolResponse, functions};
use rikka_app::Sender;
use rikka_app::prelude::*;
use rikka_assist::{ToolRegistration, Unanswered};
use rikka_tool::Progress;

use crate::paint::{Answer, Paint};

const REPLY_TIMEOUT: Duration = Duration::from_secs(180);

pub(crate) fn serve_launch() -> rikka_app::Result<()> {
    rikka_i18n::embedded!().build()?.install();
    if let Err(error) = KIT.serve_launch(tr!("paint.title")) {
        tracing::error!(%error, "failed to serve Paint's tools");
        std::process::exit(1);
    }
    Ok(())
}

pub(crate) fn seat(sender: Sender<Paint>, title: String) -> Option<ToolRegistration> {
    let host: Arc<dyn ToolHost> = Arc::new(WindowToolHost {
        sender: sender.clone(),
    });
    let seat = KIT.seat(tr!("paint.title").as_str(), title, functions(&host))?;
    Some(seat.with_documents(move |answer| {
        sender.send(move |paint: &mut Paint| {
            let _ = answer.send(paint.documents());
            skip_view();
        })
    }))
}

struct WindowToolHost {
    sender: Sender<Paint>,
}

impl ToolHost for WindowToolHost {
    fn handle(&self, order: Order) -> ToolResponse {
        let asked = rikka_assist::ask(
            |answer| {
                self.sender.send(move |paint: &mut Paint| {
                    paint.serve(order, Answer::new(answer, Progress::unfollowed()));
                })
            },
            Some(REPLY_TIMEOUT),
        );
        Box::pin(async move {
            asked.await.map_err(|unanswered| match unanswered {
                Unanswered::Late => {
                    "Paint did not answer in time; the document may have moved to another window"
                        .to_owned()
                }
                Unanswered::Closed | Unanswered::Dropped => unanswered.to_string(),
            })?
        })
    }
}
