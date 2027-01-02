use crate::keyboard::KeyStates;
use crate::messages::{
    Input, Message, Offer, Verdict, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
};
use crate::session::Session;
use crate::threads::ThreadState;

#[derive(Clone, Debug)]
pub(crate) struct KeyInput {
    pub(crate) number: u32,
    pub(crate) key: u8,
    pub(crate) bits: u32,
    pub(crate) unit: u16,
    pub(crate) keys: Box<KeyStates>,
}

fn number_without_focus(number: u32) -> u32 {
    match number {
        WM_KEYDOWN => WM_SYSKEYDOWN,
        WM_KEYUP => WM_SYSKEYUP,
        number => number,
    }
}

pub(crate) fn message(
    session: &Session,
    thread: &ThreadState,
    input: &KeyInput,
    offer: &Offer,
) -> Option<Message> {
    let (window, number, owner) = {
        let windows = session.windows.lock();
        let attention = windows.attention();
        let window = attention.key_window();
        let number = match attention.focus {
            0 => number_without_focus(input.number),
            _ => input.number,
        };
        let owner = windows.get(window).map(|window| window.thread);
        (window, number, owner)
    };
    let Some(owner) = owner else {
        offer.take();
        return None;
    };
    if owner != thread.id {
        offer.pass_on(session, owner, Input::Key(input.clone()));
        return None;
    }
    let message = Message {
        private: input.unit.into(),
        ..Message::new(window, number, input.key.into(), input.bits.into())
    };
    (offer.weigh(&message) != Verdict::Left).then_some(message)
}
