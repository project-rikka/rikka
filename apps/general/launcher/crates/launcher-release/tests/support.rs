use std::collections::HashMap;
use std::io::Write as _;
use std::path::Path;
use std::sync::Arc;

use launcher_install::JavaSupply;
use launcher_release::{Host, Releases};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

pub(crate) const USER_AGENT: &str = "launcher-release-tests";

pub(crate) struct Served {
    files: HashMap<String, Vec<u8>>,
}

impl Served {
    pub(crate) fn new() -> Served {
        Served {
            files: HashMap::new(),
        }
    }

    pub(crate) fn file(mut self, path: &str, bytes: Vec<u8>) -> Served {
        self.files.insert(path.to_owned(), bytes);
        self
    }

    pub(crate) async fn start(self) -> Releases {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a port is free");
        let address = listener.local_addr().expect("the socket has an address");
        let files = Arc::new(self.files);
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let files = Arc::clone(&files);
                tokio::spawn(async move {
                    let mut head = Vec::new();
                    let mut byte = [0_u8; 1];
                    while !head.ends_with(b"\r\n\r\n") {
                        match stream.read(&mut byte).await {
                            Ok(1) => head.push(byte[0]),
                            _ => return,
                        }
                    }
                    let text = String::from_utf8_lossy(&head).into_owned();
                    let path = text.split_whitespace().nth(1).unwrap_or_default();
                    let (status, body) = match files.get(path) {
                        Some(body) => ("200 OK", body.clone()),
                        None => ("404 Not Found", Vec::new()),
                    };
                    let header = format!(
                        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(header.as_bytes()).await;
                    let _ = stream.write_all(&body).await;
                    let _ = stream.flush().await;
                });
            }
        });
        Releases::new(format!("http://{address}/releases"), USER_AGENT).expect("releases client")
    }
}

pub(crate) fn unreachable() -> Releases {
    let address = std::net::TcpListener::bind("127.0.0.1:0")
        .expect("a port is free")
        .local_addr()
        .expect("the socket has an address");
    Releases::new(format!("http://{address}/releases"), USER_AGENT).expect("releases client")
}

pub(crate) fn sha256(bytes: &[u8]) -> String {
    rikka_types::hex::encode(Sha256::digest(bytes))
}

pub(crate) fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut archive = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        archive
            .start_file(*name, zip::write::SimpleFileOptions::default())
            .expect("entry starts");
        archive.write_all(bytes).expect("entry is written");
    }
    archive.finish().expect("archive is finished").into_inner()
}

pub(crate) fn host(libraries: &Path) -> Host {
    Host {
        glibc: Some("2.44".to_owned()),
        libraries: Some(libraries.to_owned()),
        java: JavaSupply::Installed(25),
    }
}

pub(crate) struct Release {
    pub(crate) version: &'static str,
    pub(crate) jar: Vec<u8>,
    pub(crate) natives: Vec<u8>,
    pub(crate) requires: serde_json::Value,
}

impl Release {
    pub(crate) fn new(version: &'static str) -> Release {
        Release {
            version,
            jar: format!("jar {version}").into_bytes(),
            natives: zip(&[
                ("lib/librikka.so.0", version.as_bytes()),
                ("licenses/rikka/LICENSE", b"GPL"),
            ]),
            requires: serde_json::json!([
                {"kind": "glibc", "version": "2.43"},
                {"kind": "library", "soname": "libpipewire-0.3.so.0"},
                {"kind": "java", "major": 25}
            ]),
        }
    }

    pub(crate) fn manifest(&self) -> serde_json::Value {
        let version = self.version;
        serde_json::json!({
            "version": version,
            "game": {"minecraft": "26.2", "fabric_loader": "0.17.3", "java": 25},
            "client": {
                "name": format!("rikka-client-{version}.jar"),
                "sha256": sha256(&self.jar),
                "size": self.jar.len(),
            },
            "platforms": {
                "linux-x86_64": {
                    "natives": {
                        "name": format!("rikka-client-natives-{version}-linux-x86_64.zip"),
                        "sha256": sha256(&self.natives),
                        "size": self.natives.len(),
                    },
                    "library": "lib/librikka.so.0",
                    "requires": self.requires,
                }
            }
        })
    }

    pub(crate) fn serve(&self, served: Served, latest: bool) -> Served {
        let version = self.version;
        let served = served
            .file(
                &format!("/releases/download/v{version}/rikka-client-{version}.jar"),
                self.jar.clone(),
            )
            .file(
                &format!(
                    "/releases/download/v{version}/rikka-client-natives-{version}-linux-x86_64.zip"
                ),
                self.natives.clone(),
            );
        match latest {
            true => served.file(
                "/releases/latest/download/rikka-launcher.json",
                serde_json::to_vec(&self.manifest()).expect("manifest serializes"),
            ),
            false => served,
        }
    }
}

pub(crate) fn runtime() -> tempfile::TempDir {
    let runtime = tempfile::tempdir().expect("temporary folder");
    std::fs::write(runtime.path().join("libpipewire-0.3.so.0"), b"").expect("library");
    runtime
}
