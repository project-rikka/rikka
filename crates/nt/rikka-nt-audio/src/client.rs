use std::sync::Arc;

use rikka_nt_abi::Handle;
use rikka_nt_com::{Guid, HResult, Interface, Outcome, hand_out, status_of, this};
use rikka_nt_kernel::function_table;
use rikka_nt_kernel::subsystem::{Long, ObjectRef, User, Width, program_name};
use rikka_nt_shared::Mutex;

use crate::clock::Clock;
use crate::device::Device;
use crate::endpoint::Direction;
use crate::engine;
use crate::format::{Format, Sample};
use crate::result::{
    ALREADY_INITIALIZED, DEVICE_INVALIDATED, EVENT_NOT_EXPECTED, EVENT_NOT_SET, NOT_INITIALIZED,
    NOT_STOPPED, UNSUPPORTED_FORMAT, WRONG_ENDPOINT_TYPE,
};
use crate::session::{Session, SessionControl, SessionVolume, Voice, VoiceVolume};
use crate::stream::{Flow, Request};
use crate::text::task_memory;
use crate::transfer::{Capture, Render};

const TICKS_PER_SECOND: u64 = 10_000_000;
const PERIOD: i64 = 100_000;
const LEAST_PERIOD: i64 = 30_000;

const CLIENT_ID: Guid = Guid::new("1cb9ad4c-dbfa-4c32-b178-c2f568a703b2");
const CLIENT_2_ID: Guid = Guid::new("726778cd-f60a-4eda-82de-e47610cd78aa");
const CLIENT_3_ID: Guid = Guid::new("7ed4ee07-8e67-4cd4-8c1a-2b7a5987ad42");
pub(crate) const INTERFACES: [Guid; 3] = [CLIENT_ID, CLIENT_2_ID, CLIENT_3_ID];

const CLIENT: Interface = Interface {
    id: CLIENT_3_ID,
    extends: &[CLIENT_ID, CLIENT_2_ID],
    methods: || {
        function_table! {
            Initialize => initialize,
            GetBufferSize => buffer_len,
            GetStreamLatency => latency,
            GetCurrentPadding => padding,
            IsFormatSupported => is_supported,
            GetMixFormat => mixing_format,
            GetDevicePeriod => periods,
            Start => start,
            Stop => stop,
            Reset => reset,
            SetEventHandle => set_event,
            GetService => service,
            IsOffloadCapable => is_offloadable,
            SetClientProperties => set_properties,
            GetBufferSizeLimits => buffer_limits,
            GetSharedModeEnginePeriod => engine_periods,
            GetCurrentSharedModeEnginePeriod => engine_period,
            InitializeSharedAudioStream => initialize_shared,
        }
        .to_vec()
    },
};

#[derive(Debug)]
struct Open {
    voice: Arc<Voice>,
    len: u32,
    wants_event: bool,
}

#[derive(Debug)]
pub(crate) struct AudioClient {
    device: Device,
    open: Mutex<Option<Open>>,
}

sound_class!(AudioClient: CLIENT);

struct Wish {
    is_exclusive: bool,
    flags: u32,
    len: u64,
    period: u32,
    format: Format,
    session: Guid,
}

fn frames_in(ticks: i64, rate: u32) -> u64 {
    (ticks.max(0) as u64 * u64::from(rate)).div_ceil(TICKS_PER_SECOND)
}

fn ticks_of(frames: u64, rate: u32) -> i64 {
    (frames * TICKS_PER_SECOND / u64::from(rate)) as i64
}

impl AudioClient {
    pub(crate) fn new(device: Device) -> Self {
        Self {
            device,
            open: Mutex::default(),
        }
    }

    fn voice(&self) -> Outcome<Arc<Voice>> {
        let open = self.open.lock();
        let open = open.as_ref().ok_or(NOT_INITIALIZED)?;
        if open.voice.shared.is_lost() {
            return Err(DEVICE_INVALIDATED);
        }
        Ok(open.voice.clone())
    }

    fn initialize(&self, wish: &Wish) -> Outcome {
        const LOOPBACK: u32 = 0x2_0000;
        const EVENT: u32 = 0x4_0000;
        const CONVERTS: u32 = 0x8000_0000;
        const LONGEST: u64 = 2;
        let mut open = self.open.lock();
        if open.is_some() {
            return Err(ALREADY_INITIALIZED);
        }
        let Wish {
            is_exclusive,
            flags,
            format,
            period,
            ..
        } = *wish;
        let endpoint = &self.device.endpoint;
        let flow = match (endpoint.direction, flags & LOOPBACK != 0) {
            (Direction::Render, true) => Flow::Loopback,
            (Direction::Render, false) => Flow::Render,
            (Direction::Capture, false) => Flow::Capture,
            (Direction::Capture, true) => return Err(WRONG_ENDPOINT_TYPE),
        };
        let fits = is_exclusive || flags & CONVERTS != 0 || format.rate == endpoint.mixing.rate;
        if !fits {
            return Err(UNSUPPORTED_FORMAT);
        }
        let wants_event = flags & EVENT != 0;
        let is_doubled = is_exclusive && wants_event;
        let least = if is_doubled {
            u64::from(period)
        } else {
            2 * u64::from(period)
        };
        let most = LONGEST * u64::from(format.rate);
        let len = wish.len.clamp(least, most.max(least)) as u32;
        let request = Request {
            format,
            flow,
            capacity: if is_doubled { 2 * len } else { len },
            period: if is_doubled { len } else { period },
            waits_for: if is_doubled { len } else { 0 },
            target: (!self.device.is_default).then(|| endpoint.name.clone()),
            title: program_name(),
        };
        let (handle, shared) = engine::open(request)?;
        let session = Session::of(wish.session);
        *open = Some(Open {
            voice: Voice::new(handle, shared, session),
            len,
            wants_event,
        });
        Ok(HResult::OK)
    }
}

fn initialize(
    client: u64,
    mode: u32,
    flags: u32,
    Long(duration): Long,
    Long(period): Long,
    format: User<u8>,
    session: User<Guid>,
) -> u32 {
    const EXCLUSIVE: u32 = 1;
    let done = || {
        let format = Format::read(format)?;
        let is_exclusive = mode == EXCLUSIVE;
        let period = if is_exclusive && period != 0 {
            period as i64
        } else {
            PERIOD
        };
        this::<AudioClient>(client)?.initialize(&Wish {
            is_exclusive,
            flags,
            len: frames_in(duration as i64, format.rate),
            period: frames_in(period, format.rate) as u32,
            format,
            session: session.given().map_or(Ok(Guid::default()), User::read)?,
        })
    };
    status_of(done())
}

fn initialize_shared(
    client: u64,
    flags: u32,
    period: u32,
    format: User<u8>,
    session: User<Guid>,
) -> u32 {
    let done = || {
        this::<AudioClient>(client)?.initialize(&Wish {
            is_exclusive: false,
            flags,
            len: 0,
            period,
            format: Format::read(format)?,
            session: session.given().map_or(Ok(Guid::default()), User::read)?,
        })
    };
    status_of(done())
}

fn buffer_len(client: u64, to: User<u32>) -> u32 {
    let done = || {
        let client = this::<AudioClient>(client)?;
        let open = client.open.lock();
        to.write(open.as_ref().ok_or(NOT_INITIALIZED)?.len)?;
        Ok(HResult::OK)
    };
    status_of(done())
}

fn latency(client: u64, to: User<i64>) -> u32 {
    let done = || {
        let voice = this::<AudioClient>(client)?.voice()?;
        let shared = &voice.shared;
        let frames = shared.delay().max(shared.period.into());
        to.write(ticks_of(frames, shared.format.rate))?;
        Ok(HResult::OK)
    };
    status_of(done())
}

fn padding(client: u64, to: User<u32>) -> u32 {
    let done = || {
        to.write(this::<AudioClient>(client)?.voice()?.shared.filled())?;
        Ok(HResult::OK)
    };
    status_of(done())
}

fn give_format(format: Format, to: User<u64>) -> Outcome {
    Width::of_process().write(to.address(), task_memory(&format.to_bytes())?)?;
    Ok(HResult::OK)
}

fn is_supported(client: u64, mode: u32, format: User<u8>, closest: User<u64>) -> u32 {
    const EXCLUSIVE: u32 = 1;
    let done = || {
        let client = this::<AudioClient>(client)?;
        let mixing = client.device.endpoint.mixing;
        let format = Format::read(format);
        if let Some(closest) = closest.given() {
            Width::of_process().write(closest.address(), 0)?;
        }
        if mode == EXCLUSIVE {
            let format = format?;
            let is_plain = !matches!(format.sample, Sample::Byte | Sample::Double);
            return if is_plain && format.channels <= mixing.channels {
                Ok(HResult::OK)
            } else {
                Err(UNSUPPORTED_FORMAT)
            };
        }
        match format {
            Ok(format) if format.rate == mixing.rate => Ok(HResult::OK),
            Err(HResult::POINTER) => Err(HResult::POINTER),
            _ => {
                let closest = closest.given().ok_or(UNSUPPORTED_FORMAT)?;
                give_format(mixing, closest)?;
                Ok(HResult::FALSE)
            }
        }
    };
    status_of(done())
}

fn mixing_format(client: u64, to: User<u64>) -> u32 {
    let done = || give_format(this::<AudioClient>(client)?.device.endpoint.mixing, to);
    status_of(done())
}

fn periods(_client: u64, default: User<i64>, least: User<i64>) -> u32 {
    let done = || {
        for (to, period) in [(default, PERIOD), (least, LEAST_PERIOD)] {
            if let Some(to) = to.given() {
                to.write(period)?;
            }
        }
        Ok(HResult::OK)
    };
    status_of(done())
}

fn start(client: u64) -> u32 {
    let done = || {
        let client = this::<AudioClient>(client)?;
        let voice = client.voice()?;
        let wants_event = client
            .open
            .lock()
            .as_ref()
            .is_some_and(|open| open.wants_event);
        if wants_event && voice.shared.event.get().is_none() {
            return Err(EVENT_NOT_SET);
        }
        if voice.shared.is_running() {
            return Err(NOT_STOPPED);
        }
        voice.shared.set_running(true);
        voice.handle.set_active(true);
        Ok(HResult::OK)
    };
    status_of(done())
}

fn stop(client: u64) -> u32 {
    let done = || {
        let voice = this::<AudioClient>(client)?.voice()?;
        if !voice.shared.is_running() {
            return Ok(HResult::FALSE);
        }
        voice.shared.set_running(false);
        voice.handle.set_active(false);
        Ok(HResult::OK)
    };
    status_of(done())
}

fn reset(client: u64) -> u32 {
    let done = || {
        let voice = this::<AudioClient>(client)?.voice()?;
        if voice.shared.is_running() {
            return Err(NOT_STOPPED);
        }
        voice.shared.reset();
        Ok(HResult::OK)
    };
    status_of(done())
}

fn set_event(client: u64, event: Handle) -> u32 {
    let done = || {
        let client = this::<AudioClient>(client)?;
        let open = client.open.lock();
        let open = open.as_ref().ok_or(NOT_INITIALIZED)?;
        if !open.wants_event {
            return Err(EVENT_NOT_EXPECTED);
        }
        let event = ObjectRef::from_handle(event).map_err(|_| HResult::INVALID_ARGUMENT)?;
        let _ = open.voice.shared.event.set(event);
        Ok(HResult::OK)
    };
    status_of(done())
}

fn service(client: u64, id: User<Guid>, to: User<u64>) -> u32 {
    let done = || {
        let voice = this::<AudioClient>(client)?.voice()?;
        let id = id.read()?;
        let is_render = voice.shared.flow == Flow::Render;
        if id == Render::ID {
            if !is_render {
                return Err(WRONG_ENDPOINT_TYPE);
            }
            hand_out(Render::new(voice), &id, to)
        } else if id == Capture::ID {
            if is_render {
                return Err(WRONG_ENDPOINT_TYPE);
            }
            hand_out(Capture::new(voice), &id, to)
        } else if Clock::IDS.contains(&id) {
            hand_out(Clock::new(voice), &id, to)
        } else if VoiceVolume::IDS.contains(&id) {
            hand_out(VoiceVolume::new(voice), &id, to)
        } else if id == SessionVolume::ID {
            hand_out(SessionVolume::new(voice.session.clone()), &id, to)
        } else {
            hand_out(SessionControl::new(voice.session.clone()), &id, to)
        }
    };
    status_of(done())
}

fn is_offloadable(_client: u64, _category: u32, to: User<u32>) -> u32 {
    let done = || {
        to.write(0)?;
        Ok(HResult::OK)
    };
    status_of(done())
}

fn set_properties(client: u64, _properties: u64) -> u32 {
    let done = || {
        let client = this::<AudioClient>(client)?;
        if client.open.lock().is_some() {
            return Err(ALREADY_INITIALIZED);
        }
        Ok(HResult::OK)
    };
    status_of(done())
}

fn buffer_limits(
    _client: u64,
    _format: User<u8>,
    _is_event_driven: bool,
    least: User<i64>,
    most: User<i64>,
) -> u32 {
    let done = || {
        least.write(LEAST_PERIOD)?;
        most.write(TICKS_PER_SECOND as i64)?;
        Ok(HResult::OK)
    };
    status_of(done())
}

fn engine_periods(
    _client: u64,
    format: User<u8>,
    default: User<u32>,
    unit: User<u32>,
    least: User<u32>,
    most: User<u32>,
) -> u32 {
    const UNIT: u32 = 32;
    const LEAST: u32 = 128;
    let done = || {
        let rate = Format::read(format)?.rate;
        let usual = frames_in(PERIOD, rate) as u32;
        default.write(usual)?;
        unit.write(UNIT)?;
        least.write(LEAST.min(usual))?;
        most.write(usual)?;
        Ok(HResult::OK)
    };
    status_of(done())
}

fn engine_period(client: u64, format: User<u64>, period: User<u32>) -> u32 {
    let done = || {
        let client = this::<AudioClient>(client)?;
        let mixing = client.device.endpoint.mixing;
        give_format(mixing, format)?;
        let open = client.open.lock();
        let usual = frames_in(PERIOD, mixing.rate) as u32;
        period.write(open.as_ref().map_or(usual, |open| open.voice.shared.period))?;
        Ok(HResult::OK)
    };
    status_of(done())
}
