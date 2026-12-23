use rikka_types::Size;

use crate::display::View;
use crate::downloads::Download;
use crate::extensions::{Extension, ExtensionAction};
use crate::process::supervise::Exit;
use crate::session::{NewSessionRequest, Session};

#[derive(Debug)]
#[non_exhaustive]
pub enum RuntimeEvent {
    Started,
    Exited(Exit),
    Session(NewSessionRequest),
    Window(EngineWindow),
    Download(Download),
    DownloadRemoved(String),
    Extensions(Vec<Extension>),
    ExtensionActions {
        session: Session,
        actions: Vec<ExtensionAction>,
    },
}

#[derive(Debug, PartialEq)]
pub struct EngineWindow {
    pub size: Size,
    pub extension: Option<String>,
    pub beside: Option<Session>,
    pub(crate) view: OwnedView,
}

#[derive(Debug, PartialEq)]
pub(crate) struct OwnedView(View);

impl EngineWindow {
    pub(crate) fn new(view: View, size: Size) -> EngineWindow {
        EngineWindow {
            size,
            extension: None,
            beside: None,
            view: OwnedView(view),
        }
    }

    pub(crate) fn view(&self) -> &View {
        &self.view.0
    }

    pub fn on_close(&self, closed: impl FnOnce() + Send + 'static) {
        self.view.0.shared().on_close(closed);
    }
}

impl Drop for OwnedView {
    fn drop(&mut self) {
        self.0.close();
    }
}
