use rikka_compositor_reactor::Reactor;
use rikka_screensaver::ScreenSaver;

use crate::context::switcher_ctx;
use crate::session::SessionKind;
use crate::state::Compositor;

#[derive(Debug, Default)]
pub(crate) struct KeptAwake {
    held: bool,
    service: Option<ScreenSaver>,
}

enum News {
    Serving(ScreenSaver),
    Held(bool),
}

impl KeptAwake {
    pub(crate) fn start(reactor: &Reactor<Compositor>, standing: &SessionKind) -> KeptAwake {
        let Some(bus) = standing.bus() else {
            return KeptAwake::default();
        };
        let news = match reactor.mailbox(|compositor: &mut Compositor, news: News| match news {
            News::Serving(service) => compositor.session.kept_awake.service = Some(service),
            News::Held(held) => {
                compositor.session.kept_awake.held = held;
                switcher_ctx!(compositor).judge_idle_inhibitors();
            }
        }) {
            Ok(news) => news,
            Err(error) => {
                tracing::warn!("cannot hear screen saver inhibitions: {error}");
                return KeptAwake::default();
            }
        };
        let spawned = std::thread::Builder::new()
            .name("rikka-screensaver".to_owned())
            .spawn(move || {
                let held = news.clone();
                let started = ScreenSaver::start(&bus, move |inhibited| {
                    if held.send(News::Held(inhibited)).is_err() {
                        tracing::debug!("the compositor stopped before an inhibition changed");
                    }
                });
                match started {
                    Ok(service) => {
                        if news.send(News::Serving(service)).is_err() {
                            tracing::debug!(
                                "the compositor stopped before the screen saver started"
                            );
                        }
                    }
                    Err(error) => tracing::warn!("not serving the screen saver interface: {error}"),
                }
            });
        if let Err(error) = spawned {
            tracing::warn!("cannot start the screen saver interface: {error}");
        }
        KeptAwake::default()
    }

    pub(crate) fn held(&self) -> bool {
        self.held
    }
}
