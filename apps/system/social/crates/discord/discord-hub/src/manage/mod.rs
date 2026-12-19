pub mod pick;

use discord_core::{
    ChannelId, ChannelKind, InviteRequest, MfaChallenge, MfaMethod, PurgeSpan, RoleId, SpaceId,
    SpaceInvite, SpacePrivacy, TimeoutSpan, UserId,
};
use rikka_app::prelude::*;

use crate::chat::Chat;

pub use pick::Picked;
pub(crate) use pick::{pick_file, pick_icon, pick_picture};

pub type Retry = Box<dyn FnOnce(&mut Chat)>;

#[derive(Clone, Debug, PartialEq)]
pub enum Dialog {
    Leave {
        key: String,
        space: SpaceId,
    },
    Privacy {
        key: String,
        space: SpaceId,
        privacy: SpacePrivacy,
    },
    Nickname {
        key: String,
        space: SpaceId,
        user: UserId,
    },
    CreateChannel {
        key: String,
        space: SpaceId,
        parent: Option<ChannelId>,
        kind: ChannelKind,
        private: bool,
    },
    Invite {
        key: String,
        channel: ChannelId,
        request: InviteRequest,
        invite: Option<SpaceInvite>,
    },
    Folder {
        key: String,
        folder: String,
        color: Option<u32>,
    },
    DeleteChannel {
        key: String,
        channel: ChannelId,
    },
    Kick {
        key: String,
        space: SpaceId,
        user: UserId,
    },
    Ban {
        key: String,
        space: SpaceId,
        user: UserId,
        purge: PurgeSpan,
    },
    Timeout {
        key: String,
        space: SpaceId,
        user: UserId,
        span: TimeoutSpan,
    },
    Roles {
        key: String,
        space: SpaceId,
        user: UserId,
    },
    Transfer {
        key: String,
        space: SpaceId,
        user: UserId,
    },
    DeleteSpace {
        key: String,
        space: SpaceId,
    },
    Prune {
        key: String,
        space: SpaceId,
        days: u8,
        roles: Vec<RoleId>,
        count: Option<u32>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prompt {
    pub title: String,
    pub body: String,
    pub accept: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MfaAsk {
    pub key: String,
    pub challenge: MfaChallenge,
    pub method: MfaMethod,
    pub sent: bool,
}

#[derive(State)]
pub struct Manage {
    pub dialog: Tracked<Option<Dialog>>,
    pub busy: Tracked<bool>,
    pub error_message: Tracked<Option<String>>,
    #[untracked]
    pub text: TextDocument,
    #[untracked]
    pub reason: TextDocument,
    pub filled: Tracked<bool>,
    pub prompt: Tracked<Option<Prompt>>,
    #[untracked]
    confirmed: Option<Retry>,
    pub mfa: Tracked<Option<MfaAsk>>,
    #[untracked]
    pub code: TextDocument,
    coded: Tracked<bool>,
    #[untracked]
    retries: Vec<Retry>,
    #[untracked]
    abandons: Vec<Retry>,
    #[untracked]
    resume_busy: bool,
    pub alert: Tracked<Option<String>>,
}

impl Manage {
    pub(crate) fn new() -> Manage {
        Manage {
            dialog: Tracked::new(None),
            busy: Tracked::new(false),
            error_message: Tracked::new(None),
            text: TextDocument::new(""),
            reason: TextDocument::new(""),
            filled: Tracked::new(false),
            prompt: Tracked::new(None),
            confirmed: None,
            mfa: Tracked::new(None),
            code: TextDocument::new(""),
            coded: Tracked::new(false),
            retries: Vec::new(),
            abandons: Vec::new(),
            resume_busy: false,
            alert: Tracked::new(None),
        }
    }

    pub fn dialog(&self) -> Option<&Dialog> {
        self.dialog.as_ref()
    }

    pub fn is_busy(&self) -> bool {
        *self.busy
    }

    pub fn error_message(&self) -> Option<&str> {
        self.error_message.as_deref()
    }

    pub fn text_field(&self) -> &TextDocument {
        &self.text
    }

    pub fn text(&self) -> String {
        self.text.text().trim().to_owned()
    }

    pub fn is_filled(&self) -> bool {
        *self.filled
    }

    pub fn reason_field(&self) -> &TextDocument {
        &self.reason
    }

    pub fn reason(&self) -> Option<String> {
        Some(self.reason.text().trim().to_owned()).filter(|reason| !reason.is_empty())
    }

    pub fn show(&mut self, dialog: Dialog, text: &str) {
        self.text.reset(text);
        self.reason.reset("");
        self.filled.set(!text.trim().is_empty());
        self.busy.set(false);
        self.error_message.set(None);
        self.dialog.set(Some(dialog));
    }

    pub fn retext(&mut self) {
        self.filled.set(!self.text().is_empty());
        self.error_message.set(None);
    }

    pub fn change(&mut self, change: impl FnOnce(&mut Dialog)) {
        if let Some(mut dialog) = (*self.dialog).clone() {
            change(&mut dialog);
            self.dialog.set(Some(dialog));
        }
    }

    pub fn change_invite(&mut self, change: impl FnOnce(&mut InviteRequest)) {
        self.change(|dialog| {
            if let Dialog::Invite {
                request, invite, ..
            } = dialog
            {
                change(request);
                *invite = None;
            }
        });
    }

    pub fn close(&mut self) {
        self.dialog.set(None);
        self.busy.set(false);
    }

    pub fn idle(&mut self) {
        self.busy.set(false);
    }

    pub(crate) fn clear_text(&mut self) {
        self.text.reset("");
        self.filled.set(false);
    }

    pub fn start(&mut self) {
        self.busy.set(true);
        self.error_message.set(None);
    }

    pub fn failed(&mut self, error_message: String) {
        self.busy.set(false);
        match self.dialog.is_some() {
            true => self.error_message.set(Some(error_message)),
            false => self.alert.set(Some(error_message)),
        }
    }

    pub fn prompt(&self) -> Option<&Prompt> {
        self.prompt.as_ref()
    }

    pub fn ask(&mut self, prompt: Prompt, confirmed: Retry) {
        self.prompt.set(Some(prompt));
        self.confirmed = Some(confirmed);
    }

    pub(crate) fn answer(&mut self, accepted: bool) -> Option<Retry> {
        self.prompt.set(None);
        let confirmed = self.confirmed.take();
        accepted.then_some(confirmed).flatten()
    }

    pub fn mfa(&self) -> Option<&MfaAsk> {
        self.mfa.as_ref()
    }

    pub fn code_field(&self) -> &TextDocument {
        &self.code
    }

    pub fn code(&self) -> String {
        self.code.text()
    }

    pub fn is_coded(&self) -> bool {
        *self.coded
    }

    pub fn recode(&mut self) {
        self.coded.set(!self.code.text().trim().is_empty());
        self.error_message.set(None);
    }

    pub(crate) fn ask_mfa(
        &mut self,
        key: String,
        challenge: MfaChallenge,
        retry: Retry,
        abandon: Retry,
    ) {
        self.retries.push(retry);
        self.abandons.push(abandon);
        if self.mfa.is_some() {
            return;
        }
        let method = challenge
            .methods
            .first()
            .copied()
            .unwrap_or(MfaMethod::Password);
        self.resume_busy = *self.busy;
        self.code.reset("");
        self.coded.set(false);
        self.busy.set(false);
        self.error_message.set(None);
        self.mfa.set(Some(MfaAsk {
            key,
            challenge,
            method,
            sent: false,
        }));
    }

    pub fn choose_mfa(&mut self, method: MfaMethod) {
        if let Some(mut ask) = (*self.mfa).clone() {
            ask.method = method;
            self.code.reset("");
            self.coded.set(false);
            self.error_message.set(None);
            self.mfa.set(Some(ask));
        }
    }

    pub(crate) fn sms_sent(&mut self) {
        self.busy.set(false);
        if let Some(mut ask) = (*self.mfa).clone() {
            ask.sent = true;
            self.mfa.set(Some(ask));
        }
    }

    pub(crate) fn mfa_failed(&mut self, error_message: String) {
        self.busy.set(false);
        self.error_message.set(Some(error_message));
    }

    pub(crate) fn finish_mfa(&mut self) -> Vec<Retry> {
        self.mfa.set(None);
        self.busy.set(self.resume_busy);
        self.abandons.clear();
        std::mem::take(&mut self.retries)
    }

    pub fn cancel_mfa(&mut self) -> Vec<Retry> {
        self.mfa.set(None);
        self.retries.clear();
        self.busy.set(false);
        std::mem::take(&mut self.abandons)
    }

    pub fn alert(&self) -> Option<&str> {
        self.alert.as_deref()
    }

    pub fn dismiss_alert(&mut self) {
        self.alert.set(None);
    }
}

impl std::fmt::Debug for Manage {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Manage")
            .field("dialog", &*self.dialog)
            .field("busy", &*self.busy)
            .field("prompt", &*self.prompt)
            .field("mfa", &*self.mfa)
            .finish_non_exhaustive()
    }
}
