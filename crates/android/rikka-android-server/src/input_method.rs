use std::sync::Arc;

use rikka_android_binder::{Binder, Caller, CharSequence, Parcelable as _, Reader, Result, Writer};
use rikka_android_interfaces::com::android::internal::inputmethod::{
    IInputMethodClientProxy, IInputMethodSession, IInputMethodSessionServer,
    IRemoteInputConnectionProxy,
};
use rikka_android_interfaces::com::android::internal::view::IInputMethodManager;
use rikka_android_types::{CursorAnchorInfo, EditorInfo, InputBindResult};
use rikka_types::{Rect, TextTarget};

use crate::System;

const NAME: &str = "sh.rikka.android/.InputMethod";
const PRESENT: i32 = 1;
const AFTER_TEXT: i32 = 1;
const DISPLAY: i32 = 0;
const CURSOR_UPDATES: i32 = 1 | 1 << 1;
const INSERTION_MARKER: i32 = 1 << 4;

const KIND: i32 = 0xf;
const VARIANT: i32 = 0xfff;
const PASSWORDS: [i32; 4] = [0x81, 0x91, 0xe1, 0x12];

#[derive(Debug, Default)]
pub(crate) struct Writing {
    view: Option<View>,
    last_turn: u32,
}

#[derive(Debug)]
struct View {
    process: i32,
    task: i32,
    connection: IRemoteInputConnectionProxy,
    session: u32,
    turn: u32,
    edition: i32,
    is_secret: bool,
    caret: Rect,
    is_composing: bool,
}

fn is_secret(editor: &EditorInfo) -> bool {
    PASSWORDS.contains(&(editor.input_type & VARIANT))
}

fn styled(parcel: &mut Writer, text: &str) {
    parcel.optional(Some(CharSequence(Some(text.to_owned()))), |parcel, text| {
        text.write(parcel)
    });
}

impl Writing {
    fn next_turn(&mut self) -> u32 {
        self.last_turn += 1;
        self.last_turn
    }

    fn view_of(&mut self, session: u32) -> Option<&mut View> {
        self.view.as_mut().filter(|view| view.session == session)
    }
}

impl View {
    fn header(&self, parcel: &mut Writer) {
        parcel.i32(PRESENT);
        parcel.i32(self.edition);
    }

    fn compose(&mut self, text: &str) -> Result<()> {
        if text.is_empty() && !self.is_composing {
            return Ok(());
        }
        self.is_composing = !text.is_empty();
        self.connection.set_composing_text(|parcel| {
            self.header(parcel);
            styled(parcel, text);
            parcel.i32(AFTER_TEXT);
        })?;
        if text.is_empty() {
            self.connection
                .finish_composing_text(|parcel| self.header(parcel))?;
        }
        Ok(())
    }

    fn write(&mut self, text: &str) -> Result<()> {
        self.is_composing = false;
        self.connection.commit_text(|parcel| {
            self.header(parcel);
            styled(parcel, text);
            parcel.i32(AFTER_TEXT);
        })?;
        Ok(())
    }

    fn follow_cursor(&self) -> Result<()> {
        self.connection
            .request_cursor_updates_with_filter(|parcel| {
                self.header(parcel);
                parcel.i32(CURSOR_UPDATES);
                parcel.i32(INSERTION_MARKER);
                parcel.i32(DISPLAY);
                parcel.i32(PRESENT);
                parcel.bool(false);
                parcel.binder(None);
            })?;
        Ok(())
    }
}

impl System {
    pub(crate) fn compose_text(&self, task: i32, text: &str) {
        self.with_view(task, |view| view.compose(text));
    }

    pub(crate) fn write_text(&self, task: i32, text: &str) {
        self.with_view(task, |view| view.write(text));
    }

    fn with_view(&self, task: i32, act: impl FnOnce(&mut View) -> Result<()>) {
        let mut writing = self.writing.lock();
        let Some(view) = writing.view.as_mut().filter(|view| view.task == task) else {
            tracing::debug!(task, "no view takes text");
            return;
        };
        if let Err(error) = act(view) {
            tracing::debug!(%error, "view takes no text");
        }
    }

    fn show_writing(&self, writing: &Writing) {
        if let Some(view) = &writing.view {
            let target = TextTarget {
                caret: view.caret,
                sensitive: view.is_secret,
                session: view.turn,
            };
            self.desktop.write(view.task, Some(target));
        }
    }

    fn stop_writing(&self, is_over: impl FnOnce(&View) -> bool) {
        let mut writing = self.writing.lock();
        if let Some(view) = writing.view.take_if(|view| is_over(view)) {
            tracing::debug!(view.process, "stops input");
            self.desktop.write(view.task, None);
        }
    }

    pub(crate) fn forget_writing(&self, process: i32) {
        self.stop_writing(|view| view.process == process);
    }
}

pub(crate) struct InputMethodManager(pub(crate) Arc<System>);

impl IInputMethodManager for InputMethodManager {
    fn add_client(
        &self,
        _: Caller,
        client: Option<Binder>,
        _: Option<Binder>,
        _: i32,
    ) -> Result<()> {
        match client {
            Some(client) => IInputMethodClientProxy(client).set_active(&true, &false),
            None => Ok(()),
        }
    }

    fn start_input_or_window_gained_focus(
        &self,
        caller: Caller,
        data: &mut Reader,
        _: &mut Writer,
    ) -> Result<()> {
        let _reason = data.i32()?;
        let client = data.binder()?.map(IInputMethodClientProxy);
        let window = data.binder()?;
        let (_flags, _soft_input_mode, _window_flags) = (data.i32()?, data.i32()?, data.i32()?);
        let editor = data.optional(EditorInfo::read)?;
        let connection = data.binder()?;
        let _accessibility = data.binder()?;
        let _control = data.binder()?;
        let (_target_version, _user) = (data.i32()?, data.i32()?);
        let _back = data.optional(Reader::binder)?;
        let _is_shown = data.bool()?;
        let sequence = data.i32()?;

        self.0.forget_writing(caller.process);
        let task = {
            let state = self.0.state.lock();
            let found = state
                .windows
                .iter()
                .find(|known| Some(&known.client.0) == window.as_ref());
            found.map(|window| window.task)
        };
        let editor = editor.filter(|editor| editor.input_type & KIND != 0);
        tracing::debug!(
            ?task,
            ?editor,
            has_connection = connection.is_some(),
            "starts input"
        );
        let mut session = None;
        if let (Some(editor), Some(connection), Some(task)) = (editor, connection, task) {
            let mut writing = self.0.writing.lock();
            let number = writing.next_turn();
            let view = View {
                process: caller.process,
                task,
                connection: IRemoteInputConnectionProxy(connection),
                session: number,
                turn: number,
                edition: 0,
                is_secret: is_secret(&editor),
                caret: Rect::default(),
                is_composing: false,
            };
            view.follow_cursor()?;
            writing.view = Some(view);
            self.0.show_writing(&writing);
            let system = Arc::clone(&self.0);
            session = Some(Binder::new(IInputMethodSessionServer(Session {
                system,
                number,
            })));
        }
        let result = InputBindResult {
            session,
            method: Some(NAME.to_owned()),
            sequence: 1,
            ..InputBindResult::default()
        };
        if let Some(client) = client {
            client.on_start_input_result(|parcel| {
                parcel.optional(Some(&result), |parcel, result| result.write(parcel));
                parcel.i32(sequence);
            })?;
        }
        Ok(())
    }
}

struct Session {
    system: Arc<System>,
    number: u32,
}

fn caret(info: &CursorAnchorInfo) -> Option<Rect> {
    let matrix: &[f32; 9] = info.matrix.as_deref()?.try_into().ok()?;
    let place = |x: f32, y: f32| {
        (
            matrix[0] * x + matrix[1] * y + matrix[2],
            matrix[3] * x + matrix[4] * y + matrix[5],
        )
    };
    let (left, top) = place(info.marker_x, info.marker_top);
    let (_, bottom) = place(info.marker_x, info.marker_bottom);
    let is_known = [left, top, bottom].iter().all(|side| side.is_finite());
    is_known.then(|| Rect::new(left, top, 1.0, (bottom - top).max(1.0)))
}

impl IInputMethodSession for Session {
    fn update_cursor_anchor_info(
        &self,
        _: Caller,
        data: &mut Reader,
        _: &mut Writer,
    ) -> Result<()> {
        let Some(info) = data.optional(CursorAnchorInfo::read)? else {
            return Ok(());
        };
        let mut writing = self.system.writing.lock();
        let Some(view) = writing.view_of(self.number) else {
            return Ok(());
        };
        if let Some(caret) = caret(&info) {
            view.caret = caret;
        }
        self.system.show_writing(&writing);
        Ok(())
    }

    fn invalidate_input(&self, _: Caller, data: &mut Reader, _: &mut Writer) -> Result<()> {
        let editor = data.optional(EditorInfo::read)?;
        let (_connection, edition) = (data.binder()?, data.i32()?);
        let mut writing = self.system.writing.lock();
        let turn = writing.next_turn();
        let Some(view) = writing.view_of(self.number) else {
            return Ok(());
        };
        view.turn = turn;
        view.edition = edition;
        view.is_composing = false;
        if let Some(editor) = editor {
            view.is_secret = is_secret(&editor);
        }
        self.system.show_writing(&writing);
        Ok(())
    }

    fn finish_input(&self, _: Caller) -> Result<()> {
        self.system.stop_writing(|view| view.session == self.number);
        Ok(())
    }
}
