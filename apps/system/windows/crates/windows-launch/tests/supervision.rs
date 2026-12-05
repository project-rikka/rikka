use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;
use rustix::process::{Pid, PidfdFlags, pidfd_open};
use windows_launch::{Exit, Kind, Label, Request, STOP_GRACE, Setup, Target};
use windows_prefix::{DriveLetter, GrantTarget, Prefix, WindowsSettings};
use windows_runner::Runner;
use windows_settings::LaunchSettings;

use crate::support::{Fixture, NVAPI, PROTONFIXES, WINEWAYLAND, read_line};

struct Scene {
    fixture: Fixture,
    runner: Runner,
    prefix: Prefix,
}

impl Scene {
    fn initialized() -> Scene {
        let fixture = Fixture::new();
        let runner = fixture.runner("GE-Proton11-16", &[WINEWAYLAND, NVAPI, PROTONFIXES]);
        let prefix = fixture.prefix("Game");
        let scene = Scene {
            fixture,
            runner,
            prefix,
        };
        scene
            .fixture
            .launcher()
            .initialize(&scene.setup(), &WindowsSettings::default(), &label("setup"))
            .expect("prefix initialized");
        scene
    }

    fn setup(&self) -> Setup<'_> {
        Setup {
            runner: &self.runner,
            runtime: &self.fixture.runtime,
            prefix: &self.prefix,
        }
    }
}

fn label(text: &str) -> Label {
    Label::new(text).expect("valid label")
}

fn program(environment: &[(&str, String)]) -> Request {
    Request {
        target: Target::Prefix {
            windows_path: "C:\\game.exe".to_owned(),
        },
        arguments: Vec::new(),
        working_directory: None,
        kind: Kind::Program,
        settings: LaunchSettings {
            environment: environment
                .iter()
                .map(|(name, value)| ((*name).to_owned(), value.clone()))
                .collect::<BTreeMap<_, _>>(),
            ..LaunchSettings::default()
        },
    }
}

fn hanging(fifo: &std::path::Path) -> Request {
    program(&[
        ("FAKE_MODE", "hang".to_owned()),
        ("FAKE_FIFO", path_text(fifo)),
    ])
}

fn path_text(path: &std::path::Path) -> String {
    path.to_string_lossy().into_owned()
}

fn wait_gone(pid: i32) -> bool {
    let fd = match pidfd_open(Pid::from_raw(pid).expect("pid"), PidfdFlags::empty()) {
        Err(Errno::SRCH) => return true,
        other => other.expect("pidfd"),
    };
    let timeout = Timespec::try_from(STOP_GRACE).expect("timespec");
    let mut watched = [PollFd::new(&fd, PollFlags::IN)];
    poll(&mut watched, Some(&timeout)).expect("poll") > 0
}

#[test]
fn initialization_isolates_the_new_prefix() {
    let scene = Scene::initialized();
    assert!(scene.prefix.is_initialized());
    assert_eq!(
        fs::read_link(scene.prefix.dosdevices().join("z:")).expect("z: link"),
        PathBuf::from("../vacant")
    );
    assert_eq!(
        scene.fixture.traced("proton.args"),
        ["waitforexitandrun", "wineboot.exe"]
    );
    assert!(
        !scene
            .fixture
            .launcher()
            .is_running(scene.prefix.id())
            .expect("queried")
    );
}

#[test]
fn program_runs_through_the_whole_chain() {
    let scene = Scene::initialized();
    let launcher = scene.fixture.launcher();
    let started = launcher
        .launch(
            &scene.setup(),
            &program(&[("FAKE_EXIT", "3".to_owned())]),
            &label("app-game"),
        )
        .expect("launched");
    assert!(started.skipped.is_empty());
    let log = started.session.log_path().to_path_buf();
    let ended = started.session.wait().expect("waited");
    assert_eq!(ended.exit, Exit::Code(3));

    let entry = scene.fixture.traced("entry.args");
    assert_eq!(
        entry[..2],
        ["--verb=waitforexitandrun".to_owned(), "--".to_owned()]
    );
    assert_eq!(
        scene.fixture.traced("proton.args"),
        ["waitforexitandrun", "C:\\game.exe"]
    );
    let env = scene.fixture.traced_env();
    assert_eq!(
        env.get("STEAM_COMPAT_DATA_PATH"),
        Some(&path_text(scene.prefix.root()))
    );
    assert_eq!(
        env.get("PRESSURE_VESSEL_HOME"),
        Some(&path_text(&scene.prefix.home()))
    );
    assert_eq!(
        env.get("PROTON_ENABLE_WAYLAND").map(String::as_str),
        Some("1")
    );
    assert_eq!(
        scene.fixture.traced("proton.cwd"),
        [path_text(&scene.prefix.drive_c())]
    );
    assert_eq!(
        fs::read_link(scene.prefix.dosdevices().join("z:")).expect("z: kept vacant"),
        PathBuf::from("../vacant")
    );
    let output = fs::read_to_string(&log).expect("log written");
    assert!(
        output.contains("fake proton waitforexitandrun C:\\game.exe"),
        "{output}"
    );
    assert!(log.starts_with(scene.fixture.path().join("state/logs/app-game")));
    assert!(launcher.supervisor().sessions().expect("listed").is_empty());
}

#[test]
fn host_tools_get_a_drive_and_report_their_exit_code() {
    let scene = Scene::initialized();
    let installers = scene.fixture.path().join("installers");
    fs::create_dir_all(&installers).expect("installers folder");
    let launcher = scene.fixture.launcher();
    let ended = launcher
        .run_tool(
            &scene.setup(),
            Target::Host {
                path: installers.join("setup.exe"),
            },
            vec!["/S".into()],
            LaunchSettings {
                environment: BTreeMap::from([("FAKE_EXIT".to_owned(), "5".to_owned())]),
                ..LaunchSettings::default()
            },
            &label("task-setup"),
        )
        .expect("tool ran");
    assert_eq!(ended.exit, Exit::Code(5));
    assert_eq!(
        scene.fixture.traced("proton.args"),
        ["runinprefix", "D:\\setup.exe", "/S"]
    );
    let grants = scene.prefix.metadata().expect("metadata").grants;
    assert_eq!(grants.len(), 1);
    assert_eq!(grants[0].host_path, installers);
    assert_eq!(
        grants[0].target,
        GrantTarget::Drive(DriveLetter::new('d').expect("letter"))
    );
    assert_eq!(
        fs::read_link(scene.prefix.dosdevices().join("d:")).expect("d: link"),
        installers
    );
    assert_eq!(
        scene.fixture.traced_env().get("STEAM_COMPAT_INSTALL_PATH"),
        Some(&path_text(&installers))
    );
}

#[test]
fn session_stop_ends_its_process_group() {
    let scene = Scene::initialized();
    let launcher = scene.fixture.launcher();
    let fifo = scene.fixture.fifo("started");
    let started = launcher
        .launch(&scene.setup(), &hanging(&fifo), &label("app-game"))
        .expect("launched");
    let grandchild: i32 = read_line(&fifo).parse().expect("grandchild pid");
    assert!(launcher.is_running(scene.prefix.id()).expect("queried"));
    assert!(matches!(scene.prefix.try_lock_exclusive(), Ok(None)));

    started.session.stop().expect("stopped");
    let ended = started.session.wait().expect("waited");
    assert_eq!(ended.exit, Exit::Code(128 + 15));
    assert!(wait_gone(grandchild), "grandchild survived the stop");
    assert!(!launcher.is_running(scene.prefix.id()).expect("queried"));
    assert!(scene.prefix.try_lock_exclusive().expect("lock").is_some());
}

#[test]
fn programs_share_a_prefix_until_the_wineserver_stops() {
    let scene = Scene::initialized();
    let launcher = scene.fixture.launcher();
    let first_fifo = scene.fixture.fifo("first");
    let second_fifo = scene.fixture.fifo("second");
    let first = launcher
        .launch(&scene.setup(), &hanging(&first_fifo), &label("app-game"))
        .expect("first launched");
    let first_client: i32 = read_line(&first_fifo).parse().expect("first client");
    let second = launcher
        .launch(&scene.setup(), &hanging(&second_fifo), &label("app-tool"))
        .expect("second launched beside the first");
    let second_client: i32 = read_line(&second_fifo).parse().expect("second client");
    assert_eq!(
        scene.fixture.traced("proton.args"),
        ["run", "C:\\game.exe"],
        "a program joining a running prefix must not wait for it to drain"
    );
    assert!(launcher.is_running(scene.prefix.id()).expect("queried"));
    assert_eq!(launcher.supervisor().sessions().expect("listed").len(), 2);

    launcher.stop(&scene.setup()).expect("prefix stopped");
    let wine_prefix = path_text(&scene.prefix.wine_prefix());
    assert_eq!(
        scene.fixture.traced("wineserver.args"),
        [format!("-k {wine_prefix}"), format!("-w {wine_prefix}")]
    );
    assert_eq!(
        scene.fixture.traced("entry.args")[..2],
        ["--verb=runinprefix".to_owned(), "--".to_owned()]
    );
    for session in [first.session, second.session] {
        assert_eq!(session.wait().expect("waited").exit, Exit::Code(128 + 15));
    }
    assert!(wait_gone(first_client) && wait_gone(second_client));
    assert!(!launcher.is_running(scene.prefix.id()).expect("queried"));
    assert!(scene.prefix.try_lock_exclusive().expect("lock").is_some());

    launcher
        .stop(&scene.setup())
        .expect("stopping an idle prefix succeeds");
}

#[test]
fn restarted_supervisor_reattaches_and_learns_the_exit() {
    let scene = Scene::initialized();
    let launcher = scene.fixture.launcher();
    let gate = scene.fixture.fifo("gate");
    let started = launcher
        .launch(
            &scene.setup(),
            &program(&[
                ("FAKE_MODE", "gate".to_owned()),
                ("FAKE_FIFO", path_text(&gate)),
            ]),
            &label("app-game"),
        )
        .expect("launched");
    let first = started.session;

    let mut attached = scene.fixture.supervisor().sessions().expect("listed");
    assert_eq!(attached.len(), 1);
    let reattached = attached.remove(0);
    assert_eq!(reattached.id(), first.id());
    assert_eq!(reattached.pid(), first.pid());
    assert_eq!(reattached.prefix(), scene.prefix.id());
    assert_eq!(reattached.label().as_str(), "app-game");
    assert_eq!(reattached.log_path(), first.log_path());
    assert!(reattached.pidfd().is_some());

    fs::write(&gate, "go\n").expect("gate opened");
    let ended = reattached.wait().expect("waited");
    assert_eq!(ended.exit, Exit::Code(7));
    assert!(ended.play_time < Duration::from_secs(60));
    assert!(
        scene
            .fixture
            .supervisor()
            .sessions()
            .expect("listed")
            .is_empty()
    );
    drop(first);
}

#[test]
fn past_logs_are_listed_newest_first() {
    let scene = Scene::initialized();
    let launcher = scene.fixture.launcher();
    let supervisor = launcher.supervisor();
    let game = label("app-game");
    assert_eq!(supervisor.latest_log(&game).expect("listed"), None);
    let mut written = Vec::new();
    for code in ["1", "2", "3"] {
        let started = launcher
            .launch(
                &scene.setup(),
                &program(&[("FAKE_EXIT", code.to_owned())]),
                &game,
            )
            .expect("launched");
        written.push(started.session.log_path().to_path_buf());
        started.session.wait().expect("waited");
    }
    written.reverse();
    assert_eq!(supervisor.logs(&game).expect("listed"), written);
    assert_eq!(
        scene
            .fixture
            .supervisor()
            .latest_log(&game)
            .expect("listed"),
        Some(written[0].clone())
    );
    assert!(
        supervisor
            .logs(&label("app-other"))
            .expect("listed")
            .is_empty()
    );
}
