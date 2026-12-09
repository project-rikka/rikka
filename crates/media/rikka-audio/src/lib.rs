mod capture;
mod config;
mod device_watch;
mod engine;
mod error;
mod feed;
mod frame;
mod handle;
mod host;
mod lost;
mod output;
mod sender;
mod spawn;
mod suspend;
mod track;
mod watch;

#[cfg(unix)]
mod pipewire;
#[cfg(unix)]
use pipewire as backend;
#[cfg(windows)]
mod wasapi;
#[cfg(windows)]
use wasapi as backend;

pub use capture::{
    AudioApp, AudioCapture, CaptureConfig, CaptureDevice, CaptureKind, CaptureSource, Fill,
};
pub use config::EngineConfig;
pub use device_watch::{DeviceDirection, DeviceEvent, DeviceWatch};
pub use engine::AudioEngine;
pub use error::{Error, Result, Role};
pub use feed::AudioFeed;
pub use handle::PlaybackHandle;
pub use output::OutputDevice;
pub use rikka_audio_mix::{Pan, PlayParams, PlaybackEvent, PlaybackWatch};
pub use sender::{Sent, SoundEncoding, SoundSender};
pub use track::Track;
