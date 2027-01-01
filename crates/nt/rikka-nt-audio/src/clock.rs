use std::sync::Arc;

use rikka_nt_com::{Guid, HResult, Interface, status_of, this};
use rikka_nt_kernel::function_table;
use rikka_nt_kernel::subsystem::{User, performance_counter};

use crate::session::Voice;

const CLOCK: Interface = Interface {
    id: Guid::new("cd63314f-3fba-4a1b-812c-ef96358728e7"),
    extends: &[],
    methods: || {
        function_table! {
            GetFrequency => frequency,
            GetPosition => position,
            GetCharacteristics => characteristics,
        }
        .to_vec()
    },
};

const DEVICE_CLOCK: Interface = Interface {
    id: Guid::new("6f49ff73-6727-49ac-a008-d98cf5e70048"),
    extends: &[],
    methods: || function_table! { GetDevicePosition => frames, }.to_vec(),
};

const ADJUSTMENT: Interface = Interface {
    id: Guid::new("f6e4c0a0-46d9-4fb8-be21-57a3ef2b626c"),
    extends: &[],
    methods: || function_table! { SetSampleRate(1) => set_rate, }.to_vec(),
};

#[derive(Debug)]
pub(crate) struct Clock(Arc<Voice>);

sound_class!(Clock: CLOCK, DEVICE_CLOCK, ADJUSTMENT);

impl Clock {
    pub(crate) const IDS: [Guid; 3] = [CLOCK.id, DEVICE_CLOCK.id, ADJUSTMENT.id];

    pub(crate) fn new(voice: Arc<Voice>) -> Arc<Self> {
        Arc::new(Self(voice))
    }
}

fn frequency(clock: u64, to: User<u64>) -> u32 {
    let done = || {
        to.write(this::<Clock>(clock)?.0.shared.format.bytes_per_second())?;
        Ok(HResult::OK)
    };
    status_of(done())
}

fn tell(clock: u64, unit: impl FnOnce(&Voice) -> u64, to: User<u64>, time: User<u64>) -> u32 {
    let done = || {
        let clock = this::<Clock>(clock)?;
        let now = performance_counter() as u64;
        to.write(clock.0.shared.position(now) * unit(&clock.0))?;
        if let Some(time) = time.given() {
            time.write(now)?;
        }
        Ok(HResult::OK)
    };
    status_of(done())
}

fn position(clock: u64, to: User<u64>, time: User<u64>) -> u32 {
    let bytes = |voice: &Voice| voice.shared.format.frame_len() as u64;
    tell(clock, bytes, to, time)
}

fn frames(clock: u64, to: User<u64>, time: User<u64>) -> u32 {
    tell(clock, |_| 1, to, time)
}

fn characteristics(_clock: u64, to: User<u32>) -> u32 {
    const FIXED_FREQUENCY: u32 = 1;
    let done = || {
        to.write(FIXED_FREQUENCY)?;
        Ok(HResult::OK)
    };
    status_of(done())
}

fn set_rate(_clock: u64, rate: f32) -> u32 {
    tracing::debug!(rate, "rate of a sound stream is not adjusted");
    HResult::OK.0
}
