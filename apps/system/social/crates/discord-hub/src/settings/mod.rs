pub mod section;

use discord_voice::{Device, MicTest};
use rikka_app::prelude::*;

pub use section::Section;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub inputs: Vec<Device>,
    pub outputs: Vec<Device>,
}

#[derive(State)]
pub struct Settings {
    pub open: Tracked<bool>,
    pub section: Tracked<Section>,
    pub devices: Tracked<Option<Result<Listed, String>>>,
    pub level: Tracked<Option<f32>>,
    pub looping: Tracked<bool>,
    pub recording: Tracked<bool>,
    pub error_message: Tracked<Option<String>>,
    #[untracked]
    test: Option<MicTest>,
}

impl Settings {
    pub(crate) fn new() -> Settings {
        Settings {
            open: Tracked::new(false),
            section: Tracked::new(Section::default()),
            devices: Tracked::new(None),
            level: Tracked::new(None),
            looping: Tracked::new(false),
            recording: Tracked::new(false),
            error_message: Tracked::new(None),
            test: None,
        }
    }

    pub fn is_open(&self) -> bool {
        *self.open
    }

    pub fn section(&self) -> Section {
        *self.section
    }

    pub fn devices(&self) -> Option<&Result<Listed, String>> {
        self.devices.as_ref()
    }

    pub fn level(&self) -> Option<f32> {
        *self.level
    }

    pub fn testing(&self) -> bool {
        self.level.is_some()
    }

    pub fn looping(&self) -> bool {
        *self.looping
    }

    pub fn recording(&self) -> bool {
        *self.recording
    }

    pub fn error_message(&self) -> Option<&str> {
        self.error_message.as_deref()
    }

    pub fn open(&mut self, section: Section) {
        self.open.set(true);
        self.section.set(section);
    }

    pub fn close(&mut self) -> Option<MicTest> {
        self.open.set(false);
        self.stop()
    }

    pub fn show(&mut self, section: Section) -> Option<MicTest> {
        self.section.set(section);
        self.error_message.set(None);
        self.recording.set(false);
        self.stop()
    }

    pub fn listed(&mut self, devices: Result<Listed, String>) {
        self.devices.set(Some(devices));
    }

    pub(crate) fn tested(&mut self, test: MicTest) {
        test.set_loopback(*self.looping);
        self.test = Some(test);
        self.level.set(Some(f32::NEG_INFINITY));
    }

    pub fn failed(&mut self, error_message: String) {
        self.level.set(None);
        self.error_message.set(Some(error_message));
    }

    pub fn stop(&mut self) -> Option<MicTest> {
        self.level.set(None);
        self.test.take()
    }

    pub(crate) fn set_mic_level(&mut self, level: f32) {
        if self.test.is_none() {
            skip_view();
            return;
        }
        self.level.set(Some(level));
    }

    pub fn toggle_loopback(&mut self) {
        let looping = !*self.looping;
        if let Some(test) = &self.test {
            test.set_loopback(looping);
        }
        self.looping.set(looping);
    }

    pub fn record(&mut self, recording: bool) {
        self.recording.set(recording);
    }
}

impl std::fmt::Debug for Settings {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Settings")
            .field("open", &*self.open)
            .field("section", &*self.section)
            .finish_non_exhaustive()
    }
}
