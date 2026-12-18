use std::sync::Arc;

use discord_client::{Link, Method, Prompt, SignInStep};
use discord_core::{Error, SavedAccount};
use rikka_account_book::PendingAccount;
use rikka_app::prelude::*;

use crate::chat::Chat;
use crate::signing::Signing;

const SIGN_IN: &str = "discord-sign-in";
const PROMPTS: &str = "discord-sign-in-prompts";

impl Chat {
    pub fn add_account(&mut self) {
        self.here_mut().sidebar.close_menu();
        self.sign_in_again();
    }

    pub fn sign_in_again(&mut self) {
        self.sign_in_with(Method::QrCode);
    }

    pub fn sign_in_with(&mut self, method: Method) {
        cancel(SIGN_IN);
        self.here_mut().signing.open();
        let pending = match self.accounts.reserve() {
            Ok(pending) => pending,
            Err(error) => {
                self.here_mut().signing.fail(error.to_string());
                return;
            }
        };
        let attempt = self.here_mut().signing.begin(method);
        let (steps, prompted) = futures_channel::mpsc::unbounded::<SignInStep>();
        stream_keyed(
            PROMPTS,
            prompted,
            move |signing: &mut Signing, step: SignInStep| signing.prompted(attempt, step),
        );
        let prompt: Prompt = Arc::new(move |step: SignInStep| {
            if steps.unbounded_send(step).is_err() {
                tracing::debug!("the sign-in view closed before a prompt arrived");
            }
        });
        let discord = Arc::clone(&self.discord);
        let folder = pending.folder().to_owned();
        spawn_keyed(
            SIGN_IN,
            async move {
                let signed = discord.sign_in(&folder, method, prompt).await;
                (pending, signed)
            },
            move |chat: &mut Chat,
                  (pending, signed): (PendingAccount, discord_core::Result<Link>)| {
                chat.signed(attempt, pending, signed);
            },
        );
    }

    pub fn leave_sign_in(&mut self) {
        cancel(SIGN_IN);
        self.here_mut().signing.close();
    }

    pub fn signed(
        &mut self,
        attempt: u64,
        pending: PendingAccount,
        signed: discord_core::Result<Link>,
    ) {
        if !self.here_mut().signing.is_attempt(attempt) {
            return;
        }
        let link = match signed {
            Ok(link) => link,
            Err(Error::Cancelled) => return,
            Err(error) => {
                self.here_mut().signing.fail(error.to_string());
                return;
            }
        };
        let account = link.account.clone();
        match self
            .accounts
            .commit(pending, |key| SavedAccount { key, account })
        {
            Ok(committed) => {
                self.here_mut().signing.close();
                self.connected(committed.saved.key, link);
            }
            Err(error) => self.here_mut().signing.fail(error.to_string()),
        }
    }
}
