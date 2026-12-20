use std::cell::Cell;
use std::future::ready;
use std::rc::Rc;

use desk_layout::{Content, WidgetId};
use futures_util::{Stream, StreamExt};
use rikka_seam::{Request, SeamClient};
use rikka_worker::Observable;
use shell_desk::widgets::Dialog;
use shell_desk::{CAPABILITY, DeskScene};
use shell_kit::{CLOSE, DesktopFrost, OPEN, Presence, detached};

use crate::editing::Editing;

const ASKING: &str = "rikka-desk-dialog";

#[derive(Clone, Debug)]
struct Answer {
    widget: WidgetId,
    content: Option<Content>,
}

#[derive(Clone, Debug)]
pub(crate) struct Shared {
    pub(crate) desk_scene: DeskScene,
    pub(crate) editing: Editing,
    pub(crate) frost: DesktopFrost,
    presence: Presence,
    open_widget: Rc<Cell<Option<WidgetId>>>,
    asking: Rc<Cell<bool>>,
    answers: Observable<Option<Answer>>,
}

impl Shared {
    #[must_use]
    pub(crate) fn new(desk_scene: DeskScene, frost: DesktopFrost, presence: Presence) -> Shared {
        Shared {
            editing: Editing::new(desk_scene.board.clone(), desk_scene.seam.clone()),
            desk_scene,
            frost,
            presence,
            open_widget: Rc::default(),
            asking: Rc::default(),
            answers: Observable::new(None),
        }
    }

    #[must_use]
    pub(crate) fn seam(&self) -> &SeamClient {
        &self.desk_scene.seam
    }

    #[must_use]
    pub(crate) fn focused(&self) -> Option<WidgetId> {
        let focus = self.desk_scene.focus.take().or(self.open_widget.get());
        self.open_widget.set(focus);
        focus
    }

    pub(crate) fn left(&self) {
        if self.asking.get() {
            return;
        }
        self.open_widget.set(None);
        self.editing.history().forget();
    }

    pub(crate) fn close(&self) {
        self.seam().notify(Request::new(CAPABILITY, CLOSE));
    }

    pub(crate) fn ask(&self, widget: WidgetId, dialog: Dialog) {
        self.asking.set(true);
        self.open_widget.set(Some(widget));
        let (answers, seam) = (self.answers.clone(), self.seam().clone());
        self.presence.after_unmap(move || {
            detached(ASKING, move || {
                answers.set(Some(Answer {
                    widget,
                    content: dialog(),
                }));
                seam.notify(Request::new(CAPABILITY, OPEN));
            });
        });
        self.close();
    }

    pub(crate) fn answers(&self) -> impl Stream<Item = ()> + Send + 'static {
        self.answers
            .changes()
            .filter_map(|answer| ready(answer.map(|_| ())))
    }

    pub(crate) fn take_answer(&self) -> Option<WidgetId> {
        let mut taken = None;
        self.answers.modify(|answer| {
            taken = answer.take();
            taken.is_some()
        });
        let Answer { widget, content } = taken?;
        self.asking.set(false);
        if let Some(content) = content {
            self.editing.restyle(widget, content);
        }
        self.open_widget.set(Some(widget));
        Some(widget)
    }
}
