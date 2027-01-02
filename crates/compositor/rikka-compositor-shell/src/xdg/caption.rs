use rikka_compositor_protocols::rikka_caption_manager_v1::{
    self as manager, RikkaCaptionManagerV1,
};
use rikka_compositor_protocols::rikka_caption_v1::{self as caption, Buttons, RikkaCaptionV1};

use super::toplevel_lifecycle::{emit, toplevel_of};
use crate::event::ToplevelEvent;
use crate::host::ShellHost;
use crate::ids::ToplevelId;

#[derive(Debug)]
pub(crate) struct ToplevelCaption {
    resource: RikkaCaptionV1,
    pub(crate) buttons: Buttons,
}

pub(crate) fn manager<S: ShellHost>(
    state: &mut S,
    manager: RikkaCaptionManagerV1,
    request: manager::Request,
) {
    let manager::Request::GetCaption { id, toplevel } = request else {
        return;
    };
    let Some(toplevel) = toplevel_of(state, &toplevel) else {
        return;
    };
    let Some(record) = state.shell().toplevels.get_mut(toplevel) else {
        return;
    };
    if record.caption.is_some() {
        return manager.post_error(manager::Error::AlreadyUsed);
    }
    id.set_key(toplevel);
    record.caption = Some(ToplevelCaption {
        resource: id,
        buttons: Buttons::all(),
    });
}

pub(crate) fn request<S: ShellHost>(
    state: &mut S,
    caption: RikkaCaptionV1,
    request: caption::Request,
) {
    let caption::Request::SetButtons { buttons } = request else {
        return;
    };
    let Some(toplevel) = caption.key::<ToplevelId>() else {
        return;
    };
    let record = state.shell().toplevels.get_mut(toplevel);
    let Some(own) = record.and_then(|record| record.caption.as_mut()) else {
        return;
    };
    own.buttons = buttons;
    emit(state, toplevel, ToplevelEvent::Buttons);
}

pub(crate) fn destroyed<S: ShellHost>(state: &mut S, caption: RikkaCaptionV1) {
    if let Some(toplevel) = caption.key::<ToplevelId>()
        && let Some(record) = state.shell().toplevels.get_mut(toplevel)
        && let Some(own) = &record.caption
        && own.resource == caption
    {
        record.caption = None;
        emit(state, toplevel, ToplevelEvent::Buttons);
    }
}
