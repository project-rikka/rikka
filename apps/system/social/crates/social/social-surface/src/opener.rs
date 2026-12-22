use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use social_kit::Opening;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    Open {
        service: &'static str,
        opening: Opening,
    },
    Follow(String),
    PlaybackChanged(&'static str),
}

#[derive(Clone, Debug)]
pub struct Opener {
    requests: UnboundedSender<Request>,
}

impl Opener {
    #[must_use]
    pub fn new() -> (Opener, UnboundedReceiver<Request>) {
        let (requests, received) = unbounded();
        (Opener { requests }, received)
    }

    pub fn open(&self, service: &'static str, opening: Opening) {
        self.send(Request::Open { service, opening });
    }

    pub fn follow(&self, url: impl Into<String>) {
        self.send(Request::Follow(url.into()));
    }

    /// Tells the window that the service's `Surface::now_playing` may answer differently.
    pub fn playback_changed(&self, service: &'static str) {
        self.send(Request::PlaybackChanged(service));
    }

    fn send(&self, request: Request) {
        if self.requests.unbounded_send(request).is_err() {
            tracing::debug!("the social window closed before a request arrived");
        }
    }
}
