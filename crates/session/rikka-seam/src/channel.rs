use std::sync::mpsc::{SendError, Sender};

use futures_util::{Stream, StreamExt};

use crate::call::Call;
use crate::dispatcher::Dispatcher;
use crate::error::SeamError;

pub trait CallMessage: Send + Sized + 'static {
    fn from_call(call: Call) -> Self;

    fn into_call(self) -> Option<Call>;
}

impl<M: CallMessage> Dispatcher for Sender<M> {
    fn enqueue(&self, call: Call) {
        if let Err(SendError(message)) = self.send(M::from_call(call))
            && let Some(call) = message.into_call()
        {
            call.fail(SeamError::Disconnected);
        }
    }
}

pub async fn forward<T, M>(stream: impl Stream<Item = T>, sender: Sender<M>, wrap: fn(T) -> M) {
    let mut stream = std::pin::pin!(stream);
    while let Some(item) = stream.next().await {
        if sender.send(wrap(item)).is_err() {
            return;
        }
    }
}
