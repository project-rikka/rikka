use std::borrow::Cow;
use std::fmt;
use std::str::FromStr;

use rikka_seam::{Event, SeamClient, Version};
use rikka_settings::{Key, Schema};
use serde::de::{Error as _, Unexpected};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::profile::Profile;
use crate::protocol::Protocol;

pub const PROTOCOL: Protocol = Protocol::new("rikka.shortcuts", Version::new(2, 0));
pub const CAPABILITY: &str = PROTOCOL.capability();
pub const VERSION: Version = PROTOCOL.version();

pub const DOMAIN: &str = "rikka.input";

pub const ACTIVATE: &str = "activate";
pub const ACTIVATED: &str = "activated";
pub const CLAIM: &str = "claim";

pub const WORKSPACES: u8 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    Session,
    Window,
    Tiling,
    Dwindle,
    Columns,
    Workspace,
    Desktop,
    Hardware,
}

impl Group {
    pub const ALL: [Group; 8] = [
        Group::Session,
        Group::Window,
        Group::Tiling,
        Group::Dwindle,
        Group::Columns,
        Group::Workspace,
        Group::Desktop,
        Group::Hardware,
    ];
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Activation {
    pub shortcut: Shortcut,
    pub output: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shortcut {
    Quit,
    StopDesktop,
    SpawnTerminal,
    CloseWindow,
    ToggleFullscreen,
    ToggleMaximize,
    ToggleFloating,
    SwitchWindows,
    SwitchWindowsBack,
    FocusLeft,
    FocusRight,
    FocusUp,
    FocusDown,
    MoveLeft,
    MoveRight,
    MoveUp,
    MoveDown,
    ResizeWider,
    ResizeNarrower,
    ResizeTaller,
    ResizeShorter,
    ToggleSplit,
    SwapSplit,
    PreselectLeft,
    PreselectRight,
    PreselectUp,
    PreselectDown,
    MoveToRoot,
    EqualizeSplits,
    ConsumeOrExpelLeft,
    ConsumeOrExpelRight,
    SwitchColumnWidth,
    ShowWorkspace(u8),
    MoveToWorkspace(u8),
    ToggleOverview,
    EditDesk,
    ToggleLauncher,
    ToggleKeyboard,
    ClipboardHistory,
    EmojiPicker,
    ScreenshotScreen,
    ScreenshotRegion,
    RecordScreen,
    RecordRegion,
    SaveReplay,
    ChooseReplay,
    ToggleTranslate,
    TranslateRegion,
    ColorPicker,
    ScanCode,
    LockScreen,
    RaiseVolume,
    LowerVolume,
    RaiseVolumeFinely,
    LowerVolumeFinely,
    ToggleMute,
    ToggleMicrophone,
    PlayPause,
    PauseMedia,
    StopMedia,
    NextTrack,
    PreviousTrack,
    SeekForward,
    SeekBackward,
    RaiseBrightness,
    LowerBrightness,
    RaiseBrightnessFinely,
    LowerBrightnessFinely,
    RaiseKeyboardLight,
    LowerKeyboardLight,
    ToggleKeyboardLight,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutInfo {
    pub name: Cow<'static, str>,
    pub chord: Cow<'static, str>,
    pub summary: Cow<'static, str>,
    pub group: Group,
}

const NAMED: [Shortcut; 69] = [
    Shortcut::Quit,
    Shortcut::StopDesktop,
    Shortcut::SpawnTerminal,
    Shortcut::CloseWindow,
    Shortcut::ToggleFullscreen,
    Shortcut::ToggleMaximize,
    Shortcut::ToggleFloating,
    Shortcut::SwitchWindows,
    Shortcut::SwitchWindowsBack,
    Shortcut::FocusLeft,
    Shortcut::FocusRight,
    Shortcut::FocusUp,
    Shortcut::FocusDown,
    Shortcut::MoveLeft,
    Shortcut::MoveRight,
    Shortcut::MoveUp,
    Shortcut::MoveDown,
    Shortcut::ResizeWider,
    Shortcut::ResizeNarrower,
    Shortcut::ResizeTaller,
    Shortcut::ResizeShorter,
    Shortcut::ToggleSplit,
    Shortcut::SwapSplit,
    Shortcut::PreselectLeft,
    Shortcut::PreselectRight,
    Shortcut::PreselectUp,
    Shortcut::PreselectDown,
    Shortcut::MoveToRoot,
    Shortcut::EqualizeSplits,
    Shortcut::ConsumeOrExpelLeft,
    Shortcut::ConsumeOrExpelRight,
    Shortcut::SwitchColumnWidth,
    Shortcut::ToggleOverview,
    Shortcut::EditDesk,
    Shortcut::ToggleLauncher,
    Shortcut::ToggleKeyboard,
    Shortcut::ClipboardHistory,
    Shortcut::EmojiPicker,
    Shortcut::ScreenshotScreen,
    Shortcut::ScreenshotRegion,
    Shortcut::RecordScreen,
    Shortcut::RecordRegion,
    Shortcut::SaveReplay,
    Shortcut::ChooseReplay,
    Shortcut::ToggleTranslate,
    Shortcut::TranslateRegion,
    Shortcut::ColorPicker,
    Shortcut::ScanCode,
    Shortcut::LockScreen,
    Shortcut::RaiseVolume,
    Shortcut::LowerVolume,
    Shortcut::RaiseVolumeFinely,
    Shortcut::LowerVolumeFinely,
    Shortcut::ToggleMute,
    Shortcut::ToggleMicrophone,
    Shortcut::PlayPause,
    Shortcut::PauseMedia,
    Shortcut::StopMedia,
    Shortcut::NextTrack,
    Shortcut::PreviousTrack,
    Shortcut::SeekForward,
    Shortcut::SeekBackward,
    Shortcut::RaiseBrightness,
    Shortcut::LowerBrightness,
    Shortcut::RaiseBrightnessFinely,
    Shortcut::LowerBrightnessFinely,
    Shortcut::RaiseKeyboardLight,
    Shortcut::LowerKeyboardLight,
    Shortcut::ToggleKeyboardLight,
];

const WORKSPACE: &str = "workspace-";
const MOVE_TO_WORKSPACE: &str = "move-to-workspace-";

#[must_use]
pub fn schema() -> Schema {
    Shortcut::all().fold(
        Schema::new(DOMAIN).summary("Compositor keybindings"),
        |schema, shortcut| {
            let shortcut = shortcut.describe();
            schema.key(Key::string(shortcut.name, shortcut.chord).summary(shortcut.summary))
        },
    )
}

impl Shortcut {
    pub fn all() -> impl Iterator<Item = Shortcut> {
        NAMED.into_iter().chain(
            (1..=WORKSPACES)
                .flat_map(|number| [Self::ShowWorkspace(number), Self::MoveToWorkspace(number)]),
        )
    }

    #[must_use]
    pub fn group(self) -> Group {
        match self {
            Self::Quit | Self::StopDesktop | Self::SpawnTerminal => Group::Session,
            Self::CloseWindow
            | Self::ToggleFullscreen
            | Self::ToggleMaximize
            | Self::ToggleFloating
            | Self::SwitchWindows
            | Self::SwitchWindowsBack => Group::Window,
            Self::FocusLeft
            | Self::FocusRight
            | Self::FocusUp
            | Self::FocusDown
            | Self::MoveLeft
            | Self::MoveRight
            | Self::MoveUp
            | Self::MoveDown
            | Self::ResizeWider
            | Self::ResizeNarrower
            | Self::ResizeTaller
            | Self::ResizeShorter => Group::Tiling,
            Self::ToggleSplit
            | Self::SwapSplit
            | Self::PreselectLeft
            | Self::PreselectRight
            | Self::PreselectUp
            | Self::PreselectDown
            | Self::MoveToRoot
            | Self::EqualizeSplits => Group::Dwindle,
            Self::ConsumeOrExpelLeft | Self::ConsumeOrExpelRight | Self::SwitchColumnWidth => {
                Group::Columns
            }
            Self::ShowWorkspace(_) | Self::MoveToWorkspace(_) => Group::Workspace,
            Self::ToggleOverview
            | Self::EditDesk
            | Self::ToggleLauncher
            | Self::ToggleKeyboard
            | Self::ClipboardHistory
            | Self::EmojiPicker
            | Self::SaveReplay
            | Self::ChooseReplay
            | Self::ScreenshotScreen
            | Self::ScreenshotRegion
            | Self::RecordScreen
            | Self::RecordRegion
            | Self::ToggleTranslate
            | Self::TranslateRegion
            | Self::ColorPicker
            | Self::ScanCode
            | Self::LockScreen => Group::Desktop,
            Self::RaiseVolume
            | Self::LowerVolume
            | Self::RaiseVolumeFinely
            | Self::LowerVolumeFinely
            | Self::ToggleMute
            | Self::ToggleMicrophone
            | Self::PlayPause
            | Self::PauseMedia
            | Self::StopMedia
            | Self::NextTrack
            | Self::PreviousTrack
            | Self::SeekForward
            | Self::SeekBackward
            | Self::RaiseBrightness
            | Self::LowerBrightness
            | Self::RaiseBrightnessFinely
            | Self::LowerBrightnessFinely
            | Self::RaiseKeyboardLight
            | Self::LowerKeyboardLight
            | Self::ToggleKeyboardLight => Group::Hardware,
        }
    }

    #[must_use]
    pub fn repeats(self) -> bool {
        matches!(
            self,
            Self::RaiseVolume
                | Self::LowerVolume
                | Self::RaiseVolumeFinely
                | Self::LowerVolumeFinely
                | Self::RaiseBrightness
                | Self::LowerBrightness
                | Self::RaiseBrightnessFinely
                | Self::LowerBrightnessFinely
                | Self::RaiseKeyboardLight
                | Self::LowerKeyboardLight
                | Self::ResizeWider
                | Self::ResizeNarrower
                | Self::ResizeTaller
                | Self::ResizeShorter
        )
    }

    #[must_use]
    pub fn is_hardware(self) -> bool {
        self.group() == Group::Hardware
    }

    #[must_use]
    pub fn describe(self) -> ShortcutInfo {
        let (name, chord, summary) = match self {
            Self::Quit => ("quit", "Ctrl+Alt+Backspace", "Ends the session"),
            Self::StopDesktop => (
                "stop-desktop",
                "Ctrl+Alt+R",
                "Stops the desktop — the wallpaper, the taskbar and the launcher — and \
                 leaves every window where it is",
            ),
            Self::SpawnTerminal => ("spawn-terminal", "Super+Return", "Starts $TERMINAL"),
            Self::CloseWindow => (
                "close-window",
                "Super+Q",
                "Asks the focused window to close",
            ),
            Self::ToggleFullscreen => (
                "toggle-fullscreen",
                "Super+F",
                "Puts the focused window full screen, or takes it back",
            ),
            Self::ToggleMaximize => (
                "toggle-maximize",
                "Super+M",
                "Maximizes the focused window, or takes it back",
            ),
            Self::ToggleFloating => (
                "toggle-floating",
                "Super+Space",
                "Takes the focused window out of the tiling, or puts it back",
            ),
            Self::SwitchWindows => (
                "switch-windows",
                "Alt+Tab",
                "Goes back to the window used before; holding Alt, each Tab goes one window \
                 further back, and letting Alt go switches to the chosen one",
            ),
            Self::SwitchWindowsBack => (
                "switch-windows-back",
                "Alt+Shift+Tab",
                "Goes to the window used longest ago; holding Alt, each Tab goes one window \
                 more recent",
            ),
            Self::FocusLeft => (
                "focus-left",
                "Super+Left",
                "Focuses the tile to the left, going on to the next display past the edge; \
                 with scrolling, the column to the left, scrolled into view",
            ),
            Self::FocusRight => (
                "focus-right",
                "Super+Right",
                "Focuses the tile to the right, going on to the next display past the edge; \
                 with scrolling, the column to the right, scrolled into view",
            ),
            Self::FocusUp => (
                "focus-up",
                "Super+Up",
                "Focuses the tile above, going on to the next display past the edge; with \
                 scrolling, the window above in the same column",
            ),
            Self::FocusDown => (
                "focus-down",
                "Super+Down",
                "Focuses the tile below, going on to the next display past the edge; with \
                 scrolling, the window below in the same column",
            ),
            Self::MoveLeft => (
                "move-left",
                "Super+Ctrl+Left",
                "Swaps the focused tile with the one to the left, or sends it to the next \
                 display past the edge; with scrolling, moves its column one place left",
            ),
            Self::MoveRight => (
                "move-right",
                "Super+Ctrl+Right",
                "Swaps the focused tile with the one to the right, or sends it to the next \
                 display past the edge; with scrolling, moves its column one place right",
            ),
            Self::MoveUp => (
                "move-up",
                "Super+Ctrl+Up",
                "Swaps the focused tile with the one above, or sends it to the next display \
                 past the edge; with scrolling, moves it up within its column",
            ),
            Self::MoveDown => (
                "move-down",
                "Super+Ctrl+Down",
                "Swaps the focused tile with the one below, or sends it to the next display \
                 past the edge; with scrolling, moves it down within its column",
            ),
            Self::ResizeWider => (
                "resize-wider",
                "Super+Shift+Right",
                "Makes the focused tile or column wider, again and again while held",
            ),
            Self::ResizeNarrower => (
                "resize-narrower",
                "Super+Shift+Left",
                "Makes the focused tile or column narrower, again and again while held",
            ),
            Self::ResizeTaller => (
                "resize-taller",
                "Super+Shift+Down",
                "Makes the focused tile taller, again and again while held",
            ),
            Self::ResizeShorter => (
                "resize-shorter",
                "Super+Shift+Up",
                "Makes the focused tile shorter, again and again while held",
            ),
            Self::ToggleSplit => (
                "toggle-split",
                "Super+J",
                "Turns the split the focused tile shares between side by side and one above \
                 the other",
            ),
            Self::SwapSplit => (
                "swap-split",
                "Super+Shift+J",
                "Swaps the two sides of the split the focused tile shares",
            ),
            Self::PreselectLeft => (
                "preselect-left",
                "Super+Alt+Left",
                "Opens the next window to the left of the focused tile; pressed again, \
                 forgets it",
            ),
            Self::PreselectRight => (
                "preselect-right",
                "Super+Alt+Right",
                "Opens the next window to the right of the focused tile; pressed again, \
                 forgets it",
            ),
            Self::PreselectUp => (
                "preselect-up",
                "Super+Alt+Up",
                "Opens the next window above the focused tile; pressed again, forgets it",
            ),
            Self::PreselectDown => (
                "preselect-down",
                "Super+Alt+Down",
                "Opens the next window below the focused tile; pressed again, forgets it",
            ),
            Self::MoveToRoot => (
                "move-to-root",
                "Super+Shift+Return",
                "Gives the focused tile the whole half of the display it is in and gathers \
                 the other tiles in the other half",
            ),
            Self::EqualizeSplits => (
                "equalize-splits",
                "Super+Shift+E",
                "Divides every split on the focused tile's workspace in half again",
            ),
            Self::ConsumeOrExpelLeft => (
                "consume-or-expel-left",
                "Super+[",
                "Stacks a lone window into the column to the left, or takes a stacked one out \
                 into a column of its own on the left",
            ),
            Self::ConsumeOrExpelRight => (
                "consume-or-expel-right",
                "Super+]",
                "Stacks a lone window into the column to the right, or takes a stacked one out \
                 into a column of its own on the right",
            ),
            Self::SwitchColumnWidth => (
                "switch-column-width",
                "Super+Alt+R",
                "Widens the focused column to the next of a third, a half and two thirds of the \
                 display",
            ),
            Self::ToggleOverview => (
                "toggle-overview",
                "Super+Tab",
                "Shows every window and workspace at once, or takes it back",
            ),
            Self::EditDesk => (
                "edit-desk",
                "Super+W",
                "Shows the desktop's widgets and wallpapers to arrange, or takes them back",
            ),
            Self::ToggleLauncher => (
                "toggle-launcher",
                "Super+P",
                "Shows the desktop's launcher, or takes it back",
            ),
            Self::ToggleKeyboard => (
                "toggle-keyboard",
                "Super+K",
                "Shows the desktop's on-screen keyboard, or takes it back",
            ),
            Self::ClipboardHistory => (
                "clipboard-history",
                "Super+V",
                "Shows what has been on the clipboard, to put one of them back",
            ),
            Self::EmojiPicker => (
                "emoji-picker",
                "Super+.",
                "Shows the desktop's emoji picker, to put one where the typing is",
            ),
            Self::ScreenshotScreen => (
                "screenshot-screen",
                "Super+S",
                "Takes a picture of the whole screen",
            ),
            Self::ScreenshotRegion => (
                "screenshot-region",
                "Super+Shift+S",
                "Asks which rectangle or window to take a picture of",
            ),
            Self::RecordScreen => (
                "record-screen",
                "Super+R",
                "Starts recording the whole screen, or stops the recording that is running",
            ),
            Self::RecordRegion => (
                "record-region",
                "Super+Shift+R",
                "Asks which rectangle or window to record",
            ),
            Self::SaveReplay => (
                "save-replay",
                "Super+Alt+G",
                "Saves what the instant replay kept of what is in front: the focused window or \
                 the display it is on",
            ),
            Self::ChooseReplay => (
                "choose-replay",
                "Super+G",
                "Shows what the instant replay kept, to cut a part of it and save it",
            ),
            Self::ToggleTranslate => (
                "toggle-translate",
                "Super+T",
                "Shows the desktop's translation window, or takes it back",
            ),
            Self::TranslateRegion => (
                "translate-region",
                "Super+Shift+T",
                "Asks which rectangle or window to translate the text in",
            ),
            Self::ColorPicker => (
                "color-picker",
                "Super+Shift+C",
                "Picks a colour from the screen and copies it, or opens the colour editor",
            ),
            Self::ScanCode => (
                "scan-code",
                "Super+Shift+Q",
                "Freezes the screen and reads the QR codes and barcodes on it",
            ),
            Self::LockScreen => (
                "lock-screen",
                "Super+L",
                "Locks the screen until the password is typed again",
            ),
            Self::RaiseVolume => (
                "raise-volume",
                "VolumeUp",
                "Raises the sound output's volume by one step",
            ),
            Self::LowerVolume => (
                "lower-volume",
                "VolumeDown",
                "Lowers the sound output's volume by one step",
            ),
            Self::RaiseVolumeFinely => (
                "raise-volume-finely",
                "Shift+VolumeUp",
                "Raises the sound output's volume by one percent",
            ),
            Self::LowerVolumeFinely => (
                "lower-volume-finely",
                "Shift+VolumeDown",
                "Lowers the sound output's volume by one percent",
            ),
            Self::ToggleMute => (
                "toggle-mute",
                "VolumeMute",
                "Mutes the sound output, or unmutes it",
            ),
            Self::ToggleMicrophone => (
                "toggle-microphone",
                "MicMute",
                "Mutes the microphone, or unmutes it",
            ),
            Self::PlayPause => (
                "play-pause",
                "PlayPause",
                "Plays or pauses the media player in use",
            ),
            Self::PauseMedia => (
                "pause-media",
                "MediaPause",
                "Pauses the media player in use",
            ),
            Self::StopMedia => ("stop-media", "MediaStop", "Stops the media player in use"),
            Self::NextTrack => (
                "next-track",
                "NextTrack",
                "Skips to the next track of the media player in use",
            ),
            Self::PreviousTrack => (
                "previous-track",
                "PreviousTrack",
                "Goes back to the previous track of the media player in use",
            ),
            Self::SeekForward => (
                "seek-forward",
                "FastForward",
                "Skips ahead in what the media player in use is playing",
            ),
            Self::SeekBackward => (
                "seek-backward",
                "Rewind",
                "Skips back in what the media player in use is playing",
            ),
            Self::RaiseBrightness => (
                "raise-brightness",
                "BrightnessUp",
                "Brightens the display the pointer is on by one step",
            ),
            Self::LowerBrightness => (
                "lower-brightness",
                "BrightnessDown",
                "Dims the display the pointer is on by one step",
            ),
            Self::RaiseBrightnessFinely => (
                "raise-brightness-finely",
                "Shift+BrightnessUp",
                "Brightens the display the pointer is on by one percent",
            ),
            Self::LowerBrightnessFinely => (
                "lower-brightness-finely",
                "Shift+BrightnessDown",
                "Dims the display the pointer is on by one percent",
            ),
            Self::RaiseKeyboardLight => (
                "raise-keyboard-light",
                "KbdBrightnessUp",
                "Brightens the keyboard's backlight by one step",
            ),
            Self::LowerKeyboardLight => (
                "lower-keyboard-light",
                "KbdBrightnessDown",
                "Dims the keyboard's backlight by one step",
            ),
            Self::ToggleKeyboardLight => (
                "toggle-keyboard-light",
                "KbdLight",
                "Turns the keyboard's backlight off, or back on",
            ),
            Self::ShowWorkspace(number) => {
                return ShortcutInfo {
                    name: Cow::Owned(format!("{WORKSPACE}{number}")),
                    chord: Cow::Owned(format!("Super+{}", digit(number))),
                    summary: Cow::Owned(format!(
                        "Shows workspace {number} on the display the pointer is on"
                    )),
                    group: Group::Workspace,
                };
            }
            Self::MoveToWorkspace(number) => {
                return ShortcutInfo {
                    name: Cow::Owned(format!("{MOVE_TO_WORKSPACE}{number}")),
                    chord: Cow::Owned(format!("Super+Shift+{}", digit(number))),
                    summary: Cow::Owned(format!("Sends the focused window to workspace {number}")),
                    group: Group::Workspace,
                };
            }
        };
        ShortcutInfo {
            name: Cow::Borrowed(name),
            chord: Cow::Borrowed(chord),
            summary: Cow::Borrowed(summary),
            group: self.group(),
        }
    }

    #[must_use]
    pub fn is_published(self) -> bool {
        matches!(self.group(), Group::Desktop | Group::Hardware)
    }

    #[must_use]
    pub fn is_available_in(self, profile: Profile) -> bool {
        profile.is_full()
            || !matches!(
                self.group(),
                Group::Tiling
                    | Group::Dwindle
                    | Group::Columns
                    | Group::Workspace
                    | Group::Desktop
                    | Group::Hardware
            ) && self != Self::ToggleFloating
    }
}

fn digit(number: u8) -> char {
    char::from_digit(u32::from(number % 10), 10).unwrap_or('0')
}

impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.describe().name)
    }
}

impl FromStr for Shortcut {
    type Err = UnknownShortcut;

    fn from_str(name: &str) -> Result<Self, UnknownShortcut> {
        let unknown = || UnknownShortcut(name.to_owned());
        if let Some(number) = name.strip_prefix(MOVE_TO_WORKSPACE) {
            return numbered(number)
                .map(Self::MoveToWorkspace)
                .ok_or_else(unknown);
        }
        if let Some(number) = name.strip_prefix(WORKSPACE) {
            return numbered(number)
                .map(Self::ShowWorkspace)
                .ok_or_else(unknown);
        }
        NAMED
            .into_iter()
            .find(|shortcut| shortcut.describe().name == name)
            .ok_or_else(unknown)
    }
}

fn numbered(number: &str) -> Option<u8> {
    number
        .parse()
        .ok()
        .filter(|number| (1..=WORKSPACES).contains(number))
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("no shortcut named `{0}`")]
pub struct UnknownShortcut(pub String);

impl Serialize for Shortcut {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.describe().name)
    }
}

impl<'de> Deserialize<'de> for Shortcut {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let name = String::deserialize(deserializer)?;
        name.parse().map_err(|_| {
            D::Error::invalid_value(Unexpected::Str(&name), &"the name of a session shortcut")
        })
    }
}

#[must_use]
pub fn activated(event: &Event) -> Option<Activation> {
    PROTOCOL.decode_event(event, ACTIVATED)
}

pub fn claim(seam: &SeamClient, shortcuts: &[Shortcut]) {
    PROTOCOL.notify_with(seam, CLAIM, shortcuts);
}
