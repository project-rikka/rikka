use std::fs;

use rikka_net::CancelToken;
use windows_deps::{
    Architecture, Category, Data, Dependency, DllOverride, Error, Executable, ExitCode, Extract,
    Folder, Invocation, LegacyWindows, Member, Program, Register, RegistryValue, RunInstaller,
    Source, Stage, Step, installed,
};
use windows_prefix::DllMode;
use windows_registry::{KeyPath, RootKey, Value};

use crate::support::{Call, FakeExecutor, Scratch, Server, fixture, plan_of, served};

const RIKKA_KEY: &str = "HKLM\\Software\\Rikka\\Tool";

fn dependency(id: &'static str, steps: Vec<Step>) -> Dependency {
    Dependency {
        id,
        name: id,
        category: Category::Other,
        version: "2.1",
        requires: &[],
        conflicts: &[],
        steps: Box::leak(steps.into_boxed_slice()),
    }
}

fn installer(success: &'static [u32]) -> Step {
    Step::RunInstaller(RunInstaller {
        program: Executable::Downloaded("setup.exe"),
        arguments: &["/quiet"],
        success,
        dll_overrides: &[DllOverride {
            name: "fusion",
            mode: DllMode::Builtin,
        }],
    })
}

fn tool(server: &Server) -> Dependency {
    dependency(
        "tool",
        vec![
            Step::Download(served(server, "setup.exe", fixture("setup.exe"))),
            installer(&[0]),
            Step::Extract(Extract {
                from: Source::File("setup.exe"),
                members: &[Member {
                    pattern: "tool.dll",
                    rename: None,
                }],
                into: Folder::System32,
            }),
            Step::DllOverrides {
                dlls: &["tool"],
                mode: DllMode::Native,
            },
            Step::Registry(&[RegistryValue {
                key: RIKKA_KEY,
                name: "Installed",
                data: Data::Dword(1),
            }]),
            Step::Register(Register {
                architecture: Architecture::X86,
                dlls: &["tool.dll"],
            }),
        ],
    )
}

fn value(scratch: &Scratch, key: &KeyPath, name: &str) -> Option<Value> {
    scratch
        .prefix
        .lock_exclusive()
        .expect("locked")
        .registry()
        .expect("registry")
        .value(key, name)
}

#[test]
fn steps_run_in_order_and_are_recorded() {
    let scratch = Scratch::new();
    let server = Server::start();
    let plan = plan_of(vec![tool(&server)], &["tool"]);
    let mut executor = FakeExecutor::new(&scratch.prefix);
    let (result, events) = scratch.install(&plan, &mut executor, CancelToken::new());
    result.expect("install succeeds");

    let [
        Call::Run(setup),
        Call::ShutDown,
        Call::Run(register),
        Call::ShutDown,
    ] = executor.calls.as_slice()
    else {
        panic!("unexpected calls {:?}", executor.calls);
    };
    let Program::Host(path) = &setup.program else {
        panic!("installer is a host file");
    };
    assert_eq!(
        path.file_name().and_then(|name| name.to_str()),
        Some("setup.exe")
    );
    assert_eq!(setup.arguments, ["/quiet"]);
    assert_eq!(setup.dll_overrides[0].name, "fusion");
    assert_eq!(
        register,
        &Invocation {
            program: Program::Windows("C:\\windows\\syswow64\\regsvr32.exe".to_owned()),
            arguments: vec!["/s".to_owned(), "tool.dll".to_owned()],
            dll_overrides: Vec::new(),
        }
    );

    assert_eq!(
        fs::read(scratch.prefix.system32().join("tool.dll")).expect("extracted"),
        b"tool library"
    );
    assert_eq!(
        value(
            &scratch,
            &KeyPath::new(RootKey::CurrentUser, "Software\\Wine\\DllOverrides"),
            "tool"
        ),
        Some(Value::String("native".to_owned()))
    );
    assert_eq!(
        value(
            &scratch,
            &KeyPath::parse(RIKKA_KEY).expect("key"),
            "Installed"
        ),
        Some(Value::Dword(1))
    );
    assert_eq!(
        installed(&scratch.prefix)
            .expect("record")
            .get("tool")
            .expect("tool")
            .version,
        "2.1"
    );

    let stages: Vec<&str> = events
        .iter()
        .map(|event| match event.stage {
            Stage::Downloading { .. } => "downloading",
            Stage::Verifying { .. } => "verifying",
            Stage::Extracting { .. } => "extracting",
            Stage::Running { .. } => "running",
            Stage::Configuring => "configuring",
            Stage::Installed => "installed",
        })
        .fold(Vec::new(), |mut stages, stage| {
            if stages.last() != Some(&stage) {
                stages.push(stage);
            }
            stages
        });
    assert_eq!(
        stages,
        [
            "verifying",
            "downloading",
            "running",
            "extracting",
            "configuring",
            "running",
            "installed"
        ]
    );
    assert!(events.iter().all(|event| event.dependency == "tool"));
}

#[test]
fn failed_installers_stop_the_plan() {
    let scratch = Scratch::new();
    let server = Server::start();
    let plan = plan_of(vec![tool(&server)], &["tool"]);
    let mut executor = FakeExecutor::new(&scratch.prefix).answering(&[1603]);
    let (result, _) = scratch.install(&plan, &mut executor, CancelToken::new());
    assert!(matches!(result, Err(Error::Failed { code: 1603, .. })));
    assert_eq!(executor.calls.last(), Some(&Call::ShutDown));
    assert_eq!(executor.runs().len(), 1);
    assert!(!scratch.prefix.system32().join("tool.dll").exists());
    assert!(installed(&scratch.prefix).expect("record").is_empty());
}

#[test]
fn reboot_codes_count_as_success() {
    let cases = [
        (ExitCode(0), true),
        (ExitCode(3010), true),
        (ExitCode(194), true),
        (ExitCode(1641), true),
        (ExitCode(1603), false),
        (ExitCode(67), false),
    ];
    for (code, accepted) in cases {
        assert_eq!(code.is_one_of(&[0, 1641, 3010]), accepted, "{code:?}");
    }
}

#[test]
fn cancellation_stops_between_steps() {
    let scratch = Scratch::new();
    let server = Server::start();
    let plan = plan_of(vec![tool(&server)], &["tool"]);
    let cancel = CancelToken::new();
    let trigger = cancel.clone();
    let mut executor = FakeExecutor::new(&scratch.prefix).on_run(move |_, _| trigger.cancel());
    let (result, _) = scratch.install(&plan, &mut executor, cancel);
    assert!(matches!(result, Err(Error::Cancelled)));
    assert_eq!(executor.runs().len(), 1);
    assert!(!scratch.prefix.system32().join("tool.dll").exists());
    assert!(installed(&scratch.prefix).expect("record").is_empty());
}

#[test]
fn wine_mono_is_removed_through_msiexec() {
    let scratch = Scratch::new();
    let product = "{DE624609-C6B5-486A-9274-EF0B854F6BC5}";
    let framework = KeyPath::new(
        RootKey::LocalMachine,
        "Software\\Microsoft\\NET Framework Setup\\NDP\\v4\\Full",
    );
    {
        let lock = scratch.prefix.lock_exclusive().expect("locked");
        lock.set_value(
            &KeyPath::new(
                RootKey::LocalMachine,
                &format!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{product}"),
            ),
            "DisplayName",
            "Wine Mono Windows Support",
        )
        .expect("product");
        lock.set_value(&framework, "Install", 1_u32)
            .expect("framework");
    }
    let loader = scratch.prefix.system32().join("mscoree.dll");
    fs::write(&loader, b"MZ...WINE_MONO_OVERRIDES...").expect("loader");
    let native = scratch.prefix.syswow64().join("mscoree.dll");
    fs::write(&native, b"MZ native").expect("native loader");
    let plan = plan_of(
        vec![dependency("mono", vec![Step::RemoveWineMono])],
        &["mono"],
    );
    let mut executor = FakeExecutor::new(&scratch.prefix);
    let (result, _) = scratch.install(&plan, &mut executor, CancelToken::new());
    result.expect("install succeeds");
    assert_eq!(
        executor.calls,
        [
            Call::Run(Invocation {
                program: Program::Windows("C:\\windows\\system32\\msiexec.exe".to_owned()),
                arguments: vec!["/x".to_owned(), product.to_owned(), "/qn".to_owned()],
                dll_overrides: Vec::new(),
            }),
            Call::ShutDown,
        ]
    );
    assert_eq!(value(&scratch, &framework, "Install"), None);
    assert!(!loader.exists());
    assert!(native.exists());
}

#[test]
fn legacy_windows_versions_are_restored() {
    let scratch = Scratch::new();
    let server = Server::start();
    let dependency = dependency(
        "legacy",
        vec![
            Step::Download(served(&server, "setup.exe", fixture("setup.exe"))),
            Step::AsWindows {
                version: LegacyWindows::Windows7,
                steps: Box::leak(Box::new([installer(&[0])])),
            },
        ],
    );
    let plan = plan_of(vec![dependency], &["legacy"]);
    let mut executor = FakeExecutor::new(&scratch.prefix).answering(&[0, 1603, 0]);
    let (result, _) = scratch.install(&plan, &mut executor, CancelToken::new());
    assert!(matches!(result, Err(Error::Failed { code: 1603, .. })));
    let arguments: Vec<Vec<String>> = executor
        .runs()
        .iter()
        .map(|invocation| invocation.arguments.clone())
        .collect();
    assert_eq!(
        arguments,
        [
            vec!["-v".to_owned(), "win7".to_owned()],
            vec!["/quiet".to_owned()],
            vec!["-v".to_owned(), "win10".to_owned()],
        ]
    );
}

#[test]
fn uninitialized_prefixes_are_refused() {
    let scratch = Scratch::new();
    fs::remove_file(scratch.prefix.wine_prefix().join("user.reg")).expect("hive removed");
    let plan = plan_of(
        vec![dependency(
            "fonts",
            vec![Step::FontReplacements(&[windows_deps::FontReplacement {
                alias: "MS Gothic",
                font: "Source Han Sans",
            }])],
        )],
        &["fonts"],
    );
    let (result, _) = scratch.install(
        &plan,
        &mut FakeExecutor::new(&scratch.prefix),
        CancelToken::new(),
    );
    assert!(matches!(
        result,
        Err(Error::Prefix(windows_prefix::Error::NotInitialized(_)))
    ));
}
