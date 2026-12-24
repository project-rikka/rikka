mod appearance;
mod language;
mod logging;

use rikka_session::profile::Profile;
use rikka_tray::Tray;
use shell_apps::Apps;
use shell_bar::Taskbar;
use shell_capture::Capture;
use shell_clipboard::ClipboardManager;
use shell_color_picker::ColorPicker;
use shell_desk::Desk;
use shell_desk_editor::DeskEditor;
use shell_emoji::Emoji;
use shell_feeds::{Daemons, Feeds};
use shell_ime::{InputMethod, InputMethods};
use shell_keyboard::OnScreenKeyboard;
use shell_kit::launch::LaunchService;
use shell_kit::{SessionLock, Shell};
use shell_launcher::Search;
use shell_lock::{KeyringPrompt, ScreenLock};
use shell_markup::{Editing, Markup};
use shell_media_keys::MediaKeys;
use shell_notifications::{History, NotificationCenter, Quiet};
use shell_overview::Overview;
use shell_polkit::PolkitAgent;
use shell_power_saving::PowerSaving;
use shell_runtime::Result;
use shell_switcher::Switcher;
use shell_system_update::SystemUpdates;
use shell_trim::{InstantReplay, Trim};
use shell_wallpaper::{Backdrop, MaterialTheme};

const NAME: &str = "rikka-shell";

rikka_heap::global_allocator!();

fn main() -> Result<()> {
    rikka_heap::return_large_glibc_blocks();
    logging::install();
    if let Err(error) = rikka_open_files::raise_limit() {
        tracing::warn!("cannot raise the limit of open files: {error}");
    }

    shell_runtime::run(NAME, || match Profile::from_environment() {
        Profile::Full => desktop(),
        Profile::Simple => simple(),
    })
}

fn desktop() -> Shell {
    let shell = Shell::new(NAME)
        .settings(appearance::schema())
        .settings(language::schema());

    let (shell, apps) = Apps::follow(shell);
    let daemons = Daemons::start();
    let (shell, feeds) = Feeds::follow(shell, daemons.clone());
    let session_lock = SessionLock::default();
    let lockscreen = ScreenLock::new(daemons.power().clone(), session_lock.clone());
    let power_saving = PowerSaving::new(daemons.clone(), feeds.services.profiles().clone());
    let backdrop = Backdrop::beside_taskbar();
    let material = MaterialTheme::following(backdrop.shown_on());
    let desk = Desk::new(shell.seam(), feeds.clone(), backdrop.shown_on());
    let desk_scene = desk.desk_scene();

    let quiet = Quiet::default();
    let history = History::default();
    let editing = Editing::new();
    let methods = InputMethods::default();
    let capture = Capture::new(editing.clone(), daemons.network().clone());

    language::follow(appearance::follow(shell))
        .service(LaunchService::new())
        .feature(backdrop)
        .feature(material)
        .feature(power_saving)
        .feature(MediaKeys::new(feeds.clone()))
        .feature(Taskbar {
            recording: capture.recording(),
            daemons,
            feeds,
            tray: Tray::start(),
            apps: apps.clone(),
            quiet: quiet.clone(),
            history: history.clone(),
            methods: methods.clone(),
        })
        .feature(Search::new(apps.clone()))
        .feature(Overview::new(desk_scene.clone()))
        .feature(Switcher::new(apps.clone()))
        .feature(desk)
        .feature(DeskEditor::new(desk_scene))
        .feature(NotificationCenter::new(apps.clone(), quiet, history))
        .feature(SystemUpdates)
        .feature(ClipboardManager::new())
        .feature(Emoji::new())
        .feature(OnScreenKeyboard::new())
        .feature(InputMethod::new(apps.installed().clone(), methods))
        .feature(capture)
        .feature(Markup::new(editing))
        .feature(Trim::new())
        .feature(InstantReplay::new())
        .feature(ColorPicker::new())
        .feature(PolkitAgent::new())
        .feature(lockscreen)
        .feature(KeyringPrompt::new(session_lock))
}

fn simple() -> Shell {
    tracing::info!("simple session, installing the wallpaper and notifications");
    let shell = Shell::new(NAME)
        .settings(appearance::schema())
        .settings(language::schema());
    let (shell, apps) = Apps::follow(shell);
    language::follow(appearance::follow(shell))
        .feature(Backdrop::alone())
        .feature(NotificationCenter::new(
            apps,
            Quiet::default(),
            History::default(),
        ))
}
