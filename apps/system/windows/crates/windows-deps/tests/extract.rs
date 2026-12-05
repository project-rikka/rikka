use std::fs;
use std::os::unix::fs::symlink;

use rikka_net::CancelToken;
use windows_deps::{Category, Dependency, Error, Extract, Folder, Member, Source, Step};

use crate::support::{FakeExecutor, Scratch, Server, fixture, plan_of, served};

const DLLS: Member = Member::matching("*.dll");

fn extracting(server: &Server, file: &'static str, extract: Extract) -> Dependency {
    Dependency {
        id: "extract",
        name: "extract",
        category: Category::Other,
        version: "1",
        requires: &[],
        conflicts: &[],
        steps: Box::leak(Box::new([
            Step::Download(served(server, file, fixture(file))),
            Step::Extract(extract),
        ])),
    }
}

#[test]
fn embedded_cabinets_are_extracted_in_lowercase() {
    let scratch = Scratch::new();
    let server = Server::start();
    let dependency = extracting(
        &server,
        "setup.exe",
        Extract {
            from: Source::File("setup.exe"),
            members: &[DLLS],
            into: Folder::DriveC("Program Files/Tool"),
        },
    );
    let (result, _) = scratch.install(
        &plan_of(vec![dependency], &["extract"]),
        &mut FakeExecutor::new(&scratch.prefix),
        CancelToken::new(),
    );
    result.expect("install succeeds");
    let folder = scratch.prefix.drive_c().join("Program Files/Tool");
    assert_eq!(
        fs::read(folder.join("tool.dll")).expect("extracted"),
        b"tool library"
    );
    assert!(!folder.join("readme.txt").exists());
}

#[test]
fn nested_cabinets_replace_linked_builtins() {
    let scratch = Scratch::new();
    let server = Server::start();
    let builtin = scratch.folder.path().join("proton-msvcp140.dll");
    fs::write(&builtin, b"builtin").expect("builtin file");
    let syswow64 = scratch.prefix.syswow64();
    symlink(&builtin, syswow64.join("MSVCP140.dll")).expect("builtin link");
    let dependency = extracting(
        &server,
        "outer.cab",
        Extract {
            from: Source::Nested {
                file: "outer.cab",
                archives: &["inner.cab"],
            },
            members: &[Member {
                pattern: "msvcp140.dll_x86",
                rename: Some("msvcp140.dll"),
            }],
            into: Folder::SysWow64,
        },
    );
    let (result, _) = scratch.install(
        &plan_of(vec![dependency], &["extract"]),
        &mut FakeExecutor::new(&scratch.prefix),
        CancelToken::new(),
    );
    result.expect("install succeeds");
    assert_eq!(fs::read(&builtin).expect("builtin kept"), b"builtin");
    let placed = syswow64.join("msvcp140.dll");
    assert!(!fs::symlink_metadata(&placed).expect("placed").is_symlink());
    assert_eq!(fs::read(&placed).expect("placed"), b"runtime x86");
    assert!(fs::symlink_metadata(syswow64.join("MSVCP140.dll")).is_err());
}

#[test]
fn missing_members_fail() {
    let scratch = Scratch::new();
    let server = Server::start();
    let dependency = extracting(
        &server,
        "payload.cab",
        Extract {
            from: Source::File("payload.cab"),
            members: &[
                DLLS,
                Member {
                    pattern: "*.ttf",
                    rename: None,
                },
            ],
            into: Folder::System32,
        },
    );
    let (result, _) = scratch.install(
        &plan_of(vec![dependency], &["extract"]),
        &mut FakeExecutor::new(&scratch.prefix),
        CancelToken::new(),
    );
    assert!(matches!(
        result,
        Err(Error::MissingMember {
            file: "payload.cab",
            pattern: "*.ttf"
        })
    ));
}
