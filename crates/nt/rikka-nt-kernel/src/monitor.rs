use std::sync::{Arc, OnceLock};

use rikka_nt_abi::{ClientId, NtStatus};

use crate::objects::{Name, Object};
use crate::ports::{Keeper, Limits, Parcel, Port, Sender};
use crate::security::Token;
use crate::session::Session;

pub(crate) const COMMAND_PORT: &str = "\\SeRmCommandPort";
const AUTHORITY_PORT: &str = "\\SeLsaCommandPort";

pub(crate) fn port() -> Object {
    Object::Port(Port::kept_by(Keeper { connected, answer }))
}

fn connected() {
    static END: OnceLock<Arc<Port>> = OnceLock::new();
    let Ok(object) = Session::current()
        .namespace
        .open(&Name::absolute(AUTHORITY_PORT))
    else {
        return;
    };
    let Object::Port(listener) = &*object else {
        return;
    };
    let limits = Limits {
        flags: 0,
        message_len: listener.message_len(),
    };
    let end = Port::client_of(listener, limits);
    let sender = Sender {
        client: ClientId::default(),
        token: Arc::new(Object::Token(Token::system())),
        is_kernel: true,
    };
    end.ask(sender, Parcel::default(), false);
    let _ = END.set(end);
}

fn answer(command: &[u8]) -> Vec<u8> {
    const LEN: usize = 0x1d8;
    let number = command
        .first_chunk()
        .map_or(0, |number| u32::from_le_bytes(*number));
    tracing::debug!(number, "command of the security authority");
    let mut answer = vec![0; LEN];
    answer[..4].copy_from_slice(&NtStatus::SUCCESS.0.to_le_bytes());
    answer
}
