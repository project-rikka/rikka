use rikka_nt_com::{Guid, HResult, Interface, Outcome, status_of, this};
use rikka_nt_kernel::function_table;
use rikka_nt_kernel::subsystem::User;
use rikka_sound::{Sound, Volume};

use crate::device::Device;
use crate::{engine, events, session};

const ENDPOINT_VOLUME_ID: Guid = Guid::new("5cdf2c82-841e-4546-9722-0cf74078229a");
const ENDPOINT_VOLUME_EX_ID: Guid = Guid::new("66e11784-f695-4f28-a505-a7080081a78f");
const METER_ID: Guid = Guid::new("c02216f6-8c67-4b5b-9d00-d008e73e0064");
pub(crate) const INTERFACES: [Guid; 3] = [ENDPOINT_VOLUME_ID, ENDPOINT_VOLUME_EX_ID, METER_ID];

const ENDPOINT_VOLUME: Interface = Interface {
    id: ENDPOINT_VOLUME_EX_ID,
    extends: &[ENDPOINT_VOLUME_ID],
    methods: || {
        function_table! {
            RegisterControlChangeNotify => events::register_volume,
            UnregisterControlChangeNotify => events::unregister_volume,
            GetChannelCount => channel_count,
            SetMasterVolumeLevel(1) => set_decibels,
            SetMasterVolumeLevelScalar(1) => set_level,
            GetMasterVolumeLevel => decibels,
            GetMasterVolumeLevelScalar => level,
            SetChannelVolumeLevel(2) => set_channel_decibels,
            SetChannelVolumeLevelScalar(2) => set_channel_level,
            GetChannelVolumeLevel => channel_decibels,
            GetChannelVolumeLevelScalar => channel_level,
            SetMute => set_mute,
            GetMute => mute,
            GetVolumeStepInfo => step,
            VolumeStepUp => step_up,
            VolumeStepDown => step_down,
            QueryHardwareSupport => hardware,
            GetVolumeRange => range,
            GetVolumeRangeChannel => channel_range,
        }
        .to_vec()
    },
};

const METER: Interface = Interface {
    id: METER_ID,
    extends: &[],
    methods: || {
        function_table! {
            GetPeakValue => peak,
            GetMeteringChannelCount => channel_count,
            GetChannelsPeakValues => peaks,
            QueryHardwareSupport => hardware,
        }
        .to_vec()
    },
};

const LEAST_DECIBELS: f32 = -65.25;
const DECIBEL_STEP: f32 = 0.03125;
const STEP: f32 = 0.02;

#[derive(Debug)]
pub(crate) struct Loudness {
    device: Device,
}

sound_class!(Loudness: ENDPOINT_VOLUME, METER);

impl Loudness {
    pub(crate) fn new(device: Device) -> Self {
        Self { device }
    }

    pub(crate) fn name(&self) -> &str {
        &self.device.endpoint.name
    }

    fn node(&self) -> Outcome<u32> {
        let name = &self.device.endpoint.name;
        engine::look(|snapshot| snapshot.node_by_name(name).map(|node| node.id))?
            .ok_or(HResult::NOT_FOUND)
    }

    fn volume(&self) -> Outcome<Volume> {
        let name = &self.device.endpoint.name;
        engine::look(|snapshot| snapshot.node_by_name(name).map(|node| node.volume.clone()))?
            .ok_or(HResult::NOT_FOUND)
    }
}

fn level_of(decibels: f32) -> f32 {
    if decibels <= LEAST_DECIBELS {
        0.0
    } else {
        10_f32.powf(decibels.min(0.0) / 20.0).cbrt()
    }
}

fn decibels_of(amplitude: f32) -> f32 {
    (20.0 * amplitude.max(f32::MIN_POSITIVE).log10()).clamp(LEAST_DECIBELS, 0.0)
}

fn tell<T: rikka_nt_abi::Plain>(
    loudness: u64,
    to: User<T>,
    read: impl FnOnce(&Volume) -> Outcome<T>,
) -> u32 {
    let done = || {
        to.write(read(&this::<Loudness>(loudness)?.volume()?)?)?;
        Ok(HResult::OK)
    };
    status_of(done())
}

fn change(loudness: u64, change: impl FnOnce(&Sound, u32)) -> u32 {
    let done = || {
        let node = this::<Loudness>(loudness)?.node()?;
        engine::change(|sound| change(sound, node))
    };
    status_of(done())
}

fn channel_count(loudness: u64, to: User<u32>) -> u32 {
    tell(loudness, to, |volume| Ok(volume.channels().len() as u32))
}

fn set_level(loudness: u64, level: f32, _context: u64) -> u32 {
    if !(0.0..=1.0).contains(&level) {
        return HResult::INVALID_ARGUMENT.0;
    }
    change(loudness, |sound, node| sound.set_level(node, level))
}

fn set_decibels(loudness: u64, decibels: f32, context: u64) -> u32 {
    set_level(loudness, level_of(decibels), context)
}

fn level(loudness: u64, to: User<f32>) -> u32 {
    tell(loudness, to, |volume| Ok(volume.level().min(1.0)))
}

fn decibels(loudness: u64, to: User<f32>) -> u32 {
    tell(loudness, to, |volume| Ok(decibels_of(volume.amplitude())))
}

fn channel_of(volume: &Volume, index: u32) -> Outcome<f32> {
    let channel = volume.channels().get(index as usize);
    channel.copied().ok_or(HResult::INVALID_ARGUMENT)
}

fn set_channel_level(loudness: u64, index: u32, level: f32, _context: u64) -> u32 {
    let done = || {
        let loudness = this::<Loudness>(loudness)?;
        let node = loudness.node()?;
        let volume = loudness.volume()?;
        channel_of(&volume, index)?;
        let mut channels = volume.channels().to_vec();
        channels[index as usize] = level.clamp(0.0, 1.0).powi(3);
        let volume = Volume::new(channels, volume.muted());
        engine::change(|sound| sound.send(rikka_sound::Command::Volume { node, volume }))
    };
    status_of(done())
}

fn set_channel_decibels(loudness: u64, index: u32, decibels: f32, context: u64) -> u32 {
    set_channel_level(loudness, index, level_of(decibels), context)
}

fn channel_level(loudness: u64, index: u32, to: User<f32>) -> u32 {
    tell(loudness, to, |volume| {
        Ok(channel_of(volume, index)?.cbrt().min(1.0))
    })
}

fn channel_decibels(loudness: u64, index: u32, to: User<f32>) -> u32 {
    tell(loudness, to, |volume| {
        Ok(decibels_of(channel_of(volume, index)?))
    })
}

fn set_mute(loudness: u64, is_muted: bool, _context: u64) -> u32 {
    change(loudness, |sound, node| sound.mute(node, is_muted))
}

fn mute(loudness: u64, to: User<u32>) -> u32 {
    tell(loudness, to, |volume| Ok(volume.muted().into()))
}

fn step(loudness: u64, at: User<u32>, count: User<u32>) -> u32 {
    const COUNT: f32 = 1.0 / STEP;
    let done = || {
        let level = this::<Loudness>(loudness)?.volume()?.level().min(1.0);
        at.write((level * COUNT).round() as u32)?;
        count.write(COUNT as u32 + 1)?;
        Ok(HResult::OK)
    };
    status_of(done())
}

fn step_up(loudness: u64, _context: u64) -> u32 {
    change(loudness, |sound, node| sound.step(node, 1.0, STEP))
}

fn step_down(loudness: u64, _context: u64) -> u32 {
    change(loudness, |sound, node| sound.step(node, -1.0, STEP))
}

fn hardware(_loudness: u64, to: User<u32>) -> u32 {
    let done = || {
        to.write(0)?;
        Ok(HResult::OK)
    };
    status_of(done())
}

fn range(_loudness: u64, least: User<f32>, most: User<f32>, step: User<f32>) -> u32 {
    let done = || {
        least.write(LEAST_DECIBELS)?;
        most.write(0.0)?;
        step.write(DECIBEL_STEP)?;
        Ok(HResult::OK)
    };
    status_of(done())
}

fn channel_range(
    loudness: u64,
    _index: u32,
    least: User<f32>,
    most: User<f32>,
    step: User<f32>,
) -> u32 {
    range(loudness, least, most, step)
}

fn peak(_loudness: u64, to: User<f32>) -> u32 {
    let done = || {
        to.write(session::loudest())?;
        Ok(HResult::OK)
    };
    status_of(done())
}

fn peaks(_loudness: u64, count: u32, to: User<f32>) -> u32 {
    let done = || {
        to.write_all(&vec![session::loudest(); count as usize])?;
        Ok(HResult::OK)
    };
    status_of(done())
}
