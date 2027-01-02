use cli_command::Shell;

use crate::shipped::{
    APPLICATIONS_DIRECTORY, About, Completion, Component, Contents, DataFile, Offer, PORTALS,
    Program, SymbolicIcon, data_file, helper, icon, named,
};

const MIME_PACKAGES: &str = "share/mime/packages";

const DBUS_SERVICES: &str = "share/dbus-1/services";

const USER_UNITS: &str = "share/systemd/user";

const SYSTEM_BUS_POLICIES: &str = "share/dbus-1/system.d";

const SYSTEM_BUS_SERVICES: &str = "share/dbus-1/system-services";

const SYSTEM_UNITS: &str = "lib/systemd/system";

pub(crate) const COMPONENTS: &[Component] = &[
    BASE,
    FILES,
    SETTINGS,
    UPDATES,
    TERMINAL,
    application(
        "browser",
        Offer::Selected,
        &[named("rikka-browser", "rikka-browser")],
        &[data_file(
            "apps/system/browser/rikka-browser.desktop",
            APPLICATIONS_DIRECTORY,
        )],
        &[icon("rikka-browser", "explore")],
    ),
    application(
        "viewer",
        Offer::Selected,
        &[named("rikka-viewer", "rikka-viewer")],
        &[
            data_file(
                "apps/system/viewer/rikka-viewer.desktop",
                APPLICATIONS_DIRECTORY,
            ),
            data_file("apps/system/viewer/rikka-viewer.xml", MIME_PACKAGES),
        ],
        &[icon("rikka-viewer", "image")],
    ),
    application(
        "calculator",
        Offer::Selected,
        &[named("rikka-calculator", "rikka-calculator")],
        &[data_file(
            "apps/system/calculator/rikka-calculator.desktop",
            APPLICATIONS_DIRECTORY,
        )],
        &[icon("rikka-calculator", "calculate")],
    ),
    application(
        "notepad",
        Offer::Selected,
        &[named("rikka-notepad", "rikka-notepad")],
        &[data_file(
            "apps/system/notepad/rikka-notepad.desktop",
            APPLICATIONS_DIRECTORY,
        )],
        &[icon("rikka-notepad", "edit_note")],
    ),
    application(
        "task-manager",
        Offer::Selected,
        &[named("rikka-task-manager", "rikka-task-manager")],
        &[data_file(
            "apps/system/task-manager/rikka-task-manager.desktop",
            APPLICATIONS_DIRECTORY,
        )],
        &[icon("rikka-task-manager", "monitoring")],
    ),
    application(
        "packages",
        Offer::Selected,
        &[named("rikka-packages", "rikka-packages")],
        &[data_file(
            "apps/system/packages/rikka-packages.desktop",
            APPLICATIONS_DIRECTORY,
        )],
        &[icon("rikka-packages", "package_2")],
    ),
    application(
        "video-editor",
        Offer::Selected,
        &[named("rikka-video-editor", "rikka-video-editor")],
        &[data_file(
            "apps/general/video-editor/rikka-video-editor.desktop",
            APPLICATIONS_DIRECTORY,
        )],
        &[icon("rikka-video-editor", "movie_edit")],
    )
    .on_windows(),
    application(
        "music",
        Offer::Selected,
        &[named("rikka-music", "rikka-music")],
        &[data_file(
            "apps/system/music/rikka-music.desktop",
            APPLICATIONS_DIRECTORY,
        )],
        &[icon("rikka-music", "music_note")],
    ),
    application(
        "social",
        Offer::Selected,
        &[named("rikka-social", "rikka-social")],
        &[data_file(
            "apps/system/social/rikka-social.desktop",
            APPLICATIONS_DIRECTORY,
        )],
        &[icon("rikka-social", "forum")],
    ),
    application(
        "paint",
        Offer::Selected,
        &[named("rikka-paint", "rikka-paint")],
        &[data_file(
            "apps/general/paint/rikka-paint.desktop",
            APPLICATIONS_DIRECTORY,
        )],
        &[icon("rikka-paint", "brush")],
    )
    .on_windows(),
    application(
        "ade",
        Offer::Offered,
        &[
            named("rikka-ade", "rikka-ade"),
            named("rikka-ade-askpass", "rikka-ade-askpass"),
            named("rikka-ade-studio", "rikka-ade-studio"),
        ],
        &[data_file(
            "apps/system/ade/rikka-ade.desktop",
            APPLICATIONS_DIRECTORY,
        )],
        &[icon("rikka-ade", "code")],
    ),
    application(
        "animator",
        Offer::Offered,
        &[named("rikka-animator", "rikka-animator")],
        &[
            data_file(
                "apps/general/animator/rikka-animator.desktop",
                APPLICATIONS_DIRECTORY,
            ),
            data_file("apps/general/animator/rikka-animator.xml", MIME_PACKAGES),
        ],
        &[icon("rikka-animator", "sprint")],
    )
    .on_windows(),
    application(
        "proton",
        Offer::Offered,
        &[named("rikka-proton", "rikka-proton")],
        &[data_file(
            "apps/system/proton/rikka-proton.desktop",
            APPLICATIONS_DIRECTORY,
        )],
        &[icon("rikka-proton", "shield_lock")],
    ),
    application(
        "remote-viewer",
        Offer::Required,
        &[named("rikka-remote-viewer", "rikka-remote-viewer")],
        &[data_file(
            "apps/general/remote/rikka-remote-viewer.desktop",
            APPLICATIONS_DIRECTORY,
        )],
        &[icon("rikka-remote-viewer", "connected_tv")],
    )
    .on_windows(),
    REMOTE,
    REPLAY,
    INSTALLER,
];

const fn application(
    id: &'static str,
    offer: Offer,
    programs: &'static [Program],
    data: &'static [DataFile],
    icons: &'static [SymbolicIcon],
) -> Component {
    Component {
        id,
        about: About::Entry,
        offer,
        windows: false,
        pam: &[],
        session: Contents {
            programs,
            data,
            icons,
            ..Contents::EMPTY
        },
        system: Contents::EMPTY,
    }
}

const BASE: Component = Component {
    id: Component::BASE,
    about: About::Text {
        name: "Rikka desktop",
        summary: "Compositor, shell, keyring, screen sharing and system services",
    },
    offer: Offer::Required,
    windows: false,
    pam: &["rikka-lock"],
    session: Contents {
        programs: &[
            named("rikka-android", "rikka-android"),
            named("rikka-android-desk", "rikka-android-desk"),
            named("rikka-portal-cast", "rikka-portal-cast"),
            named("rikka-cli", "rikka"),
            named("rikka-compositor", "rikka-compositor"),
            named("rikka-keyring", "rikka-keyring"),
            named("rikka-nt", "rikka-nt"),
            helper("rikka-nt-ring0", "lib/rikka/nt"),
            named("rikka-shell", "rikka-shell"),
            named("rikka-windows", "rikka-windows"),
        ],
        data: &[
            data_file(
                "apps/system/android/rikka-android-desk.desktop",
                APPLICATIONS_DIRECTORY,
            ),
            data_file(
                "apps/system/windows/rikka-windows.desktop",
                APPLICATIONS_DIRECTORY,
            ),
            data_file("system/rikka-cast/rikka-cast.portal", PORTALS),
            data_file(
                "system/rikka-compositor/mimeapps.list",
                APPLICATIONS_DIRECTORY,
            ),
            data_file(
                "system/rikka-compositor/rikka-xdg-terminals.list",
                "share/xdg-terminal-exec",
            ),
            data_file(
                "system/rikka-compositor/rikka.desktop",
                "share/wayland-sessions",
            ),
            data_file(
                "system/rikka-compositor/rikka-portals.conf",
                "share/xdg-desktop-portal",
            ),
            data_file("system/rikka-compositor/rikka-session.target", USER_UNITS),
            data_file(
                "system/rikka-compositor/rikka-session-shutdown.target",
                USER_UNITS,
            ),
        ],
        templates: &[
            data_file(
                "system/rikka-cast/org.freedesktop.impl.portal.desktop.rikkacast.service.in",
                DBUS_SERVICES,
            ),
            data_file("system/rikka-cast/rikka-portal-cast.service.in", USER_UNITS),
            data_file(
                "system/rikka-keyring/org.freedesktop.secrets.service.in",
                DBUS_SERVICES,
            ),
            data_file("system/rikka-keyring/rikka-keyring.service.in", USER_UNITS),
        ],
        completions: &[
            Completion {
                shell: Shell::Bash,
                file: "rikka",
                into: "share/bash-completion/completions",
            },
            Completion {
                shell: Shell::Fish,
                file: "rikka.fish",
                into: "share/fish/vendor_completions.d",
            },
            Completion {
                shell: Shell::Zsh,
                file: "_rikka",
                into: "share/zsh/site-functions",
            },
        ],
        icons: &[
            icon("rikka-android-desk", "android"),
            icon("rikka-windows", "window"),
        ],
    },
    system: Contents {
        programs: &[
            named("rikka-boost", "rikka-boost"),
            named("rikka-file-admin", "rikka-file-admin"),
            named("rikka-nixctl", "rikka-nixctl"),
            named("rikka-pam-helper", "rikka-pam-helper"),
            named("rikka-windows-setup", "rikka-windows-setup"),
        ],
        data: &[
            data_file(
                "system/rikka-boost/os.rikka.Boost1.conf",
                SYSTEM_BUS_POLICIES,
            ),
            data_file(
                "system/rikka-file-admin/os.rikka.FileAdmin1.conf",
                SYSTEM_BUS_POLICIES,
            ),
            data_file(
                "system/rikka-file-admin/os.rikka.file-admin.policy",
                "share/polkit-1/actions",
            ),
            data_file(
                "system/rikka-nixctl/os.rikka.Nix1.conf",
                SYSTEM_BUS_POLICIES,
            ),
            data_file(
                "system/rikka-nixctl/os.rikka.nix.policy",
                "share/polkit-1/actions",
            ),
            data_file(
                "system/rikka-windows-setup/os.rikka.WindowsSetup1.conf",
                SYSTEM_BUS_POLICIES,
            ),
            data_file(
                "system/rikka-windows-setup/os.rikka.windows-setup.policy",
                "share/polkit-1/actions",
            ),
        ],
        templates: &[
            data_file(
                "system/rikka-boost/os.rikka.Boost1.service.in",
                SYSTEM_BUS_SERVICES,
            ),
            data_file("system/rikka-boost/rikka-boost.service.in", SYSTEM_UNITS),
            data_file(
                "system/rikka-file-admin/os.rikka.FileAdmin1.service.in",
                SYSTEM_BUS_SERVICES,
            ),
            data_file(
                "system/rikka-file-admin/rikka-file-admin.service.in",
                SYSTEM_UNITS,
            ),
            data_file(
                "system/rikka-nixctl/os.rikka.Nix1.service.in",
                SYSTEM_BUS_SERVICES,
            ),
            data_file("system/rikka-nixctl/rikka-nixctl.service.in", SYSTEM_UNITS),
            data_file(
                "system/rikka-windows-setup/os.rikka.WindowsSetup1.service.in",
                SYSTEM_BUS_SERVICES,
            ),
            data_file(
                "system/rikka-windows-setup/rikka-windows-setup.service.in",
                SYSTEM_UNITS,
            ),
        ],
        ..Contents::EMPTY
    },
};

const FILES: Component = Component {
    id: "files",
    about: About::Entry,
    offer: Offer::Required,
    windows: false,
    pam: &[],
    session: Contents {
        programs: &[
            named("rikka-files", "rikka-files"),
            named("rikka-file-dialog", "rikka-file-dialog"),
            named("rikka-open", "rikka-open"),
            named("rikka-portal-files", "rikka-portal-files"),
            named("rikka-video-thumbnailer", "rikka-video-thumbnailer"),
        ],
        data: &[
            data_file(
                "apps/system/files/rikka-files.desktop",
                APPLICATIONS_DIRECTORY,
            ),
            data_file(
                "apps/system/files/crates/files-portal/rikka-files.portal",
                PORTALS,
            ),
        ],
        templates: &[
            data_file(
                "apps/system/files/crates/files-portal/org.freedesktop.impl.portal.desktop.rikkafiles.service.in",
                DBUS_SERVICES,
            ),
            data_file(
                "apps/system/files/crates/files-portal/rikka-portal-files.service.in",
                USER_UNITS,
            ),
            data_file(
                "apps/system/files/crates/files-video-thumbnailer/rikka-video.thumbnailer.in",
                "share/thumbnailers",
            ),
        ],
        icons: &[icon("rikka-files", "folder")],
        ..Contents::EMPTY
    },
    system: Contents::EMPTY,
};

const SETTINGS: Component = application(
    "settings",
    Offer::Required,
    &[named("rikka-settings", "rikka-settings")],
    &[data_file(
        "apps/system/settings/rikka-settings.desktop",
        APPLICATIONS_DIRECTORY,
    )],
    &[icon("rikka-settings", "settings")],
);

const UPDATES: Component = application(
    "updates",
    Offer::Required,
    &[named("rikka-updates", "rikka-updates")],
    &[data_file(
        "apps/system/updates/rikka-updates.desktop",
        APPLICATIONS_DIRECTORY,
    )],
    &[icon("rikka-updates", "system_update")],
);

const TERMINAL: Component = application(
    "terminal",
    Offer::Required,
    &[named("rikka-terminal", "rikka-terminal")],
    &[data_file(
        "apps/system/terminal/rikka-terminal.desktop",
        APPLICATIONS_DIRECTORY,
    )],
    &[icon("rikka-terminal", "terminal")],
);

const INSTALLER: Component = Component {
    id: "installer",
    about: About::Text {
        name: "RikkaOS installer",
        summary: "Installs RikkaOS",
    },
    offer: Offer::Live,
    windows: false,
    pam: &[],
    session: Contents {
        programs: &[named("rikka-installer", "rikka-installer")],
        ..Contents::EMPTY
    },
    system: Contents::EMPTY,
};

const REMOTE: Component = Component {
    id: "remote",
    about: About::Text {
        name: "Remote desktop server",
        summary: "Shares this session with Rikka Remote Viewer",
    },
    offer: Offer::Required,
    windows: false,
    pam: &["rikka-remote"],
    session: Contents {
        programs: &[named("rikka-remote", "rikka-remote")],
        templates: &[data_file(
            "system/rikka-remote/rikka-remote.service.in",
            USER_UNITS,
        )],
        ..Contents::EMPTY
    },
    system: Contents::EMPTY,
};

const REPLAY: Component = Component {
    id: "replay",
    about: About::Text {
        name: "Instant replay",
        summary: "Keeps the last few minutes of the screen in memory to save as a clip",
    },
    offer: Offer::Required,
    windows: false,
    pam: &[],
    session: Contents {
        programs: &[named("rikka-replay", "rikka-replay")],
        templates: &[data_file(
            "system/rikka-replay/rikka-replay.service.in",
            USER_UNITS,
        )],
        ..Contents::EMPTY
    },
    system: Contents::EMPTY,
};
