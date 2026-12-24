use std::sync::Arc;

use modeler_assistant::{KIT, Order, ToolHost, ToolResponse, functions};
use modeler_workshop::{Author, Workshop};
use rikka_app::Sender;
use rikka_app::prelude::*;
use rikka_assist::{ToolRegistration, Unanswered};

use crate::modeler::Modeler;

pub(crate) fn serve_launch() -> rikka_app::Result<()> {
    rikka_i18n::embedded!().build()?.install();
    if let Err(error) = KIT.serve_launch(tr!("modeler.title")) {
        tracing::error!(%error, "failed to serve Modeler's tools");
        std::process::exit(1);
    }
    Ok(())
}

struct WorkshopHost {
    workshop: Workshop,
}

impl ToolHost for WorkshopHost {
    fn handle(&self, order: Order) -> ToolResponse {
        let asked = rikka_assist::ask(
            |answer| {
                self.workshop.order(Author::Agent, order, move |reply| {
                    let _ = answer.send(reply);
                });
                Ok::<(), Unanswered>(())
            },
            None,
        );
        Box::pin(async move { asked.await.map_err(|unanswered| unanswered.to_string())? })
    }
}

pub(crate) fn seat(sender: Sender<Modeler>, workshop: Workshop) -> Option<ToolRegistration> {
    let host: Arc<dyn ToolHost> = Arc::new(WorkshopHost { workshop });
    let title = tr!("modeler.title");
    let seat = KIT.seat(title.as_str(), title.as_str(), functions(&host))?;
    Some(seat.with_documents(move |answer| {
        sender.send(move |modeler: &mut Modeler| {
            let _ = answer.send(modeler.documents());
            skip_view();
        })
    }))
}
