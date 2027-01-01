use std::sync::Arc;

use rikka_nt_abi::{Handle, NtStatus};
use rikka_nt_kernel::function_table;
use rikka_nt_kernel::subsystem::{
    Library, LibraryFunction, Long, Operation, User, Width, channel_number, close_handle,
    open_channel,
};
use rikka_nt_shared::Private;

use crate::connection::Connection;
use crate::exchange::{Exchange, Outcome, Sending, settle};
use crate::fields::{Reader, Writer};
use crate::queue::Queue;
use crate::{code, request, response, routes};

/// What `httpapi.dll` leaves to this crate.
#[must_use]
pub fn http_library() -> Library {
    const NAME: &str = "rikkahttp.dll";
    let functions = function_table! {
        HttpInitialize => initialize,
        HttpTerminate => terminate,
        HttpIsFeatureSupported => is_feature_supported,
        HttpCreateHttpHandle => create_handle,
        HttpCreateRequestQueue => create_queue,
        HttpCloseRequestQueue => close_queue,
        HttpShutdownRequestQueue => shut_queue,
        HttpQueryRequestQueueProperty => query_queue,
        HttpSetRequestQueueProperty => set_queue,
        HttpCreateServerSession => create_session,
        HttpCloseServerSession => close_session,
        HttpQueryServerSessionProperty => query_session,
        HttpSetServerSessionProperty => set_session,
        HttpCreateUrlGroup => create_group,
        HttpCloseUrlGroup => close_group,
        HttpQueryUrlGroupProperty => query_group,
        HttpSetUrlGroupProperty => set_group,
        HttpAddUrl => add_url,
        HttpRemoveUrl => remove_url,
        HttpAddUrlToUrlGroup => add_url_to_group,
        HttpRemoveUrlFromUrlGroup => remove_url_from_group,
        HttpReceiveHttpRequest => receive_request,
        HttpReceiveRequestEntityBody => receive_body,
        HttpSendHttpResponse => send_response,
        HttpSendResponseEntityBody => send_body,
        HttpCancelHttpRequest => cancel_request,
        HttpWaitForDisconnect => wait_for_disconnect,
        HttpWaitForDisconnectEx => wait_for_disconnect_with_reserved,
        HttpFlushResponseCache => flush_cache,
    };
    let exports = (1..)
        .zip(functions)
        .map(|(ordinal, function)| LibraryFunction {
            name: Some(function.name),
            ordinal,
            function: *function,
        });
    Library {
        name: NAME,
        exports: exports.collect(),
        imports: Vec::new(),
        version: None,
    }
}

mod property {
    pub(super) const QUEUE_LENGTH: u32 = 4;
    pub(super) const STATE: u32 = 5;
    pub(super) const BINDING: u32 = 7;
}

fn done(result: Result<(), u32>) -> u32 {
    result.err().unwrap_or(code::SUCCESS)
}

fn of_status(status: NtStatus) -> u32 {
    code::of_status(status)
}

fn is_known(version: u32) -> bool {
    matches!(version & 0xffff, 1 | 2)
}

fn queue_of(handle: Handle) -> Result<(u64, Arc<Queue>), u32> {
    let number = channel_number(handle).map_err(|_| code::INVALID_HANDLE)?;
    let queue = routes::queue(number).ok_or(code::INVALID_HANDLE)?;
    Ok((number, queue))
}

fn initialize(version: u32, _flags: u32, _reserved: u64) -> u32 {
    if is_known(version) {
        code::SUCCESS
    } else {
        code::REVISION_MISMATCH
    }
}

fn terminate(_flags: u32, _reserved: u64) -> u32 {
    code::SUCCESS
}

fn is_feature_supported(_feature: u32) -> u32 {
    0
}

fn give_queue(to: u64) -> u32 {
    let _private = Private::enter();
    let handle = open_channel(routes::open_queue(), routes::close_queue);
    let given = Width::of_process().write(to, handle.0);
    if let Err(status) = given {
        let _ = close_handle(handle);
        return of_status(status);
    }
    code::SUCCESS
}

fn create_handle(to: u64, _reserved: u32) -> u32 {
    give_queue(to)
}

fn create_queue(version: u32, _name: u64, _security: u64, flags: u32, to: u64) -> u32 {
    const OPENS_EXISTING: u32 = 1;
    if !is_known(version) {
        return code::REVISION_MISMATCH;
    }
    if flags & OPENS_EXISTING != 0 {
        return code::FILE_NOT_FOUND;
    }
    give_queue(to)
}

fn close_queue(handle: Handle) -> u32 {
    let _private = Private::enter();
    done(queue_of(handle).and_then(|_| close_handle(handle).map_err(of_status)))
}

fn shut_queue(handle: Handle) -> u32 {
    let _private = Private::enter();
    done(queue_of(handle).map(|(_, queue)| queue.shut()))
}

fn give(bytes: &[u8], to: User<u8>, room: u32, len_to: User<u32>) -> Result<(), u32> {
    if let Some(len_to) = len_to.given() {
        len_to.write(bytes.len() as u32).map_err(of_status)?;
    }
    if bytes.len() > room as usize {
        return Err(code::INSUFFICIENT_BUFFER);
    }
    to.write_all(bytes).map_err(of_status)
}

fn word_at(from: u64, len: u32) -> Result<u32, u32> {
    if len < size_of::<u32>() as u32 {
        return Err(code::INVALID_PARAMETER);
    }
    User::new(from).read().map_err(of_status)
}

fn query_queue(
    handle: Handle,
    property: u32,
    to: User<u8>,
    room: u32,
    _reserved: u32,
    len_to: User<u32>,
    _also_reserved: u64,
) -> u32 {
    let _private = Private::enter();
    done(queue_of(handle).and_then(|(_, queue)| match property {
        property::QUEUE_LENGTH => give(&queue.limit().to_le_bytes(), to, room, len_to),
        property::STATE => give(&0u32.to_le_bytes(), to, room, len_to),
        _ => Err(code::NOT_SUPPORTED),
    }))
}

fn set_queue(
    handle: Handle,
    property: u32,
    from: u64,
    len: u32,
    _reserved: u32,
    _also_reserved: u64,
) -> u32 {
    let _private = Private::enter();
    done(queue_of(handle).and_then(|(_, queue)| {
        if property == property::QUEUE_LENGTH {
            queue.set_limit(word_at(from, len)?);
        }
        Ok(())
    }))
}

fn create_session(version: u32, to: User<u64>, _reserved: u32) -> u32 {
    let _private = Private::enter();
    if !is_known(version) {
        return code::REVISION_MISMATCH;
    }
    done(to.write(routes::open_session()).map_err(of_status))
}

fn close_session(Long(session): Long) -> u32 {
    let _private = Private::enter();
    done(routes::close_session(session))
}

fn query_session(
    Long(session): Long,
    property: u32,
    to: User<u8>,
    room: u32,
    len_to: User<u32>,
) -> u32 {
    let _private = Private::enter();
    done(match property {
        _ if !routes::has_session(session) => Err(code::INVALID_PARAMETER),
        property::STATE => give(&state_bytes(true), to, room, len_to),
        _ => Err(code::NOT_SUPPORTED),
    })
}

fn set_session(Long(session): Long, property: u32, _from: u64, _len: u32) -> u32 {
    let _private = Private::enter();
    if !routes::has_session(session) {
        return code::INVALID_PARAMETER;
    }
    tracing::debug!(property, "property of HTTP sessions not followed");
    code::SUCCESS
}

fn create_group(Long(session): Long, to: User<u64>, _reserved: u32) -> u32 {
    let _private = Private::enter();
    done(routes::open_group(session).and_then(|group| to.write(group).map_err(of_status)))
}

fn close_group(Long(group): Long) -> u32 {
    let _private = Private::enter();
    done(routes::close_group(group))
}

fn state_bytes(is_enabled: bool) -> Vec<u8> {
    const IS_PRESENT: u32 = 1;
    let mut to = Writer::new(Width::of_process());
    to.word(IS_PRESENT);
    to.word((!is_enabled).into());
    to.bytes
}

fn query_group(
    Long(group): Long,
    property: u32,
    to: User<u8>,
    room: u32,
    len_to: User<u32>,
) -> u32 {
    let _private = Private::enter();
    done(match property {
        property::STATE => routes::is_enabled(group)
            .and_then(|is_enabled| give(&state_bytes(is_enabled), to, room, len_to)),
        _ if !routes::has_group(group) => Err(code::INVALID_PARAMETER),
        _ => Err(code::NOT_SUPPORTED),
    })
}

fn set_group(Long(group): Long, property: u32, from: u64, _len: u32) -> u32 {
    let _private = Private::enter();
    let mut from = Reader::new(Width::of_process(), from);
    done(match property {
        property::BINDING => from
            .word()
            .and_then(|flags| Ok((flags, from.pointer()?)))
            .map_err(of_status)
            .and_then(|(flags, handle)| {
                let is_present = flags & 1 != 0;
                let queue = is_present.then(|| queue_of(Handle(handle))).transpose()?;
                routes::bind_group(group, queue.map(|(number, _)| number))
            }),
        property::STATE => from
            .word()
            .and_then(|_| from.word())
            .map_err(of_status)
            .and_then(|state| routes::enable_group(group, state == 0)),
        _ if !routes::has_group(group) => Err(code::INVALID_PARAMETER),
        _ => {
            tracing::debug!(property, "property of URL groups not followed");
            Ok(())
        }
    })
}

fn with_url(url: User<u16>, change: impl FnOnce(&str) -> Result<(), u32>) -> u32 {
    done(
        url.read_text()
            .map_err(of_status)
            .and_then(|url| change(&url)),
    )
}

fn add_url(handle: Handle, url: User<u16>, _reserved: u64) -> u32 {
    let _private = Private::enter();
    with_url(url, |url| routes::add_to_queue(queue_of(handle)?.0, url))
}

fn remove_url(handle: Handle, url: User<u16>) -> u32 {
    let _private = Private::enter();
    with_url(url, |url| routes::remove(queue_of(handle)?.0, Some(url)))
}

fn add_url_to_group(Long(group): Long, url: User<u16>, Long(context): Long, _reserved: u32) -> u32 {
    let _private = Private::enter();
    with_url(url, |url| routes::add(group, url, context))
}

fn remove_url_from_group(Long(group): Long, url: User<u16>, flags: u32) -> u32 {
    const ALL: u32 = 1;
    let _private = Private::enter();
    if flags & ALL != 0 {
        done(routes::remove(group, None))
    } else {
        with_url(url, |url| routes::remove(group, Some(url)))
    }
}

struct Call {
    handle: Handle,
    overlapped: u64,
    to: u64,
    len: u32,
    moved_to: u64,
}

impl Call {
    fn run(self, start: impl FnOnce(&Queue, &Operation) -> Result<Option<Outcome>, u32>) -> u32 {
        let _private = Private::enter();
        let started = queue_of(self.handle).and_then(|(_, queue)| {
            let len = self.len as usize;
            let operation =
                Operation::start(self.handle, self.overlapped, self.to, len).map_err(of_status)?;
            let outcome = start(&queue, &operation)?;
            Ok(settle(&operation, outcome, self.moved_to))
        });
        started.unwrap_or_else(|code| code)
    }
}

fn exchange_of(queue: &Queue, number: u64) -> Result<Arc<Exchange>, u32> {
    queue.find(number).ok_or(code::CONNECTION_INVALID)
}

fn receive_request(
    handle: Handle,
    Long(number): Long,
    _flags: u32,
    to: u64,
    len: u32,
    moved_to: u64,
    overlapped: u64,
) -> u32 {
    if (len as usize) < request::fixed_len(Width::of_process()) {
        return code::INSUFFICIENT_BUFFER;
    }
    let call = Call {
        handle,
        overlapped,
        to,
        len,
        moved_to,
    };
    call.run(|queue, operation| Ok(queue.receive(operation, number)))
}

fn receive_body(
    handle: Handle,
    Long(number): Long,
    flags: u32,
    to: u64,
    len: u32,
    moved_to: u64,
    overlapped: u64,
) -> u32 {
    const FILLS: u32 = 1;
    if len == 0 {
        return code::INVALID_PARAMETER;
    }
    let call = Call {
        handle,
        overlapped,
        to,
        len,
        moved_to,
    };
    call.run(|queue, operation| {
        Ok(exchange_of(queue, number)?.read_body(operation, flags & FILLS != 0))
    })
}

fn sending(handle: Handle, overlapped: u64, moved_to: u64) -> Call {
    Call {
        handle,
        overlapped,
        to: 0,
        len: 0,
        moved_to,
    }
}

#[allow(clippy::too_many_arguments)]
fn send_response(
    handle: Handle,
    Long(number): Long,
    flags: u32,
    response: u64,
    _cache_policy: u64,
    moved_to: u64,
    _reserved: u64,
    _also_reserved: u32,
    overlapped: u64,
    _log: u64,
) -> u32 {
    sending(handle, overlapped, moved_to).run(|queue, operation| {
        let exchange = exchange_of(queue, number)?;
        let (answer, pieces) = response::read(Width::of_process(), response).map_err(of_status)?;
        Ok(exchange.answer(answer, pieces, Sending::of(flags), operation))
    })
}

#[allow(clippy::too_many_arguments)]
fn send_body(
    handle: Handle,
    Long(number): Long,
    flags: u32,
    count: u16,
    pieces: u64,
    moved_to: u64,
    _reserved: u64,
    _also_reserved: u32,
    overlapped: u64,
    _log: u64,
) -> u32 {
    sending(handle, overlapped, moved_to).run(|queue, operation| {
        let exchange = exchange_of(queue, number)?;
        let pieces = response::pieces_at(Width::of_process(), pieces, count).map_err(of_status)?;
        Ok(exchange.go_on(pieces, Sending::of(flags), operation))
    })
}

fn cancel_request(handle: Handle, Long(number): Long, overlapped: u64) -> u32 {
    sending(handle, overlapped, 0).run(|queue, _| {
        exchange_of(queue, number)?.abort();
        Ok(Some(Outcome::only(NtStatus::SUCCESS)))
    })
}

fn wait_for_disconnect(handle: Handle, Long(connection): Long, overlapped: u64) -> u32 {
    sending(handle, overlapped, 0).run(|_, operation| {
        let connection = Connection::find(connection).ok_or(code::CONNECTION_INVALID)?;
        Ok(connection.when_gone(operation))
    })
}

fn wait_for_disconnect_with_reserved(
    handle: Handle,
    connection: Long,
    _reserved: u32,
    overlapped: u64,
) -> u32 {
    wait_for_disconnect(handle, connection, overlapped)
}

fn flush_cache(_handle: Handle, _url: u64, _flags: u32, _overlapped: u64) -> u32 {
    code::SUCCESS
}
