use std::sync::Arc;

use rikka_nt_abi::NtStatus;

use super::{put, word_at};
use crate::objects::{Deadline, Name, Object};
use crate::ports::{Limits, Manner, Parcel, Port, Sender};
use crate::process::Process;
use crate::session::Session;

const SERVICE_PORT: &str = "\\SmSsWinStationApiPort";

const NUMBER_AT: usize = 4;
const STATUS_AT: usize = 0xc;
const MESSAGE_LEN: usize = 0x4048;

const TERMINATE: u32 = 7;

pub(super) fn keep() -> u32 {
    let served = connect().and_then(|port| serve(&port));
    match served {
        Ok(()) | Err(NtStatus::PORT_DISCONNECTED) => NtStatus::SUCCESS.0,
        Err(status) => {
            tracing::error!(%status, "failed to keep session");
            status.0
        }
    }
}

fn sender() -> Result<Sender, NtStatus> {
    let process = Process::current();
    Ok(Sender {
        client: process.threads.current()?.client,
        token: process.token(),
        is_kernel: false,
    })
}

fn connect() -> Result<Arc<Port>, NtStatus> {
    const VERSION: u32 = 1;
    const INFORMATION_LEN: usize = 0x10;
    let name = Name::absolute(SERVICE_PORT);
    let object = Session::current().namespace.open(&name)?;
    let Object::Port(listener) = &*object else {
        return Err(NtStatus::OBJECT_TYPE_MISMATCH);
    };
    let limits = Limits {
        flags: 0,
        message_len: listener.message_len(),
    };
    let port = Port::client_of(listener, limits);
    let mut data = vec![0; INFORMATION_LEN];
    put(&mut data, 0, &VERSION.to_le_bytes());
    let parcel = Parcel {
        data,
        ..Parcel::default()
    };
    port.ask(sender()?, parcel, true).wait(Deadline::Never)?;
    Ok(port)
}

fn serve(port: &Arc<Port>) -> Result<(), NtStatus> {
    const MANNER: Manner = Manner {
        releases: false,
        is_synchronous: true,
    };
    let mut data = vec![0; MESSAGE_LEN];
    loop {
        put(&mut data, NUMBER_AT, &0u32.to_le_bytes());
        let parcel = Parcel {
            data,
            ..Parcel::default()
        };
        let command = port
            .send(sender()?, MANNER, parcel)?
            .wait(Deadline::Never)?;
        data = command.message.data().to_vec();
        data.resize(MESSAGE_LEN, 0);
        let number = word_at(&data, NUMBER_AT);
        tracing::debug!(number, "command for session");
        put(&mut data, STATUS_AT, &NtStatus::SUCCESS.0.to_le_bytes());
        if number == TERMINATE {
            return Ok(());
        }
    }
}
