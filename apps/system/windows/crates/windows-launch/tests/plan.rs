use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use windows_launch::{
    Capabilities, Context, Error, Feature, Host, Kind, Plan, Reason, Request, Skipped, Target,
    Wineserver, plan, plan_wineserver,
};
use windows_prefix::{Access, DriveLetter, Grant, GrantTarget, Prefix};
use windows_runner::{Family, Runner, Version};
use windows_runtime::{InstalledRuntime, RuntimeId, Runtimes};
use windows_settings::{
    Display, DisplayDriver, Gamescope, LaunchSettings, MangoHud, OverlayDetail, OverlayPosition,
    Resolution, ScaleFilter, Sharpness, Upscaling, WindowMode,
};

use crate::support::{DXVK_LOW_LATENCY, Fixture, NVAPI, PROTONFIXES, WINEWAYLAND};

const FULL: [&str; 4] = [WINEWAYLAND, NVAPI, PROTONFIXES, DXVK_LOW_LATENCY];

const GAME: &str = "C:\\Games\\game.exe";

struct Scene {
    fixture: Fixture,
    prefix: Prefix,
}

impl Scene {
    fn new() -> Scene {
        let fixture = Fixture::new();
        let prefix = fixture.prefix("Game");
        std::fs::create_dir_all(prefix.drive_c()).expect("drive c");
        Scene { fixture, prefix }
    }

    fn plan(
        &self,
        runner: &Runner,
        host: &Host,
        grants: &[Grant],
        request: &Request,
    ) -> Result<Plan, Error> {
        self.plan_with(
            runner,
            &self.fixture.runtime,
            host,
            grants,
            request,
            parent(),
        )
    }

    fn plan_with(
        &self,
        runner: &Runner,
        runtime: &InstalledRuntime,
        host: &Host,
        grants: &[Grant],
        request: &Request,
        parent: Vec<(OsString, OsString)>,
    ) -> Result<Plan, Error> {
        let capabilities = Capabilities::inspect(runner, host);
        plan(
            &Context {
                runner,
                runtime,
                prefix: &self.prefix,
                grants,
                host,
                capabilities: &capabilities,
            },
            request,
            parent,
        )
    }
}

fn parent() -> Vec<(OsString, OsString)> {
    [
        ("PATH", "/run/current-system/sw/bin"),
        ("HOME", "/home/player"),
        ("WAYLAND_DISPLAY", "wayland-1"),
        ("DISPLAY", ":0"),
        ("XDG_RUNTIME_DIR", "/run/user/1000"),
        ("LD_PRELOAD", "/lib/libinject.so"),
        ("LD_LIBRARY_PATH", "/lib/rikka"),
        ("VK_LOADER_DRIVERS_SELECT", "*radeon*"),
        ("VK_DRIVER_FILES", "/lib/rikka-mesa/icd.json"),
        (
            "__EGL_VENDOR_LIBRARY_FILENAMES",
            "/lib/rikka-mesa/50_mesa.json",
        ),
        ("GBM_BACKENDS_PATH", "/lib/rikka-mesa/gbm"),
        ("LIBVA_DRIVERS_PATH", "/lib/rikka-mesa/dri"),
        ("RIKKA_MESA_PATH", "/lib/rikka-mesa"),
        ("XDG_DATA_HOME", "/home/player/.local/share"),
        ("WINEPREFIX", "/home/player/.wine"),
        ("PROTON_LOG", "1"),
        ("STEAM_COMPAT_MOUNTS", "/home"),
        ("PRESSURE_VESSEL_SHARE_HOME", "1"),
        ("DXVK_HUD", "fps"),
        ("SteamAppId", "570"),
    ]
    .into_iter()
    .map(|(name, value)| (name.into(), value.into()))
    .collect()
}

fn request(kind: Kind, settings: LaunchSettings) -> Request {
    Request {
        target: Target::Prefix {
            windows_path: GAME.to_owned(),
        },
        arguments: vec!["-windowed".into()],
        working_directory: None,
        kind,
        settings,
    }
}

fn x11() -> LaunchSettings {
    LaunchSettings {
        display: Display {
            driver: DisplayDriver::X11,
            hdr: false,
        },
        ..LaunchSettings::default()
    }
}

fn environment_of(plan: &Plan) -> BTreeMap<String, String> {
    plan.command
        .env
        .iter()
        .map(|(name, value)| {
            (
                name.to_string_lossy().into_owned(),
                value.to_string_lossy().into_owned(),
            )
        })
        .collect()
}

fn argv(plan: &Plan) -> Vec<String> {
    std::iter::once(plan.command.program.as_os_str())
        .chain(plan.command.args.iter().map(OsString::as_os_str))
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect()
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn chain(scene: &Scene, runner: &Runner, host: &Host, verb: &str, target: &[&str]) -> Vec<String> {
    let mut chain = vec![
        text(host.wrapper()),
        text(&scene.fixture.runtime.path.join("_v2-entry-point")),
        format!("--verb={verb}"),
        "--".to_owned(),
        text(&runner.path.join("proton")),
        verb.to_owned(),
    ];
    chain.extend(target.iter().map(|part| (*part).to_owned()));
    chain
}

struct Case {
    name: &'static str,
    runner: &'static str,
    evidence: &'static [&'static str],
    settings: LaunchSettings,
    set: &'static [(&'static str, &'static str)],
    unset: &'static [&'static str],
    skipped: Vec<Skipped>,
}

fn skip(feature: Feature, reason: Reason) -> Skipped {
    Skipped { feature, reason }
}

#[test]
fn settings_map_onto_each_family() {
    let wayland_hdr = Display {
        driver: DisplayDriver::Wayland,
        hdr: true,
    };
    let cases = [
        Case {
            name: "ge wayland hdr with overlay and fixes",
            runner: "GE-Proton11-16",
            evidence: &FULL,
            settings: LaunchSettings {
                display: wayland_hdr,
                mangohud: Some(MangoHud {
                    detail: OverlayDetail::Detailed,
                    position: OverlayPosition::TopRight,
                }),
                protonfixes: Some("umu-1245620".to_owned()),
                ..LaunchSettings::default()
            },
            set: &[
                ("PROTON_ENABLE_WAYLAND", "1"),
                ("PROTON_ENABLE_HDR", "1"),
                ("UMU_ID", "umu-1245620"),
                ("SteamAppId", "1245620"),
                ("SteamGameId", "1245620"),
                ("STEAM_COMPAT_APP_ID", "1245620"),
                ("MANGOHUD", "1"),
                ("MANGOHUD_CONFIG", "preset=3,position=top-right"),
            ],
            unset: &["DXVK_HDR", "PROTON_DXVK_GPLASYNC"],
            skipped: vec![],
        },
        Case {
            name: "cachyos signals hdr to dxvk",
            runner: "proton-cachyos-11.0-20261101-slr",
            evidence: &FULL,
            settings: LaunchSettings {
                display: wayland_hdr,
                mangohud: Some(MangoHud {
                    detail: OverlayDetail::Basic,
                    position: OverlayPosition::BottomLeft,
                }),
                ..LaunchSettings::default()
            },
            set: &[
                ("PROTON_ENABLE_WAYLAND", "1"),
                ("DXVK_HDR", "1"),
                ("UMU_ID", "umu-default"),
                ("MANGOHUD_CONFIG", "position=bottom-left"),
            ],
            unset: &["PROTON_ENABLE_HDR", "SteamAppId"],
            skipped: vec![],
        },
        Case {
            name: "valve based runner falls back to x11",
            runner: "UMU-Proton-11.0-1",
            evidence: &FULL,
            settings: LaunchSettings {
                display: wayland_hdr,
                ..LaunchSettings::default()
            },
            set: &[("UMU_ID", "umu-default")],
            unset: &["PROTON_ENABLE_WAYLAND", "DXVK_HDR", "PROTON_ENABLE_HDR"],
            skipped: vec![
                skip(
                    Feature::WaylandDriver,
                    Reason::NotInFamily(Family::UmuProton),
                ),
                skip(Feature::Hdr, Reason::NoHdrOutput),
            ],
        },
        Case {
            name: "missing winewayland keeps x11",
            runner: "GE-Proton11-16",
            evidence: &[NVAPI, PROTONFIXES],
            settings: LaunchSettings::default(),
            set: &[],
            unset: &["PROTON_ENABLE_WAYLAND"],
            skipped: vec![skip(
                Feature::WaylandDriver,
                Reason::MissingFromRunner(WINEWAYLAND),
            )],
        },
        Case {
            name: "dwproton compiles shaders asynchronously",
            runner: "dwproton-11.0-3",
            evidence: &FULL,
            settings: LaunchSettings {
                shader_async: true,
                ..x11()
            },
            set: &[("PROTON_DXVK_GPLASYNC", "1")],
            unset: &["PROTON_ENABLE_WAYLAND"],
            skipped: vec![],
        },
        Case {
            name: "ge has no async shader switch",
            runner: "GE-Proton11-16",
            evidence: &FULL,
            settings: LaunchSettings {
                shader_async: true,
                ..x11()
            },
            set: &[],
            unset: &["PROTON_DXVK_GPLASYNC"],
            skipped: vec![skip(
                Feature::ShaderAsync,
                Reason::NotInFamily(Family::GeProton),
            )],
        },
        Case {
            name: "ge upgrades upscalers and forces nvapi",
            runner: "GE-Proton11-16",
            evidence: &FULL,
            settings: LaunchSettings {
                upscaling: Upscaling {
                    nvapi: true,
                    dlss_upgrade: true,
                    fsr4_upgrade: true,
                    xess_upgrade: true,
                },
                ..x11()
            },
            set: &[
                ("PROTON_FORCE_NVAPI", "1"),
                ("PROTON_DLSS_UPGRADE", "1"),
                ("PROTON_FSR4_UPGRADE", "1"),
                ("PROTON_XESS_UPGRADE", "1"),
            ],
            unset: &[],
            skipped: vec![],
        },
        Case {
            name: "proton-em has no upscaler upgrades",
            runner: "proton-EM-11.0-2",
            evidence: &FULL,
            settings: LaunchSettings {
                upscaling: Upscaling {
                    dlss_upgrade: true,
                    ..Upscaling::default()
                },
                ..x11()
            },
            set: &[],
            unset: &["PROTON_DLSS_UPGRADE"],
            skipped: vec![skip(
                Feature::DlssUpgrade,
                Reason::NotInFamily(Family::ProtonEm),
            )],
        },
        Case {
            name: "outdated runner keeps x11",
            runner: "GE-Proton9-27",
            evidence: &FULL,
            settings: LaunchSettings::default(),
            set: &[],
            unset: &["PROTON_ENABLE_WAYLAND", "UMU_ID"],
            skipped: vec![skip(
                Feature::WaylandDriver,
                Reason::OutdatedRunner {
                    minimum: Version::new("10"),
                },
            )],
        },
        Case {
            name: "unknown runner still learns the steam app",
            runner: "custom-proton",
            evidence: &FULL,
            settings: LaunchSettings {
                protonfixes: Some("umu-292030".to_owned()),
                ..x11()
            },
            set: &[("SteamAppId", "292030"), ("SteamGameId", "292030")],
            unset: &["UMU_ID"],
            skipped: vec![skip(Feature::Protonfixes, Reason::UnknownRunner)],
        },
        Case {
            name: "missing gamescope runs directly",
            runner: "GE-Proton11-16",
            evidence: &FULL,
            settings: LaunchSettings {
                gamescope: Some(Gamescope::default()),
                ..x11()
            },
            set: &[],
            unset: &[],
            skipped: vec![skip(Feature::Gamescope, Reason::MissingTool("gamescope"))],
        },
        Case {
            name: "user environment comes last over a scrubbed parent",
            runner: "GE-Proton11-16",
            evidence: &FULL,
            settings: LaunchSettings {
                environment: BTreeMap::from([
                    ("DXVK_HUD".to_owned(), "full".to_owned()),
                    ("WINEDLLOVERRIDES".to_owned(), "dinput8=n,b".to_owned()),
                ]),
                ..x11()
            },
            set: &[
                ("PATH", "/run/current-system/sw/bin"),
                ("HOME", "/home/player"),
                ("WAYLAND_DISPLAY", "wayland-1"),
                ("DISPLAY", ":0"),
                ("XDG_RUNTIME_DIR", "/run/user/1000"),
                ("DXVK_HUD", "full"),
                ("WINEDLLOVERRIDES", "dinput8=n,b"),
            ],
            unset: &[
                "LD_PRELOAD",
                "LD_LIBRARY_PATH",
                "VK_LOADER_DRIVERS_SELECT",
                "VK_DRIVER_FILES",
                "__EGL_VENDOR_LIBRARY_FILENAMES",
                "GBM_BACKENDS_PATH",
                "LIBVA_DRIVERS_PATH",
                "RIKKA_MESA_PATH",
                "XDG_DATA_HOME",
                "WINEPREFIX",
                "PROTON_LOG",
                "STEAM_COMPAT_MOUNTS",
                "PRESSURE_VESSEL_SHARE_HOME",
                "SteamAppId",
            ],
            skipped: vec![],
        },
    ];

    for case in cases {
        let scene = Scene::new();
        let runner = scene.fixture.runner(case.runner, case.evidence);
        let host = scene.fixture.host();
        let plan = scene
            .plan(&runner, &host, &[], &request(Kind::Program, case.settings))
            .unwrap_or_else(|error| panic!("{}: {error}", case.name));
        let env = environment_of(&plan);
        let base = [
            ("STEAM_COMPAT_DATA_PATH", text(scene.prefix.root())),
            ("STEAM_COMPAT_CLIENT_INSTALL_PATH", String::new()),
            (
                "STEAM_COMPAT_TOOL_PATHS",
                format!(
                    "{}:{}",
                    text(&runner.path),
                    text(&scene.fixture.runtime.path)
                ),
            ),
            ("PRESSURE_VESSEL_HOME", text(&scene.prefix.home())),
        ];
        for (name, value) in base {
            assert_eq!(env.get(name), Some(&value), "{}: {name}", case.name);
        }
        for (name, value) in case.set {
            assert_eq!(
                env.get(*name).map(String::as_str),
                Some(*value),
                "{}: {name}",
                case.name
            );
        }
        for name in case.unset {
            assert!(!env.contains_key(*name), "{}: {name} leaked", case.name);
        }
        assert_eq!(plan.skipped, case.skipped, "{}", case.name);
        assert_eq!(
            argv(&plan),
            chain(
                &scene,
                &runner,
                &host,
                "waitforexitandrun",
                &[GAME, "-windowed"]
            ),
            "{}",
            case.name
        );
        assert_eq!(plan.command.cwd, scene.prefix.drive_c(), "{}", case.name);
    }
}

#[test]
fn gamescope_wraps_the_chain() {
    let scene = Scene::new();
    let runner = scene.fixture.runner("GE-Proton11-16", &FULL);
    let gamescope = scene.fixture.gamescope();
    let mangoapp = scene.fixture.path().join("bin/mangoapp");
    let host = scene
        .fixture
        .host()
        .with_gamescope(&gamescope)
        .with_mangoapp(&mangoapp);
    let settings = LaunchSettings {
        display: Display {
            driver: DisplayDriver::Wayland,
            hdr: true,
        },
        gamescope: Some(Gamescope {
            output: Some(Resolution::new(2560, 1440).expect("output")),
            render: Some(Resolution::new(1280, 720).expect("render")),
            filter: ScaleFilter::Fsr,
            sharpness: Sharpness::new(5).expect("sharpness"),
            frame_limit: Some(60),
            mode: WindowMode::Fullscreen,
            adaptive_sync: true,
        }),
        mangohud: Some(MangoHud {
            detail: OverlayDetail::FrameRate,
            position: OverlayPosition::TopLeft,
        }),
        ..LaunchSettings::default()
    };
    let plan = scene
        .plan(&runner, &host, &[], &request(Kind::Program, settings))
        .expect("planned");
    let mut expected: Vec<String> = [
        text(&gamescope).as_str(),
        "-W",
        "2560",
        "-H",
        "1440",
        "-w",
        "1280",
        "-h",
        "720",
        "-F",
        "fsr",
        "--sharpness",
        "5",
        "--framerate-limit",
        "60",
        "-f",
        "--adaptive-sync",
        "--hdr-enabled",
        "--expose-wayland",
        "--mangoapp",
        "--",
    ]
    .map(str::to_owned)
    .to_vec();
    expected.extend(chain(
        &scene,
        &runner,
        &host,
        "waitforexitandrun",
        &[GAME, "-windowed"],
    ));
    assert_eq!(argv(&plan), expected);
    let env = environment_of(&plan);
    assert_eq!(
        env.get("MANGOHUD_CONFIG").map(String::as_str),
        Some("preset=1,position=top-left")
    );
    assert!(!env.contains_key("MANGOHUD"));
    assert_eq!(env.get("PROTON_ENABLE_HDR").map(String::as_str), Some("1"));
    assert!(plan.skipped.is_empty());

    let windowed = LaunchSettings {
        gamescope: Some(Gamescope {
            mode: WindowMode::Windowed,
            ..Gamescope::default()
        }),
        mangohud: Some(MangoHud::default()),
        ..x11()
    };
    let host = scene.fixture.host().with_gamescope(&gamescope);
    let plan = scene
        .plan(&runner, &host, &[], &request(Kind::Program, windowed))
        .expect("planned");
    assert_eq!(argv(&plan)[1..4], ["-F", "linear", "--"]);
    assert_eq!(
        environment_of(&plan).get("MANGOHUD").map(String::as_str),
        Some("1")
    );
}

#[test]
fn tools_run_in_prefix_without_presentation() {
    let scene = Scene::new();
    let runner = scene.fixture.runner("GE-Proton11-16", &FULL);
    let host = scene
        .fixture
        .host()
        .with_gamescope(scene.fixture.gamescope());
    let request = Request {
        target: Target::Prefix {
            windows_path: "msiexec".to_owned(),
        },
        arguments: vec!["/i".into(), "C:\\setup.msi".into()],
        working_directory: None,
        kind: Kind::Tool,
        settings: LaunchSettings {
            gamescope: Some(Gamescope::default()),
            mangohud: Some(MangoHud::default()),
            shader_async: true,
            ..LaunchSettings::default()
        },
    };
    let plan = scene.plan(&runner, &host, &[], &request).expect("planned");
    assert_eq!(
        argv(&plan),
        chain(
            &scene,
            &runner,
            &host,
            "runinprefix",
            &["msiexec", "/i", "C:\\setup.msi"]
        )
    );
    let env = environment_of(&plan);
    assert_eq!(
        env.get("PROTON_ENABLE_WAYLAND").map(String::as_str),
        Some("1")
    );
    assert!(!env.contains_key("MANGOHUD"));
    assert!(plan.skipped.is_empty());
}

#[test]
fn host_targets_go_through_their_drive_grant() {
    let scene = Scene::new();
    let runner = scene.fixture.runner("GE-Proton11-16", &FULL);
    let host = scene.fixture.host();
    let games = scene.fixture.path().join("games");
    let music = scene.fixture.path().join("music");
    let grants = [
        Grant {
            host_path: games.clone(),
            access: Access::ReadWrite,
            target: GrantTarget::Drive(DriveLetter::new('d').expect("letter")),
        },
        Grant {
            host_path: music.clone(),
            access: Access::ReadOnly,
            target: GrantTarget::Drive(DriveLetter::new('m').expect("letter")),
        },
    ];
    let request = Request {
        target: Target::Host {
            path: games.join("Space Game/bin/game.exe"),
        },
        arguments: Vec::new(),
        working_directory: None,
        kind: Kind::Program,
        settings: x11(),
    };
    let plan = scene
        .plan(&runner, &host, &grants, &request)
        .expect("planned");
    assert_eq!(
        argv(&plan).last().map(String::as_str),
        Some("D:\\Space Game\\bin\\game.exe")
    );
    assert_eq!(plan.command.cwd, games.join("Space Game/bin"));
    let env = environment_of(&plan);
    assert_eq!(
        env.get("STEAM_COMPAT_INSTALL_PATH"),
        Some(&text(&games.join("Space Game/bin")))
    );
    assert_eq!(
        env.get("PRESSURE_VESSEL_FILESYSTEMS_RW"),
        Some(&text(&games))
    );
    assert_eq!(
        env.get("PRESSURE_VESSEL_FILESYSTEMS_RO"),
        Some(&text(&music))
    );

    let elsewhere = Request {
        target: Target::Host {
            path: scene.fixture.path().join("downloads/setup.exe"),
        },
        ..request.clone()
    };
    assert!(matches!(
        scene.plan(&runner, &host, &grants, &elsewhere),
        Err(Error::NotGranted(folder)) if folder == scene.fixture.path().join("downloads")
    ));
    let relative = Request {
        target: Target::Host {
            path: PathBuf::from("game.exe"),
        },
        ..request
    };
    assert!(matches!(
        scene.plan(&runner, &host, &grants, &relative),
        Err(Error::InvalidHostTarget(_))
    ));
}

#[test]
fn invalid_inputs_are_refused() {
    let scene = Scene::new();
    let runner = scene.fixture.runner("GE-Proton11-16", &FULL);
    let host = scene.fixture.host();

    let sniper_root = scene.fixture.path().join("sniper-runtimes");
    let sniper_path =
        Runtimes::new(&sniper_root, scene.fixture.path().join("downloads")).path(RuntimeId::Sniper);
    std::fs::create_dir_all(sniper_path.parent().expect("parent")).expect("runtimes folder");
    crate::support::copy_runtime(&scene.fixture.runtime.path, &sniper_path);
    let sniper = Runtimes::new(&sniper_root, scene.fixture.path().join("downloads"))
        .installed(RuntimeId::Sniper)
        .expect("sniper loads")
        .expect("sniper installed");
    assert!(matches!(
        scene.plan_with(
            &runner,
            &sniper,
            &host,
            &[],
            &request(Kind::Program, x11()),
            parent()
        ),
        Err(Error::RuntimeMismatch {
            wanted: "steamrt4",
            given: "sniper",
            ..
        })
    ));

    let bad_id = LaunchSettings {
        protonfixes: Some("1245620".to_owned()),
        ..x11()
    };
    assert!(matches!(
        scene.plan(&runner, &host, &[], &request(Kind::Program, bad_id)),
        Err(Error::ProtonfixesId(_))
    ));

    let managed = LaunchSettings {
        environment: BTreeMap::from([("PROTON_LOG".to_owned(), "1".to_owned())]),
        ..x11()
    };
    assert!(matches!(
        scene.plan(&runner, &host, &[], &request(Kind::Program, managed)),
        Err(Error::Settings(_))
    ));

    let colon = [Grant {
        host_path: PathBuf::from("/media/disk:1"),
        access: Access::ReadOnly,
        target: GrantTarget::Drive(DriveLetter::new('e').expect("letter")),
    }];
    assert!(matches!(
        scene.plan(&runner, &host, &colon, &request(Kind::Program, x11())),
        Err(Error::Unshareable(_))
    ));
}

#[test]
fn wineserver_runs_inside_the_runtime_on_the_wine_prefix() {
    let scene = Scene::new();
    let runner = scene.fixture.runner("GE-Proton11-16", &FULL);
    let host = scene.fixture.host();
    let capabilities = Capabilities::inspect(&runner, &host);
    let context = Context {
        runner: &runner,
        runtime: &scene.fixture.runtime,
        prefix: &scene.prefix,
        grants: &[],
        host: &host,
        capabilities: &capabilities,
    };
    for (action, flag) in [(Wineserver::Kill, "-k"), (Wineserver::Wait, "-w")] {
        let command = plan_wineserver(&context, action, parent()).expect("planned");
        let argv: Vec<String> = std::iter::once(command.program.as_os_str())
            .chain(command.args.iter().map(OsString::as_os_str))
            .map(|argument| argument.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            argv,
            [
                text(host.wrapper()),
                text(&scene.fixture.runtime.path.join("_v2-entry-point")),
                "--verb=runinprefix".to_owned(),
                "--".to_owned(),
                text(&runner.path.join("files/bin/wineserver")),
                flag.to_owned(),
            ]
        );
        let env: BTreeMap<String, String> = command
            .env
            .iter()
            .map(|(name, value)| {
                (
                    name.to_string_lossy().into_owned(),
                    value.to_string_lossy().into_owned(),
                )
            })
            .collect();
        assert_eq!(
            env.get("WINEPREFIX"),
            Some(&text(&scene.prefix.wine_prefix()))
        );
        assert_eq!(
            env.get("STEAM_COMPAT_DATA_PATH"),
            Some(&text(scene.prefix.root()))
        );
        assert!(!env.contains_key("LD_PRELOAD"));
        assert_eq!(command.cwd, scene.prefix.root());
    }

    std::fs::remove_file(runner.path.join("files/bin/wineserver")).expect("removed");
    assert!(matches!(
        plan_wineserver(&context, Wineserver::Kill, parent()),
        Err(Error::NoWineserver(_))
    ));
}

#[derive(Debug)]
enum Directory {
    Cwd(PathBuf),
    Missing,
    Unreachable,
}

#[test]
fn working_directory_becomes_the_container_cwd() {
    let scene = Scene::new();
    let runner = scene.fixture.runner("GE-Proton11-16", &FULL);
    let host = scene.fixture.host();
    let games = scene.fixture.path().join("games");
    let outside = scene.fixture.path().join("outside");
    let dosdevices = scene.prefix.dosdevices();
    for folder in [
        scene.prefix.drive_c().join("Games/Saves"),
        games.join("Space Game/data"),
        outside.clone(),
        dosdevices.clone(),
    ] {
        std::fs::create_dir_all(folder).expect("folder");
    }
    std::os::unix::fs::symlink("../drive_c", dosdevices.join("c:")).expect("c: link");
    std::os::unix::fs::symlink(&games, dosdevices.join("d:")).expect("d: link");
    std::os::unix::fs::symlink(&outside, dosdevices.join("x:")).expect("x: link");
    let grants = [Grant {
        host_path: games.clone(),
        access: Access::ReadWrite,
        target: GrantTarget::Drive(DriveLetter::new('d').expect("letter")),
    }];
    let prefix_game = Target::Prefix {
        windows_path: GAME.to_owned(),
    };
    let host_game = Target::Host {
        path: games.join("Space Game/bin/game.exe"),
    };

    let cases: [(&str, Target, Option<&str>, Directory); 6] = [
        (
            "prefix program in its own folder",
            prefix_game.clone(),
            None,
            Directory::Cwd(scene.prefix.drive_c().join("Games")),
        ),
        (
            "prefix program in another prefix folder",
            prefix_game.clone(),
            Some("c:\\games\\SAVES"),
            Directory::Cwd(scene.prefix.drive_c().join("Games/Saves")),
        ),
        (
            "host program in its own folder",
            host_game.clone(),
            None,
            Directory::Cwd(games.join("Space Game/bin")),
        ),
        (
            "host program in a granted folder",
            host_game.clone(),
            Some("D:\\Space Game\\data"),
            Directory::Cwd(games.join("Space Game/data")),
        ),
        (
            "missing folder",
            prefix_game.clone(),
            Some("C:\\Nowhere"),
            Directory::Missing,
        ),
        (
            "drive the container cannot see",
            prefix_game,
            Some("X:\\"),
            Directory::Unreachable,
        ),
    ];
    for (name, target, working_directory, expected) in cases {
        let request = Request {
            target,
            arguments: Vec::new(),
            working_directory: working_directory.map(str::to_owned),
            kind: Kind::Program,
            settings: x11(),
        };
        let planned = scene.plan(&runner, &host, &grants, &request);
        match (expected, planned) {
            (Directory::Cwd(cwd), Ok(plan)) => {
                assert_eq!(plan.command.cwd, cwd, "{name}");
                assert_eq!(
                    environment_of(&plan).get("PWD"),
                    Some(&text(&cwd)),
                    "{name}"
                );
            }
            (Directory::Missing, Err(Error::MissingWorkingDirectory(directory))) => {
                assert_eq!(Some(directory.as_str()), working_directory, "{name}");
            }
            (Directory::Unreachable, Err(Error::UnreachableWorkingDirectory(directory))) => {
                assert_eq!(Some(directory.as_str()), working_directory, "{name}");
            }
            (expected, planned) => panic!("{name}: expected {expected:?}, got {planned:?}"),
        }
    }
}
