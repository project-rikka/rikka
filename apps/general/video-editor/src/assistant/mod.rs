use std::sync::Arc;
use std::time::Duration;

use rikka_app::Sender;
use rikka_app::prelude::*;
use rikka_assist::ToolRegistration;
use rikka_tool::Progress;
use video_editor_assistant::{KIT, Order, Source, ToolHost, ToolResponse, functions};

use crate::editor::{Answer, VideoEditor};

const READING: Duration = Duration::from_secs(180);
const RENDERING: Duration = Duration::from_secs(600);
const ANALYSING: Duration = Duration::from_secs(3600);
const EXPORTING: Duration = Duration::from_secs(6 * 3600);

pub(crate) fn serve_launch() -> rikka_app::Result<()> {
    rikka_i18n::embedded!().build()?.install();
    if let Err(error) = KIT.serve_launch(tr!("video-editor.title")) {
        tracing::error!(%error, "failed to serve Video Editor's tools");
        std::process::exit(1);
    }
    Ok(())
}

pub(crate) fn seat(sender: Sender<VideoEditor>, title: String) -> Option<ToolRegistration> {
    let host: Arc<dyn ToolHost> = Arc::new(WindowToolHost {
        sender: sender.clone(),
    });
    let seat = KIT.seat(tr!("video-editor.title").as_str(), title, functions(&host))?;
    Some(seat.with_documents(move |answer| {
        sender.send(move |editor: &mut VideoEditor| {
            let _ = answer.send(editor.documents());
            skip_view();
        })
    }))
}

struct WindowToolHost {
    sender: Sender<VideoEditor>,
}

fn patience(order: &Order) -> Duration {
    match order {
        Order::Export(_) => EXPORTING,
        Order::Shots(_) | Order::Edit(_) => ANALYSING,
        Order::Listen(listening) => match listening.source {
            Source::Program => RENDERING,
            Source::Media(_) => ANALYSING,
        },
        Order::View(_) | Order::Media(_) | Order::Open(_) => RENDERING,
        Order::Project(_)
        | Order::Show(_)
        | Order::Fonts(_)
        | Order::Subtitles(_)
        | Order::History(_)
        | Order::Save(_)
        | Order::New(_) => READING,
    }
}

impl ToolHost for WindowToolHost {
    fn handle(&self, order: Order, progress: Progress) -> ToolResponse {
        let patience = patience(&order);
        let asked = rikka_assist::ask(
            |answer| {
                self.sender.send(move |editor: &mut VideoEditor| {
                    editor.serve(order, Answer::new(answer, progress));
                })
            },
            Some(patience),
        );
        Box::pin(async move { asked.await.map_err(|unanswered| unanswered.to_string())? })
    }
}
