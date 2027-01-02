use std::sync::{Arc, Weak};

use rikka_nt_com::{Guid, HResult, Interface, Outcome, hand_out, status_of, text_at, this};
use rikka_nt_kernel::function_table;
use rikka_nt_kernel::subsystem::{User, process_id};
use rikka_nt_shared::Mutex;

use crate::device::Device;
use crate::engine::Handle;
use crate::stream::Shared;
use crate::text::give;

const SESSION_CONTROL_ID: Guid = Guid::new("f4b1a599-7266-4319-a8ca-e70acb11e8cd");

const SESSION_CONTROL: Interface = Interface {
    id: Guid::new("bfb7ff88-7239-4fc9-8fa2-07c950be9c6d"),
    extends: &[SESSION_CONTROL_ID],
    methods: || {
        function_table! {
            GetState => state,
            GetDisplayName => name,
            SetDisplayName => set_name,
            GetIconPath => icon,
            SetIconPath => set_icon,
            GetGroupingParam => group,
            SetGroupingParam => set_group,
            RegisterAudioSessionNotification => ignore_one,
            UnregisterAudioSessionNotification => ignore_one,
            GetSessionIdentifier => identifier,
            GetSessionInstanceIdentifier => identifier,
            GetProcessId => process,
            IsSystemSoundsSession => is_system,
            SetDuckingPreference => ignore_one,
        }
        .to_vec()
    },
};

const SIMPLE_VOLUME: Interface = Interface {
    id: Guid::new("87ce5498-68d6-44e5-9215-6da47ef883d8"),
    extends: &[],
    methods: || {
        function_table! {
            SetMasterVolume(1) => set_volume,
            GetMasterVolume => volume,
            SetMute => set_mute,
            GetMute => mute,
        }
        .to_vec()
    },
};

const STREAM_VOLUME: Interface = Interface {
    id: Guid::new("93014887-242d-4068-8a15-cf5e93b90fe3"),
    extends: &[],
    methods: || {
        function_table! {
            GetChannelCount => channel_count,
            SetChannelVolume(2) => set_channel,
            GetChannelVolume => channel,
            SetAllVolumes => set_channels,
            GetAllVolumes => channels,
        }
        .to_vec()
    },
};

const CHANNEL_VOLUME: Interface = Interface {
    id: Guid::new("1c158861-b533-4b30-b1cf-e853e51c59b8"),
    extends: &[],
    methods: || {
        function_table! {
            GetChannelCount => channel_count,
            SetChannelVolume(2) => set_channel_for,
            GetChannelVolume => channel,
            SetAllVolumes => set_channels_for,
            GetAllVolumes => channels,
        }
        .to_vec()
    },
};

const SESSION_MANAGER_ID: Guid = Guid::new("bfa971f1-4d5e-40bb-935e-967039bfbee4");
const SESSION_MANAGER_2_ID: Guid = Guid::new("77aa99a0-1bd6-484f-8bc7-2c654c9a9b6f");
pub(crate) const MANAGERS: [Guid; 2] = [SESSION_MANAGER_ID, SESSION_MANAGER_2_ID];

const SESSION_MANAGER: Interface = Interface {
    id: SESSION_MANAGER_2_ID,
    extends: &[SESSION_MANAGER_ID],
    methods: || {
        function_table! {
            GetAudioSessionControl => control_of,
            GetSimpleAudioVolume => volume_of,
            GetSessionEnumerator => sessions,
            RegisterSessionNotification => ignore_one,
            UnregisterSessionNotification => ignore_one,
            RegisterDuckNotification => ignore_two,
            UnregisterDuckNotification => ignore_one,
        }
        .to_vec()
    },
};

const SESSION_LIST: Interface = Interface {
    id: Guid::new("e2f5bb11-0570-40ca-acdd-3aa01277dee8"),
    extends: &[],
    methods: || {
        function_table! {
            GetCount => count,
            GetSession => session_at,
        }
        .to_vec()
    },
};

#[derive(Clone, Debug)]
struct Setting {
    volume: f32,
    is_muted: bool,
    name: String,
    icon: String,
    group: Guid,
}

#[derive(Debug)]
pub(crate) struct Session {
    id: Guid,
    setting: Mutex<Setting>,
    voices: Mutex<Vec<Weak<Voice>>>,
}

static SESSIONS: Mutex<Vec<Arc<Session>>> = Mutex::new(Vec::new());

impl Session {
    pub(crate) fn of(id: Guid) -> Arc<Self> {
        let mut sessions = SESSIONS.lock();
        if let Some(known) = sessions.iter().find(|session| session.id == id) {
            return known.clone();
        }
        let session = Arc::new(Self {
            id,
            setting: Mutex::new(Setting {
                volume: 1.0,
                is_muted: false,
                name: String::new(),
                icon: String::new(),
                group: Guid::default(),
            }),
            voices: Mutex::default(),
        });
        sessions.push(session.clone());
        session
    }

    fn change(&self, change: impl FnOnce(&mut Setting)) {
        change(&mut self.setting.lock());
        for voice in self.voices() {
            voice.apply();
        }
    }

    fn voices(&self) -> Vec<Arc<Voice>> {
        let mut voices = self.voices.lock();
        voices.retain(|voice| voice.strong_count() > 0);
        voices.iter().filter_map(Weak::upgrade).collect()
    }

    fn peak(&self) -> f32 {
        let voices = self.voices();
        let peaks = voices.iter().map(|voice| voice.shared.peak());
        peaks.fold(0.0, f32::max) * self.loudness()
    }

    fn loudness(&self) -> f32 {
        let setting = self.setting.lock();
        if setting.is_muted {
            0.0
        } else {
            setting.volume
        }
    }
}

pub(crate) fn loudest() -> f32 {
    let sessions = SESSIONS.lock().clone();
    sessions
        .iter()
        .map(|session| session.peak())
        .fold(0.0, f32::max)
}

#[derive(Debug)]
pub(crate) struct Voice {
    pub(crate) handle: Handle,
    pub(crate) shared: Arc<Shared>,
    pub(crate) session: Arc<Session>,
    channels: Mutex<Vec<f32>>,
}

impl Voice {
    pub(crate) fn new(handle: Handle, shared: Arc<Shared>, session: Arc<Session>) -> Arc<Self> {
        let channels = vec![1.0; shared.format.channels.into()];
        let voice = Arc::new(Self {
            handle,
            shared,
            session: session.clone(),
            channels: Mutex::new(channels),
        });
        session.voices.lock().push(Arc::downgrade(&voice));
        if session.loudness() != 1.0 {
            voice.apply();
        }
        voice
    }

    fn apply(&self) {
        let session = self.session.loudness();
        let channels = self.channels.lock().clone();
        self.handle
            .set_volumes(channels.iter().map(|channel| channel * session).collect());
    }
}

#[derive(Debug)]
pub(crate) struct SessionControl(Arc<Session>);

sound_class!(SessionControl: SESSION_CONTROL, SIMPLE_VOLUME);

impl SessionControl {
    pub(crate) fn new(session: Arc<Session>) -> Arc<Self> {
        Arc::new(Self(session))
    }
}

pub(crate) type SessionVolume = SessionControl;

impl SessionControl {
    pub(crate) const ID: Guid = SIMPLE_VOLUME.id;
}

#[derive(Debug)]
pub(crate) struct VoiceVolume(Arc<Voice>);

sound_class!(VoiceVolume: STREAM_VOLUME, CHANNEL_VOLUME);

impl VoiceVolume {
    pub(crate) const IDS: [Guid; 2] = [STREAM_VOLUME.id, CHANNEL_VOLUME.id];

    pub(crate) fn new(voice: Arc<Voice>) -> Arc<Self> {
        Arc::new(Self(voice))
    }
}

#[derive(Debug)]
pub(crate) struct SessionManager {
    _device: Device,
}

sound_class!(SessionManager: SESSION_MANAGER);

impl SessionManager {
    pub(crate) fn new(device: Device) -> Self {
        Self { _device: device }
    }
}

#[derive(Debug)]
struct SessionList(Vec<Arc<Session>>);

sound_class!(SessionList: SESSION_LIST);

fn ignore_one(_object: u64, _argument: u64) -> u32 {
    HResult::OK.0
}

fn ignore_two(_object: u64, _first: u64, _second: u64) -> u32 {
    HResult::OK.0
}

fn with_session(control: u64, run: impl FnOnce(&Session) -> Outcome<()>) -> u32 {
    let done = || {
        run(&this::<SessionControl>(control)?.0)?;
        Ok(HResult::OK)
    };
    status_of(done())
}

fn state(control: u64, to: User<u32>) -> u32 {
    const INACTIVE: u32 = 0;
    const ACTIVE: u32 = 1;
    with_session(control, |session| {
        let voices = session.voices();
        let is_active = voices.iter().any(|voice| voice.shared.is_running());
        Ok(to.write(if is_active { ACTIVE } else { INACTIVE })?)
    })
}

fn name(control: u64, to: User<u64>) -> u32 {
    with_session(control, |session| {
        let name = session.setting.lock().name.clone();
        give(&name, to).map(drop)
    })
}

fn set_name(control: u64, text: u64, _context: u64) -> u32 {
    with_session(control, |session| {
        session.setting.lock().name = text_at(text)?;
        Ok(())
    })
}

fn icon(control: u64, to: User<u64>) -> u32 {
    with_session(control, |session| {
        let icon = session.setting.lock().icon.clone();
        give(&icon, to).map(drop)
    })
}

fn set_icon(control: u64, text: u64, _context: u64) -> u32 {
    with_session(control, |session| {
        session.setting.lock().icon = text_at(text)?;
        Ok(())
    })
}

fn group(control: u64, to: User<Guid>) -> u32 {
    with_session(control, |session| {
        Ok(to.write(session.setting.lock().group)?)
    })
}

fn set_group(control: u64, group: User<Guid>, _context: u64) -> u32 {
    with_session(control, |session| {
        session.setting.lock().group = group.read()?;
        Ok(())
    })
}

fn identifier(control: u64, to: User<u64>) -> u32 {
    with_session(control, |session| {
        give(&format!("{}|{{{}}}", process_id(), session.id), to).map(drop)
    })
}

fn process(control: u64, to: User<u32>) -> u32 {
    with_session(control, |_| Ok(to.write(process_id())?))
}

fn is_system(_control: u64) -> u32 {
    HResult::FALSE.0
}

fn set_volume(control: u64, volume: f32, _context: u64) -> u32 {
    with_session(control, |session| {
        if !(0.0..=1.0).contains(&volume) {
            return Err(HResult::INVALID_ARGUMENT);
        }
        session.change(|setting| setting.volume = volume);
        Ok(())
    })
}

fn volume(control: u64, to: User<f32>) -> u32 {
    with_session(control, |session| {
        Ok(to.write(session.setting.lock().volume)?)
    })
}

fn set_mute(control: u64, is_muted: bool, _context: u64) -> u32 {
    with_session(control, |session| {
        session.change(|setting| setting.is_muted = is_muted);
        Ok(())
    })
}

fn mute(control: u64, to: User<u32>) -> u32 {
    with_session(control, |session| {
        let is_muted = session.setting.lock().is_muted;
        Ok(to.write(is_muted.into())?)
    })
}

fn with_voice(volume: u64, run: impl FnOnce(&Voice) -> Outcome<()>) -> u32 {
    let done = || {
        run(&this::<VoiceVolume>(volume)?.0)?;
        Ok(HResult::OK)
    };
    status_of(done())
}

fn channel_count(volume: u64, to: User<u32>) -> u32 {
    with_voice(volume, |voice| {
        Ok(to.write(voice.shared.format.channels.into())?)
    })
}

fn set_channel(volume: u64, index: u32, level: f32) -> u32 {
    with_voice(volume, |voice| {
        let mut channels = voice.channels.lock();
        let channel = channels
            .get_mut(index as usize)
            .ok_or(HResult::INVALID_ARGUMENT)?;
        *channel = level.clamp(0.0, 1.0);
        drop(channels);
        voice.apply();
        Ok(())
    })
}

fn set_channel_for(volume: u64, index: u32, level: f32, _context: u64) -> u32 {
    set_channel(volume, index, level)
}

fn channel(volume: u64, index: u32, to: User<f32>) -> u32 {
    with_voice(volume, |voice| {
        let channels = voice.channels.lock();
        let channel = channels
            .get(index as usize)
            .ok_or(HResult::INVALID_ARGUMENT)?;
        Ok(to.write(*channel)?)
    })
}

fn set_channels(volume: u64, count: u32, from: User<f32>) -> u32 {
    with_voice(volume, |voice| {
        let levels = from.read_all(count as usize)?;
        let mut channels = voice.channels.lock();
        if levels.len() != channels.len() {
            return Err(HResult::INVALID_ARGUMENT);
        }
        *channels = levels;
        drop(channels);
        voice.apply();
        Ok(())
    })
}

fn set_channels_for(volume: u64, count: u32, from: User<f32>, _context: u64) -> u32 {
    set_channels(volume, count, from)
}

fn channels(volume: u64, count: u32, to: User<f32>) -> u32 {
    with_voice(volume, |voice| {
        let channels = voice.channels.lock();
        if channels.len() != count as usize {
            return Err(HResult::INVALID_ARGUMENT);
        }
        Ok(to.write_all(&channels)?)
    })
}

fn session_named(id: User<Guid>) -> Outcome<Arc<Session>> {
    let id = id.given().map_or(Ok(Guid::default()), User::read)?;
    Ok(Session::of(id))
}

fn control_of(_manager: u64, id: User<Guid>, _flags: u32, to: User<u64>) -> u32 {
    let done = || {
        let control = SessionControl::new(session_named(id)?);
        hand_out(control, &SESSION_CONTROL.id, to)
    };
    status_of(done())
}

fn volume_of(_manager: u64, id: User<Guid>, _flags: u32, to: User<u64>) -> u32 {
    let done = || {
        let control = SessionControl::new(session_named(id)?);
        hand_out(control, &SIMPLE_VOLUME.id, to)
    };
    status_of(done())
}

fn sessions(_manager: u64, to: User<u64>) -> u32 {
    let done = || {
        let sessions = SESSIONS.lock().clone();
        hand_out(Arc::new(SessionList(sessions)), &SESSION_LIST.id, to)
    };
    status_of(done())
}

fn count(list: u64, to: User<u32>) -> u32 {
    let done = || {
        to.write(this::<SessionList>(list)?.0.len() as u32)?;
        Ok(HResult::OK)
    };
    status_of(done())
}

fn session_at(list: u64, index: u32, to: User<u64>) -> u32 {
    let done = || {
        let list = this::<SessionList>(list)?;
        let session = list
            .0
            .get(index as usize)
            .ok_or(HResult::INVALID_ARGUMENT)?;
        hand_out(
            SessionControl::new(session.clone()),
            &SESSION_CONTROL_ID,
            to,
        )
    };
    status_of(done())
}
