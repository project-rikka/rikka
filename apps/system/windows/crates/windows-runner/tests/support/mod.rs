mod tool;

pub(crate) use tool::{Algorithm, archive, digest, listing, write_tool};
pub(crate) use windows_test_server::{Response, Server};

use windows_runner::{Catalog, Runners};

pub(crate) struct Scratch {
    pub(crate) folder: tempfile::TempDir,
    pub(crate) runners: Runners,
}

impl Scratch {
    pub(crate) fn new() -> Scratch {
        let folder = tempfile::tempdir().expect("scratch folder");
        let runners = Runners::new(
            folder.path().join("runners"),
            folder.path().join("downloads"),
        );
        Scratch { folder, runners }
    }
}

pub(crate) fn catalog(server: &Server) -> Catalog {
    Catalog::new()
        .with_github_api(server.url(""))
        .with_forgejo_origin(server.url(""))
}

pub(crate) fn fixture(name: &str, server: &Server) -> String {
    std::fs::read_to_string(format!(
        "apps/system/windows/crates/windows-runner/tests/data/{name}"
    ))
    .expect("fixture is readable")
    .replace("{origin}", server.origin())
}
