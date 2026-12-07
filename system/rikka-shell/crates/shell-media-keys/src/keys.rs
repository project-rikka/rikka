use std::time::Duration;

use rikka_brightness::Keyboard;
use rikka_mpris::Control;
use rikka_session::shortcuts::{Activation, Shortcut};
use rikka_settings::session::media_keys::{
    BRIGHTNESS_STEP_DEFAULT, FINE_STEP, STEP, VOLUME_STEP_DEFAULT,
};
use shell_feeds::Feeds;
use shell_feeds::osd::{Gauge, KeyPress, Readout, Transport};

const SEEK: Duration = Duration::from_secs(10);

#[derive(Debug)]
pub(crate) struct Keys {
    feeds: Feeds,
    volume_step: f32,
    brightness_step: f32,
}

impl Keys {
    pub(crate) fn new(feeds: Feeds) -> Keys {
        Keys {
            feeds,
            volume_step: fraction(VOLUME_STEP_DEFAULT),
            brightness_step: fraction(BRIGHTNESS_STEP_DEFAULT),
        }
    }

    pub(crate) fn set_volume_step(&mut self, percent: i64) {
        self.volume_step = fraction(percent);
    }

    pub(crate) fn set_brightness_step(&mut self, percent: i64) {
        self.brightness_step = fraction(percent);
    }

    pub(crate) fn press(&self, activation: Activation) {
        let output = activation.output.as_deref();
        if let Some(readout) = self.act(activation.shortcut, output) {
            self.feeds.osd.press(KeyPress {
                output: activation.output,
                readout,
            });
        }
    }

    fn act(&self, shortcut: Shortcut, output: Option<&str>) -> Option<Readout> {
        let fine = fraction(FINE_STEP);
        match shortcut {
            Shortcut::RaiseVolume => self.step_volume(1.0, self.volume_step),
            Shortcut::LowerVolume => self.step_volume(-1.0, self.volume_step),
            Shortcut::RaiseVolumeFinely => self.step_volume(1.0, fine),
            Shortcut::LowerVolumeFinely => self.step_volume(-1.0, fine),
            Shortcut::ToggleMute => self.toggle_mute(),
            Shortcut::ToggleMicrophone => self.toggle_microphone(),
            Shortcut::PlayPause => self.control(Control::PlayPause, Transport::PlayPause),
            Shortcut::PauseMedia => self.control(Control::Pause, Transport::Pause),
            Shortcut::StopMedia => self.control(Control::Stop, Transport::Stop),
            Shortcut::NextTrack => self.control(Control::Next, Transport::Next),
            Shortcut::PreviousTrack => self.control(Control::Previous, Transport::Previous),
            Shortcut::SeekForward => self.control(
                Control::SeekBy {
                    forward: true,
                    by: SEEK,
                },
                Transport::Forward,
            ),
            Shortcut::SeekBackward => self.control(
                Control::SeekBy {
                    forward: false,
                    by: SEEK,
                },
                Transport::Backward,
            ),
            Shortcut::RaiseBrightness => self.brighten(1.0, self.brightness_step, output),
            Shortcut::LowerBrightness => self.brighten(-1.0, self.brightness_step, output),
            Shortcut::RaiseBrightnessFinely => self.brighten(1.0, fine, output),
            Shortcut::LowerBrightnessFinely => self.brighten(-1.0, fine, output),
            Shortcut::RaiseKeyboardLight => self.light(|keyboard| keyboard.stepped(1)),
            Shortcut::LowerKeyboardLight => self.light(|keyboard| keyboard.stepped(-1)),
            Shortcut::ToggleKeyboardLight => self.light(Keyboard::toggled),
            _ => None,
        }
    }

    fn step_volume(&self, steps: f32, step: f32) -> Option<Readout> {
        let sound = self.feeds.services.sound();
        let sink = sound.read(|graph| graph.sink().map(|sink| sink.id))?;
        sound.step(sink, steps, step);
        Some(Readout::Gauge(Gauge::Volume))
    }

    fn toggle_mute(&self) -> Option<Readout> {
        let sound = self.feeds.services.sound();
        let sink = sound.read(|graph| graph.sink().map(|sink| sink.id))?;
        sound.toggle_mute(sink);
        Some(Readout::Gauge(Gauge::Volume))
    }

    fn toggle_microphone(&self) -> Option<Readout> {
        let sound = self.feeds.services.sound();
        let source = sound.read(|graph| graph.source().map(|source| source.id))?;
        sound.toggle_mute(source);
        Some(Readout::Gauge(Gauge::Microphone))
    }

    fn control(&self, control: Control, transport: Transport) -> Option<Readout> {
        let media = self.feeds.services.media();
        let player = media.active()?;
        media.control(&player.id, control);
        Some(Readout::Transport(transport))
    }

    fn brighten(&self, steps: f32, step: f32, output: Option<&str>) -> Option<Readout> {
        let brightness = self.feeds.services.brightness();
        let (id, level) = brightness.read(|state| {
            let display = output
                .and_then(|output| state.on_output(output))
                .or_else(|| state.panel())
                .or_else(|| state.displays.first())?;
            Some((display.id.clone(), display.stepped(steps, step)))
        })?;
        brightness.set(&id, level);
        Some(Readout::Gauge(Gauge::Brightness(id)))
    }

    fn light(&self, level: impl FnOnce(Keyboard) -> u32) -> Option<Readout> {
        let brightness = self.feeds.services.brightness();
        let keyboard = brightness.read(|state| state.keyboard)?;
        brightness.set_keyboard(level(keyboard));
        Some(Readout::Gauge(Gauge::KeyboardLight))
    }
}

fn fraction(percent: i64) -> f32 {
    percent.clamp(*STEP.start(), *STEP.end()) as f32 / 100.0
}
