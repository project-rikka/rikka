use std::sync::Arc;

use rikka_nt_abi::csr::MessageHeader;
use rikka_nt_abi::{ClientId, Handle, NtStatus, ObjectAttributes, UnicodeString};

use super::arguments::{DONE, Flag, Reply};
use super::fields::Fields;
use super::message::{MessageAt, hand_over, number_in_context, outgoing};
use super::sync::{create, deadline};
use crate::cpu::User;
use crate::objects::{Deadline, Name, Object, Section, read_text};
use crate::ports::{Limits, Manner, Oversized, Parcel, Port, PortSection, Role, Sender, Sent};
use crate::process::Process;
use crate::security::{IMPERSONATES, Token, TokenKind};
use crate::session::Session;
use crate::{csr, drivers};

pub(super) const PORT_ACCESS: u32 = 0x1f_0001;
mod manner {
    pub(super) const RELEASE: u32 = 0x1_0000;
    pub(super) const SYNCHRONOUS: u32 = 0x2_0000;
}

pub(super) fn port_of(handle: Handle) -> Result<Arc<Port>, NtStatus> {
    Process::current()
        .handles
        .get(handle)?
        .expect_port()
        .cloned()
}

fn limits(attributes: User<u8>) -> Result<Limits, NtStatus> {
    const MESSAGE_LEN_AT: usize = 0x10;
    const LARGEST: u64 = 0xffff;
    let Some(attributes) = attributes.given() else {
        return Ok(Limits {
            flags: 0,
            message_len: LARGEST as usize,
        });
    };
    let len = attributes
        .byte_offset(MESSAGE_LEN_AT)
        .cast::<u64>()
        .read()?;
    Ok(Limits {
        flags: attributes.cast().read()?,
        message_len: if len == 0 { LARGEST } else { len.min(LARGEST) } as usize,
    })
}

pub(super) fn sender() -> Result<Sender, NtStatus> {
    let process = Process::current();
    let client = match process.threads.current() {
        Ok(thread) => thread.client,
        Err(status) => drivers::calling_client().ok_or(status)?,
    };
    Ok(Sender {
        client,
        token: process.acting_token(),
        is_kernel: process.speaks_as_kernel(),
    })
}

fn send(
    port: &Arc<Port>,
    flags: u32,
    sent: MessageAt,
    attributes: User<u8>,
) -> Result<Option<Sent>, NtStatus> {
    let process = Process::current();
    let header = sent.read()?;
    let outgoing = outgoing(sent.read_data(&header)?, attributes, sent.width)?;
    let manner = Manner {
        releases: flags & manner::RELEASE != 0,
        is_synchronous: flags & manner::SYNCHRONOUS != 0,
    };
    if let Some(base) = outgoing.dropped_view {
        process.views.unmap(&process.memory, base)?;
    }
    let Some(id) = header.known_id() else {
        let made = port.send(sender()?, manner, outgoing.parcel)?;
        sent.tell_number(&made.message, attributes)?;
        return Ok(Some(made));
    };
    if outgoing.drops_received {
        process.views.release(&process.memory, id)?;
    }
    let Some(message) = Session::current().messages.get(id) else {
        return if outgoing.drops_received || header.is_datagram() {
            Ok(None)
        } else {
            Err(NtStatus::INVALID_MESSAGE)
        };
    };
    port.reply(&message, manner, outgoing.parcel).map(Some)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn send_wait_receive(
    port: Handle,
    flags: u32,
    sent: User<u8>,
    sent_attributes: User<u8>,
    received: User<u8>,
    received_len: User<u64>,
    received_attributes: User<u8>,
    timeout: User<i64>,
) -> Reply {
    let object = Process::current().handles.get(port)?;
    let port = match &*object {
        Object::Port(port) => port,
        Object::SubsystemPort if sent.address() == received.address() => {
            csr::call(sent.cast::<MessageHeader>())?;
            return DONE;
        }
        Object::SubsystemPort => return Err(NtStatus::INVALID_PARAMETER),
        _ => return Err(NtStatus::OBJECT_TYPE_MISMATCH),
    };
    let deadline = deadline(timeout)?;
    let (sent, received) = (MessageAt::new(sent, flags), MessageAt::new(received, flags));
    let answered = match sent.given() {
        Some(sent) => send(port, flags, sent, sent_attributes)?,
        None => None,
    };
    if flags & manner::SYNCHRONOUS != 0 {
        let delivery = answered
            .ok_or(NtStatus::INVALID_PARAMETER)?
            .wait(deadline)?;
        let total = received.total_from_kernel(delivery.message.total_len());
        if let Some(len) = received_len.given()
            && len.read()? < total as u64
        {
            len.write(total as u64)?;
            return Err(NtStatus::BUFFER_TOO_SMALL);
        }
        hand_over(&delivery, received, received_len, received_attributes)?;
        return DONE;
    }
    if received.given().is_none() {
        return DONE;
    }
    let limit = match received_len.given() {
        Some(len) => received.total_to_kernel(len.read()? as usize),
        None => port.message_len(),
    };
    let only_takes = port.is_waited_for() && timeout.given().is_none();
    let deadline = if only_takes { Deadline::PAST } else { deadline };
    match port.receive(limit, deadline) {
        Ok(Some(delivery)) => {
            hand_over(&delivery, received, received_len, received_attributes)?;
            DONE
        }
        Ok(None) if only_takes => Err(NtStatus::UNSUCCESSFUL),
        Ok(None) => Ok(NtStatus::TIMEOUT),
        Err(Oversized(len)) => {
            if let Some(received_len) = received_len.given() {
                received_len.write(received.total_from_kernel(len) as u64)?;
            }
            Err(NtStatus::BUFFER_TOO_SMALL)
        }
    }
}

pub(super) fn send_deferred(port: Handle, flags: u32, message: u64) -> Result<(), NtStatus> {
    let port = port_of(port)?;
    if let Err(status) = send(
        &port,
        flags,
        MessageAt::new(User::new(message), flags),
        User::new(0),
    ) {
        tracing::debug!(%status, "failed to send deferred message");
    }
    Ok(())
}

pub(super) fn create_port(
    handle: User<Handle>,
    attributes: User<ObjectAttributes>,
    port_attributes: User<u8>,
) -> Reply {
    let limits = limits(port_attributes)?;
    create(handle, PORT_ACCESS, attributes, |_| {
        Ok(Object::Port(Port::listen(limits)))
    })
}

pub(super) fn listener(name: &Name) -> Result<Arc<Object>, NtStatus> {
    let session = Session::current();
    let object = match session.namespace.open(name) {
        Err(NtStatus::OBJECT_NAME_NOT_FOUND) if name.is_made_by_part() => session
            .parts
            .wait_for(|| session.namespace.open(name).ok())
            .ok_or(NtStatus::OBJECT_NAME_NOT_FOUND)?,
        object => object?,
    };
    if Process::current().session() != 0 {
        session.parts.wait_until_ready(&name.path)?;
    }
    if object.expect_port()?.role() != Role::Listener {
        return Err(NtStatus::OBJECT_TYPE_MISMATCH);
    }
    Ok(object)
}

struct Connecting {
    handle: User<Handle>,
    name: Name,
    port_attributes: User<u8>,
    flags: u32,
    message: User<u8>,
    message_len: User<u64>,
    sent_attributes: User<u8>,
    received_attributes: User<u8>,
    timeout: User<i64>,
}

impl Connecting {
    fn run(self) -> Reply {
        let process = Process::current();
        let object = listener(&self.name)
            .inspect_err(|status| tracing::debug!(name = self.name.path, %status, "no port"))?;
        let listener = object.expect_port()?;
        let message = MessageAt::new(self.message, self.flags);
        let parcel = match message.given() {
            Some(message) => {
                let data = message.read_data(&message.read()?)?;
                outgoing(data, self.sent_attributes, message.width)?.parcel
            }
            None => Parcel::default(),
        };
        let deadline = deadline(self.timeout)?;
        let waits = self.flags & manner::SYNCHRONOUS != 0;
        let port = Port::client_of(listener, limits(self.port_attributes)?);
        let request = port.ask(sender()?, parcel, waits);
        if waits {
            let answer = request.wait(deadline)?;
            if let Some(message) = message.given() {
                hand_over(&answer, message, self.message_len, self.received_attributes)?;
            }
        }
        let object = Arc::new(Object::Port(port));
        self.handle
            .write(process.handles.insert(object, PORT_ACCESS, false))?;
        DONE
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn connect_port(
    handle: User<Handle>,
    name: User<UnicodeString>,
    _attributes: User<ObjectAttributes>,
    port_attributes: User<u8>,
    flags: u32,
    _server: u64,
    message: User<u8>,
    message_len: User<u64>,
    sent_attributes: User<u8>,
    received_attributes: User<u8>,
    timeout: User<i64>,
) -> Reply {
    Connecting {
        handle,
        name: Name::absolute(read_text(name)?),
        port_attributes,
        flags,
        message,
        message_len,
        sent_attributes,
        received_attributes,
        timeout,
    }
    .run()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn connect_port_extended(
    handle: User<Handle>,
    name: User<ObjectAttributes>,
    _attributes: User<ObjectAttributes>,
    port_attributes: User<u8>,
    flags: u32,
    _requirements: u64,
    message: User<u8>,
    message_len: User<u64>,
    sent_attributes: User<u8>,
    received_attributes: User<u8>,
    timeout: User<i64>,
) -> Reply {
    Connecting {
        handle,
        name: Name::read(name)?,
        port_attributes,
        flags,
        message,
        message_len,
        sent_attributes,
        received_attributes,
        timeout,
    }
    .run()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn accept_connection(
    handle: User<Handle>,
    listener: Handle,
    flags: u32,
    _attributes: User<ObjectAttributes>,
    port_attributes: User<u8>,
    context: u64,
    request: User<u8>,
    request_attributes: User<u8>,
    Flag(does_accept): Flag,
) -> Reply {
    let listener = port_of(listener)?;
    let request = MessageAt::new(request, flags);
    let header = request.read()?;
    let message = Session::current()
        .messages
        .get(header.id)
        .ok_or(NtStatus::INVALID_MESSAGE)?;
    if !does_accept {
        Port::refuse(&message);
        return DONE;
    }
    let parcel = outgoing(
        request.read_data(&header)?,
        request_attributes,
        request.width,
    )?
    .parcel;
    let limits = limits(port_attributes)?;
    let port = listener.make_server(&message, limits, context)?;
    let object = Arc::new(Object::Port(port));
    let made = Process::current()
        .handles
        .insert(object, PORT_ACCESS, false);
    request.width.write(handle.address(), made.0)?;
    Port::confirm(&message, parcel);
    DONE
}

pub(super) fn disconnect(port: Handle, _flags: u32) -> Reply {
    port_of(port)?.disconnect();
    DONE
}

pub(super) fn cancel_message(_port: Handle, _flags: u32, context: User<u8>) -> Reply {
    let id = number_in_context(context)?;
    let message = Session::current().messages.get(id);
    message.ok_or(NtStatus::INVALID_MESSAGE)?.cancel();
    DONE
}

pub(super) fn query(
    port: Handle,
    class: u32,
    to: User<u8>,
    len: u32,
    returned: User<u32>,
) -> Reply {
    const BASIC: u32 = 0;
    const CONNECTED_SID: u32 = 3;
    const SERVER: u32 = 4;
    const WAIT_FOR_REFERENCES: u32 = 11;
    const SERVER_SESSION: u32 = 12;
    const SESSION: u32 = 1;
    let fields = match class {
        BASIC => {
            let port = port_of(port)?;
            Fields::default()
                .half(port.flags())
                .half(port.sequence())
                .word(port.context())
        }
        CONNECTED_SID => {
            let wanted = to.read_all(len as usize)?;
            let (_, server) = port_of(port)?.peer()?.maker();
            let server = server.expect::<Token>()?.user().to_bytes();
            return if wanted.starts_with(&server) {
                DONE
            } else {
                Err(NtStatus::SERVER_SID_MISMATCH)
            };
        }
        SERVER => Fields::default()
            .byte(0)
            .word(0)
            .short(0)
            .short(0)
            .half(0)
            .word(0),
        WAIT_FOR_REFERENCES => return DONE,
        SERVER_SESSION => {
            let (server, _) = port_of(port)?.peer()?.maker();
            Fields::default().half(SESSION).half(server)
        }
        class => {
            tracing::debug!(class, "unknown port information");
            return Err(NtStatus::INVALID_INFO_CLASS);
        }
    };
    fields.reply(to, len, returned)
}

pub(super) fn set(port: Handle, class: u32, from: User<u8>, _len: u32) -> Reply {
    const ATTRIBUTES: u32 = 1;
    const COMPLETION_PORT: u32 = 2;
    const MESSAGE_ZONE: u32 = 5;
    const COMPLETION_LIST: u32 = 6;
    let port = port_of(port)?;
    match class {
        ATTRIBUTES => port.set_flags(from.cast().read()?),
        COMPLETION_PORT => {
            let [key, completion] = from.cast::<[u64; 2]>().read()?;
            let completion = Process::current().handles.get(Handle(completion))?;
            port.report_to(completion, key)?;
        }
        MESSAGE_ZONE => {}
        COMPLETION_LIST => return Err(NtStatus::NOT_SUPPORTED),
        class => {
            tracing::debug!(class, "unknown port setting");
            return Err(NtStatus::INVALID_INFO_CLASS);
        }
    }
    DONE
}

pub(super) fn query_message(
    port: Handle,
    message: User<u8>,
    class: u32,
    to: User<u8>,
    len: u32,
    returned: User<u32>,
) -> Reply {
    const SENDER_SID: u32 = 0;
    const TOKEN_MODIFIED: u32 = 1;
    const DIRECT_STATUS: u32 = 2;
    const HANDLE: u32 = 3;
    let token = sender_token(port, message)?;
    let token = token.expect::<Token>()?;
    let fields = match class {
        SENDER_SID => {
            let sid = token.user().to_bytes();
            if let Some(returned) = returned.given() {
                returned.write(sid.len() as u32)?;
            }
            if (len as usize) < sid.len() {
                return Err(NtStatus::BUFFER_TOO_SMALL);
            }
            to.write_all(&sid)?;
            return DONE;
        }
        TOKEN_MODIFIED => Fields::default().word(token.modified()),
        DIRECT_STATUS => return DONE,
        HANDLE => {
            let process = Process::current();
            let index = to.cast::<u32>().read()?;
            let sent = process
                .views
                .object_of(MessageAt::known(message)?.read()?.id, index as usize)
                .ok_or(NtStatus::INVALID_PARAMETER)?;
            let kind = sent.object.attached_kind();
            let handle = process.handles.insert(sent.object, sent.access, false);
            Fields::default()
                .half(index)
                .half(0)
                .half(handle.0 as u32)
                .half(kind)
                .half(sent.access)
        }
        class => {
            tracing::debug!(class, "unknown message information");
            return Err(NtStatus::INVALID_INFO_CLASS);
        }
    };
    fields.reply(to, len, returned)
}

pub(super) fn create_port_section(
    port: Handle,
    _flags: u32,
    section: Handle,
    len: u64,
    made: User<u64>,
    actual_len: User<u64>,
) -> Reply {
    const PAGE_LEN: u64 = 0x1000;
    let port = port_of(port)?;
    let len = len.next_multiple_of(PAGE_LEN);
    let object = if section.is_null() {
        Arc::new(Object::Section(Section::anonymous(len)?))
    } else {
        Process::current().handles.get(section)?
    };
    let section = PortSection::new(object, len)?;
    made.write(section.handle)?;
    actual_len.write(len)?;
    port.sections.lock().push(section);
    DONE
}

pub(super) fn delete_port_section(port: Handle, _flags: u32, section: u64) -> Reply {
    port_of(port)?
        .sections
        .lock()
        .retain(|known| known.handle != section);
    DONE
}

pub(super) fn create_section_view(port: Handle, _flags: u32, view: User<[u64; 4]>) -> Reply {
    let port = port_of(port)?;
    let [flags, handle, _, len] = view.read()?;
    let section = port
        .sections
        .lock()
        .iter()
        .find(|section| section.handle == handle)
        .cloned()
        .ok_or(NtStatus::INVALID_PARAMETER)?;
    let region = section.region(len)?;
    let len = region.len;
    let process = Process::current();
    let base = process.views.map(&process.memory, region)?;
    view.write([flags, handle, base, len])?;
    DONE
}

pub(super) fn delete_section_view(port: Handle, _flags: u32, base: u64) -> Reply {
    port_of(port)?;
    let process = Process::current();
    process.views.unmap(&process.memory, base)?;
    DONE
}

pub(super) fn create_reserve(port: Handle, _flags: u32, _len: u64, made: User<u32>) -> Reply {
    const RESERVED: u32 = 0x8000_0000;
    port_of(port)?;
    made.write(RESERVED | 1)?;
    DONE
}

pub(super) fn delete_reserve(port: Handle, _flags: u32, _reserve: u32) -> Reply {
    port_of(port)?;
    DONE
}

pub(super) fn create_security_context(port: Handle, _flags: u32, context: User<u8>) -> Reply {
    const HANDLE_AT: usize = 0x10;
    const CONTEXT: u64 = 0x10;
    port_of(port)?;
    context.byte_offset(HANDLE_AT).cast().write(CONTEXT)?;
    DONE
}

pub(super) fn delete_security_context(port: Handle, _flags: u32, _context: u64) -> Reply {
    port_of(port)?;
    DONE
}

fn sender_token(port: Handle, message: User<u8>) -> Result<Arc<Object>, NtStatus> {
    let port = port_of(port)?;
    let header = MessageAt::known(message)?.read()?;
    if let Some(message) = Session::current().messages.get(header.id) {
        return Ok(message.sender_token());
    }
    match Session::current().process(header.client.process as u32) {
        Some(sender) => Ok(sender.token()),
        None => Ok(port.peer()?.maker().1),
    }
}

pub(super) fn impersonate(port: Handle, message: User<u8>, _flags: u64) -> Reply {
    let sender = sender_token(port, message)?;
    let token = sender
        .expect::<Token>()?
        .duplicate(TokenKind::Impersonation(IMPERSONATES));
    let token = Arc::new(Object::Token(token));
    Process::current()
        .threads
        .current()?
        .impersonate(Some(token));
    DONE
}

fn sender_of(port: Handle, message: User<u8>) -> Result<ClientId, NtStatus> {
    port_of(port)?;
    Ok(MessageAt::known(message)?.read()?.client)
}

pub(super) fn open_sender_process(
    handle: User<Handle>,
    port: Handle,
    message: User<u8>,
    _flags: u32,
    access: u32,
    _attributes: User<ObjectAttributes>,
) -> Reply {
    let client = sender_of(port, message)?;
    let process = Session::current()
        .process(client.process as u32)
        .ok_or(NtStatus::INVALID_CID)?;
    let object = Arc::new(Object::Process(process));
    handle.write(Process::current().handles.insert(object, access, false))?;
    DONE
}

pub(super) fn open_sender_thread(
    handle: User<Handle>,
    port: Handle,
    message: User<u8>,
    _flags: u32,
    access: u32,
    _attributes: User<ObjectAttributes>,
) -> Reply {
    let client = sender_of(port, message)?;
    let thread = Session::current()
        .thread(client.thread as u32)
        .ok_or(NtStatus::INVALID_CID)?;
    let object = Arc::new(Object::Thread(thread));
    handle.write(Process::current().handles.insert(object, access, false))?;
    DONE
}
