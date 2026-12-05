mod executor;

use std::fs;
use std::path::Path;

use rikka_net::CancelToken;
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use windows_deps::{Catalog, Dependency, Download, DownloadCache, Event, Install, Plan};
use windows_prefix::{Prefix, Prefixes};

pub(crate) use executor::{Call, FakeExecutor};
pub(crate) use windows_test_server::{Response, Server};

const DATA: &str = "apps/system/windows/crates/windows-deps/tests/data";

pub(crate) struct Scratch {
    pub(crate) folder: TempDir,
    pub(crate) prefix: Prefix,
    pub(crate) cache: DownloadCache,
}

impl Scratch {
    pub(crate) fn new() -> Scratch {
        let folder = tempfile::tempdir().expect("scratch folder");
        let prefixes = Prefixes::new(folder.path().join("prefixes"));
        let prefix = prefixes.create("Deps").expect("prefix is created").prefix;
        let wine_prefix = prefix.wine_prefix();
        fs::create_dir_all(&wine_prefix).expect("wine prefix folder");
        for hive in ["system.reg", "user.reg", "userdef.reg"] {
            fs::copy(
                Path::new(DATA).join("prefix").join(hive),
                wine_prefix.join(hive),
            )
            .expect("hive is copied");
        }
        for folder in [prefix.system32(), prefix.syswow64()] {
            fs::create_dir_all(folder).expect("system folder");
        }
        let cache = DownloadCache::new(folder.path().join("cache"));
        Scratch {
            folder,
            prefix,
            cache,
        }
    }

    pub(crate) fn install(
        &self,
        plan: &Plan,
        executor: &mut FakeExecutor,
        cancel: CancelToken,
    ) -> (windows_deps::Result<()>, Vec<Event>) {
        let (sender, receiver) = std::sync::mpsc::channel();
        let result = Install::new(&self.prefix, &self.cache)
            .cancel_token(cancel)
            .on_event(move |event| {
                let _ = sender.send(event);
            })
            .run(plan, executor);
        (result, receiver.try_iter().collect())
    }
}

pub(crate) fn fixture(name: &str) -> Vec<u8> {
    fs::read(Path::new(DATA).join(name)).expect("fixture is readable")
}

pub(crate) fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub(crate) fn leak_str(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

pub(crate) fn served(server: &Server, file_name: &'static str, bytes: Vec<u8>) -> Download {
    let path = format!("/files/{file_name}");
    let download = Download {
        url: leak_str(format!("{}{path}", server.origin())),
        sha256: leak_str(sha256(&bytes)),
        size: bytes.len() as u64,
        file_name,
    };
    server.serve(&path, Response::ok(bytes));
    download
}

pub(crate) fn plan_of(dependencies: Vec<Dependency>, wanted: &[&str]) -> Plan {
    let catalog =
        Catalog::new(Box::leak(dependencies.into_boxed_slice())).expect("catalog is valid");
    catalog
        .resolve(&windows_deps::Installed::default(), wanted)
        .expect("plan resolves")
}
