use rikka_engine_protocol::messages::{
    DialogAnswer, DialogRequest, SignInAnswer, SignInRequest, answer, dialog_request,
};

use crate::runtime::requests::{Pending, RequestId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DialogKind {
    Alert,
    Confirm,
    Prompt,
    Leave,
    Reload,
}

#[derive(Debug)]
pub struct Dialog {
    pub kind: DialogKind,
    pub origin: Option<String>,
    pub message: String,
    pub default_text: String,
    pending: Pending,
}

impl Dialog {
    pub(crate) fn new(request: DialogRequest, pending: Pending) -> Dialog {
        Dialog {
            kind: match request.kind() {
                dialog_request::Kind::Unspecified | dialog_request::Kind::Alert => {
                    DialogKind::Alert
                }
                dialog_request::Kind::Confirm => DialogKind::Confirm,
                dialog_request::Kind::Prompt => DialogKind::Prompt,
                dialog_request::Kind::Leave => DialogKind::Leave,
                dialog_request::Kind::Reload => DialogKind::Reload,
            },
            origin: (!request.origin.is_empty()).then_some(request.origin),
            message: request.message,
            default_text: request.default_text,
            pending,
        }
    }

    #[must_use]
    pub fn id(&self) -> RequestId {
        self.pending.id()
    }

    pub fn accept(self, text: impl Into<String>) {
        self.pending
            .answer(answer::Content::Dialog(DialogAnswer { text: text.into() }));
    }

    pub fn dismiss(self) {
        drop(self);
    }
}

#[derive(Debug)]
pub struct SignIn {
    pub origin: String,
    pub realm: String,
    pub proxy: bool,
    pub insecure: bool,
    pending: Pending,
}

impl SignIn {
    pub(crate) fn new(request: SignInRequest, pending: Pending) -> SignIn {
        SignIn {
            origin: request.origin,
            realm: request.realm,
            proxy: request.proxy,
            insecure: request.insecure,
            pending,
        }
    }

    #[must_use]
    pub fn id(&self) -> RequestId {
        self.pending.id()
    }

    pub fn submit(self, username: impl Into<String>, password: impl Into<String>) {
        self.pending.answer(answer::Content::SignIn(SignInAnswer {
            username: username.into(),
            password: password.into(),
        }));
    }

    pub fn dismiss(self) {
        drop(self);
    }
}
