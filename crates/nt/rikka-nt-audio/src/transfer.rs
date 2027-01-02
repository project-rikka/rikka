use std::sync::Arc;

use rikka_nt_com::{Guid, HResult, Interface, status_of, this};
use rikka_nt_kernel::function_table;
use rikka_nt_kernel::subsystem::{User, Width};
use rikka_nt_shared::Mutex;

use crate::result::{
    BUFFER_EMPTY, BUFFER_OPERATION_PENDING, BUFFER_TOO_LARGE, DEVICE_INVALIDATED, INVALID_SIZE,
    OUT_OF_ORDER,
};
use crate::session::Voice;

const RENDER_CLIENT: Interface = Interface {
    id: Guid::new("f294acfc-3146-4483-a7bf-addca7c260e2"),
    extends: &[],
    methods: || {
        function_table! {
            GetBuffer => room,
            ReleaseBuffer => commit,
        }
        .to_vec()
    },
};

const CAPTURE_CLIENT: Interface = Interface {
    id: Guid::new("c8adbd64-e71e-48a0-a4de-185c395cd317"),
    extends: &[],
    methods: || {
        function_table! {
            GetBuffer => packet,
            ReleaseBuffer => consume,
            GetNextPacketSize => packet_len,
        }
        .to_vec()
    },
};

#[derive(Debug)]
pub(crate) struct Render {
    voice: Arc<Voice>,
    asked: Mutex<Option<u32>>,
}

#[derive(Debug)]
pub(crate) struct Capture {
    voice: Arc<Voice>,
    asked: Mutex<Option<u32>>,
}

sound_class!(Render: RENDER_CLIENT);
sound_class!(Capture: CAPTURE_CLIENT);

impl Render {
    pub(crate) const ID: Guid = RENDER_CLIENT.id;

    pub(crate) fn new(voice: Arc<Voice>) -> Arc<Self> {
        let asked = Mutex::default();
        Arc::new(Self { voice, asked })
    }
}

impl Capture {
    pub(crate) const ID: Guid = CAPTURE_CLIENT.id;

    pub(crate) fn new(voice: Arc<Voice>) -> Arc<Self> {
        let asked = Mutex::default();
        Arc::new(Self { voice, asked })
    }
}

fn room(client: u64, count: u32, to: User<u64>) -> u32 {
    let done = || {
        let client = this::<Render>(client)?;
        let shared = &client.voice.shared;
        let mut asked = client.asked.lock();
        if shared.is_lost() {
            return Err(DEVICE_INVALIDATED);
        }
        if asked.is_some() {
            return Err(OUT_OF_ORDER);
        }
        if count > shared.capacity - shared.filled() {
            return Err(BUFFER_TOO_LARGE);
        }
        Width::of_process().write(to.address(), shared.room())?;
        *asked = Some(count).filter(|count| *count > 0);
        Ok(HResult::OK)
    };
    status_of(done())
}

fn commit(client: u64, count: u32, flags: u32) -> u32 {
    const IS_SILENT: u32 = 2;
    let done = || {
        let client = this::<Render>(client)?;
        let mut asked = client.asked.lock();
        if count == 0 {
            *asked = None;
            return Ok(HResult::OK);
        }
        let room = asked.take().ok_or(OUT_OF_ORDER)?;
        if count > room {
            *asked = Some(room);
            return Err(INVALID_SIZE);
        }
        let shared = &client.voice.shared;
        if flags & IS_SILENT != 0 {
            let len = count as usize * shared.format.frame_len();
            let silence = vec![shared.format.sample.silence(); len];
            User::new(shared.room()).write_all(&silence)?;
        }
        shared.commit(count);
        Ok(HResult::OK)
    };
    status_of(done())
}

fn next_packet(client: &Capture) -> u32 {
    let shared = &client.voice.shared;
    let filled = shared.filled();
    if filled < shared.period {
        return 0;
    }
    shared.period
}

fn packet(
    client: u64,
    to: User<u64>,
    count: User<u32>,
    flags: User<u32>,
    position: User<u64>,
    time: User<u64>,
) -> u32 {
    const TICKS_PER_SECOND: u64 = 10_000_000;
    let done = || {
        let client = this::<Capture>(client)?;
        let shared = &client.voice.shared;
        let mut asked = client.asked.lock();
        if shared.is_lost() {
            return Err(DEVICE_INVALIDATED);
        }
        if asked.is_some() {
            return Err(OUT_OF_ORDER);
        }
        let len = next_packet(&client);
        count.write(len)?;
        flags.write(0)?;
        if len == 0 {
            Width::of_process().write(to.address(), 0)?;
            return Ok(BUFFER_EMPTY);
        }
        Width::of_process().write(to.address(), shared.waiting(len))?;
        if let Some(position) = position.given() {
            position.write(shared.taken())?;
        }
        if let Some(time) = time.given() {
            let age = u64::from(shared.filled()) + shared.delay();
            let age = age * TICKS_PER_SECOND / u64::from(shared.format.rate);
            time.write(shared.stamp().saturating_sub(age))?;
        }
        *asked = Some(len);
        Ok(HResult::OK)
    };
    status_of(done())
}

fn consume(client: u64, count: u32) -> u32 {
    let done = || {
        let client = this::<Capture>(client)?;
        let mut asked = client.asked.lock();
        let Some(len) = asked.take() else {
            return if count == 0 {
                Ok(HResult::OK)
            } else {
                Err(OUT_OF_ORDER)
            };
        };
        if count != 0 && count != len {
            *asked = Some(len);
            return Err(INVALID_SIZE);
        }
        client.voice.shared.consume(count);
        Ok(HResult::OK)
    };
    status_of(done())
}

fn packet_len(client: u64, to: User<u32>) -> u32 {
    let done = || {
        let client = this::<Capture>(client)?;
        if client.voice.shared.is_lost() {
            return Err(DEVICE_INVALIDATED);
        }
        if client.asked.lock().is_some() {
            return Err(BUFFER_OPERATION_PENDING);
        }
        to.write(next_packet(&client))?;
        Ok(HResult::OK)
    };
    status_of(done())
}
