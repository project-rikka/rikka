use crate::runtime::requests::RequestId;
use crate::session::dialogs::{Dialog, SignIn};
use crate::session::find::FindResult;
use crate::session::menu::ContextMenu;
use crate::session::navigation::{LoadRequest, NewSessionRequest, Visit};
use crate::session::permissions::PermissionRequest;
use crate::session::saved::SavedState;
use crate::session::script::ScriptMessage;

#[derive(Debug)]
#[non_exhaustive]
pub enum Event {
    Changed,
    PageStarted(String),
    PageStopped { success: bool },
    Visit(Visit),
    LoadRequest(LoadRequest),
    NewSession(NewSessionRequest),
    Dialog(Dialog),
    SignIn(SignIn),
    Permission(PermissionRequest),
    ContextMenu(ContextMenu),
    RequestWithdrawn(RequestId),
    Saved(SavedState),
    Found(FindResult),
    Fullscreen(bool),
    FocusRequested,
    Activated,
    ScriptMessage(ScriptMessage),
    Closed(CloseReason),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CloseReason {
    Requested,
    Page,
    EngineExited,
}
