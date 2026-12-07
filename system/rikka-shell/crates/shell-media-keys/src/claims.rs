use futures_util::StreamExt;
use rikka_seam::SeamClient;
use rikka_session::shortcuts::{self, Shortcut};
use shell_feeds::Services;
use shell_kit::detached_future;

const CLAIMING: &str = "rikka-media-keys";

const SOUND: [Shortcut; 6] = [
    Shortcut::RaiseVolume,
    Shortcut::LowerVolume,
    Shortcut::RaiseVolumeFinely,
    Shortcut::LowerVolumeFinely,
    Shortcut::ToggleMute,
    Shortcut::ToggleMicrophone,
];

const MEDIA: [Shortcut; 7] = [
    Shortcut::PlayPause,
    Shortcut::PauseMedia,
    Shortcut::StopMedia,
    Shortcut::NextTrack,
    Shortcut::PreviousTrack,
    Shortcut::SeekForward,
    Shortcut::SeekBackward,
];

const DISPLAY: [Shortcut; 4] = [
    Shortcut::RaiseBrightness,
    Shortcut::LowerBrightness,
    Shortcut::RaiseBrightnessFinely,
    Shortcut::LowerBrightnessFinely,
];

const KEYBOARD: [Shortcut; 3] = [
    Shortcut::RaiseKeyboardLight,
    Shortcut::LowerKeyboardLight,
    Shortcut::ToggleKeyboardLight,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Lights {
    displays: bool,
    keyboard: bool,
}

impl Lights {
    fn of(state: &rikka_brightness::State) -> Lights {
        Lights {
            displays: !state.displays.is_empty(),
            keyboard: state.keyboard.is_some(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Present {
    playing: bool,
    lights: Lights,
}

enum Change {
    Playing(bool),
    Lights(Lights),
}

impl Present {
    fn changed(self, change: Change) -> Present {
        match change {
            Change::Playing(playing) => Present { playing, ..self },
            Change::Lights(lights) => Present { lights, ..self },
        }
    }

    fn claimed(self) -> Vec<Shortcut> {
        [
            (true, &SOUND[..]),
            (self.playing, &MEDIA[..]),
            (self.lights.displays, &DISPLAY[..]),
            (self.lights.keyboard, &KEYBOARD[..]),
        ]
        .into_iter()
        .filter(|(wanted, _)| *wanted)
        .flat_map(|(_, shortcuts)| shortcuts.iter().copied())
        .collect()
    }
}

pub(crate) fn follow(services: &Services, seam: SeamClient) {
    let (media, brightness) = (services.media(), services.brightness());
    let present = Present {
        playing: media.active().is_some(),
        lights: brightness.read(Lights::of),
    };
    shortcuts::claim(&seam, &present.claimed());
    let changes = futures_util::stream::select(
        media
            .changes()
            .map(|state| Change::Playing(state.active.is_some())),
        brightness
            .changes()
            .map(|state| Change::Lights(Lights::of(&state))),
    );
    let claiming = changes.fold(present, move |held, change| {
        let present = held.changed(change);
        if present != held {
            shortcuts::claim(&seam, &present.claimed());
        }
        std::future::ready(present)
    });
    detached_future(CLAIMING, async move {
        claiming.await;
    });
}
