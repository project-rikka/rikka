use rikka_remote_link::InputReceiver;
use rikka_remote_wire::{ClientDatagram, Feedback, InputAck};
use tokio::sync::mpsc;

use crate::media::{InputCommand, InputHandle};

pub(crate) enum Report {
    Feedback(Feedback),
    Input { ack: InputAck, carried_events: bool },
}

pub(crate) async fn read(
    connection: quinn::Connection,
    input: InputHandle,
    reports: mpsc::UnboundedSender<Report>,
) {
    let mut receiver = InputReceiver::new();
    let mut actions = Vec::new();
    loop {
        let datagram = match connection.read_datagram().await {
            Ok(datagram) => datagram,
            Err(error) => {
                tracing::debug!("no more datagrams from the viewer: {error}");
                return;
            }
        };
        let report = match ClientDatagram::decode(&datagram) {
            Ok(ClientDatagram::Input(received)) => {
                let ack = receiver.receive(&received, &mut actions);
                for action in actions.drain(..) {
                    input.send(InputCommand::Act(action));
                }
                Report::Input {
                    ack,
                    carried_events: !received.events.is_empty(),
                }
            }
            Ok(ClientDatagram::Feedback(feedback)) => Report::Feedback(feedback),
            Err(error) => {
                tracing::debug!("a malformed datagram from the viewer: {error}");
                continue;
            }
        };
        if reports.send(report).is_err() {
            return;
        }
    }
}
