use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::MetadataExt as _;
use std::path::Path;
use std::sync::Arc;

use futures_util::StreamExt as _;
use rikka_nt_home::Bases;
use rikka_nt_setup::{Error, Job, Order, Outcome, Release};
use rikka_wim::Wim;
use tempfile::TempDir;

use crate::server::{Fault, Server};

const WINDOWS: &[u8] = include_bytes!("data/windows.wim");

struct Place {
    folder: TempDir,
}

fn release(folder: &Path, sources: &[&Server]) -> Release {
    let path = folder.join("windows.wim");
    fs::write(&path, WINDOWS).expect("the image is written");
    let file = fs::File::open(path).expect("the image is there");
    let index = Wim::open(file).expect("the image is one").index_digest();
    Release {
        language: "ja-JP".to_owned(),
        len: WINDOWS.len() as u64,
        index: index.iter().map(|byte| format!("{byte:02x}")).collect(),
        sources: sources
            .iter()
            .map(|server| server.address.clone())
            .collect(),
        directory: None,
    }
}

impl Place {
    fn new() -> Self {
        Self {
            folder: tempfile::tempdir().expect("a folder"),
        }
    }

    fn bases(&self) -> Bases {
        Bases::new(self.folder.path().join("bases"))
    }

    fn release(&self, sources: &[&Server]) -> Release {
        release(self.folder.path(), sources)
    }

    fn install_from(&self, release: Release) -> Result<String, Arc<Error>> {
        let job = Job::start(Order {
            release,
            bases: self.bases(),
        });
        let ends = job.updates().filter_map(async |status| status.outcome);
        match rikka_worker::block_on(Box::pin(ends).next()).expect("the job ends") {
            Outcome::Finished(base) => Ok(base),
            Outcome::Failed(error) => Err(error),
        }
    }

    fn install(&self) -> Result<String, Arc<Error>> {
        let server = Server::start(WINDOWS.to_vec(), Fault::None);
        self.install_from(self.release(&[&server]))
    }
}

fn inode(path: &Path) -> u64 {
    path.metadata().expect("the file is there").ino()
}

#[test]
fn programs_get_the_files_they_need() {
    let place = Place::new();
    let id = place.install().expect("Windows is installed");
    assert_eq!(id, "26300.9457-professional-ja-jp");
    let base = place.bases().get(&id).expect("the base is there");
    let system = base.drive().join("Windows/System32");
    let library = fs::read_to_string(system.join("own.dll")).expect("the library is there");
    assert_eq!(library.lines().count(), 5000);
    assert_eq!(
        inode(&system.join("own.dll")),
        inode(&base.drive().join("Windows/own.dll"))
    );
    let copy = base.drive().join("Users/Default/copy.dll");
    assert_ne!(inode(&copy), inode(&system.join("own.dll")));
    assert_eq!(
        fs::read_to_string(copy).expect("the copy is there"),
        library
    );
    let link = fs::read_link(base.drive().join("Users/Person")).expect("the link is one");
    assert_eq!(link, Path::new("Default/"));
    assert!(system.join("ja-JP/own.dll.mui").exists());
    assert!(base.drive().join("Windows/empty.ini").exists());
    assert!(!system.join("de-DE").exists());
    assert!(!system.join("Recovery").exists());
    assert!(!place.bases().has_partial());
    let again = place.install().expect_err("it is there already");
    assert!(matches!(*again, Error::Installed));
}

#[test]
fn broken_off_installations_go_on() {
    let place = Place::new();
    let id = place.install().expect("Windows is installed");
    let base = place.bases().get(&id).expect("the base is there");
    let library = base.drive().join("Windows/System32/own.dll");
    let copy = base.drive().join("Users/Default/copy.dll");
    fs::write(&copy, "half").expect("the copy is cut off");
    let before = inode(&library);
    fs::rename(&base.folder, place.bases().staging(&id)).expect("it looks broken off");
    assert!(place.bases().has_partial());
    place.install().expect("the installation goes on");
    assert_eq!(inode(&library), before);
    let copied = fs::read_to_string(copy).expect("the copy is there");
    assert_eq!(copied.lines().count(), 5000);
}

#[test]
fn bases_get_the_files_they_lack() {
    let place = Place::new();
    let id = place.install().expect("Windows is installed");
    let base = place.bases().get(&id).expect("the base is there");
    let system = base.drive().join("Windows/System32");
    fs::remove_file(base.folder.join("contents.json")).expect("it looks older");
    fs::remove_file(system.join("ja-JP/own.dll.mui")).expect("the texts are gone");
    let before = inode(&system.join("own.dll"));
    let older = place.bases().get(&id).expect("programs still run");
    assert!(!older.is_complete());
    assert_eq!(place.install().expect("the rest comes"), id);
    let base = place.bases().get(&id).expect("the base is there");
    assert!(base.is_complete());
    assert!(system.join("ja-JP/own.dll.mui").exists());
    assert_eq!(inode(&system.join("own.dll")), before);
}

#[test]
fn servers_that_fail_are_left_for_others() {
    let place = Place::new();
    let missing = Server::start(WINDOWS.to_vec(), Fault::Missing);
    let whole = Server::start(WINDOWS.to_vec(), Fault::Whole);
    let other = Server::start(vec![0; WINDOWS.len() + 1], Fault::None);
    let good = Server::start(WINDOWS.to_vec(), Fault::BreaksOff);
    let release = place.release(&[&missing, &whole, &other, &good]);
    place
        .install_from(release)
        .expect("Windows comes from the last one");
}

#[test]
fn another_file_of_the_same_length_is_refused() {
    let place = Place::new();
    let mut file = WINDOWS.to_vec();
    let digits: Vec<u8> = "Professional"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let at = file
        .windows(digits.len())
        .position(|bytes| bytes == digits)
        .expect("the image tells its edition");
    file[at] ^= 1;
    let server = Server::start(file, Fault::None);
    let error = place
        .install_from(place.release(&[&server]))
        .expect_err("it is not what was asked for");
    assert!(matches!(*error, Error::Changed), "{error}");
    assert!(place.bases().list().is_empty());
}

#[test]
fn nobody_having_the_file_is_told() {
    let place = Place::new();
    let missing = Server::start(Vec::new(), Fault::Missing);
    let error = place
        .install_from(place.release(&[&missing]))
        .expect_err("there is nothing to install");
    assert!(matches!(*error, Error::Download(_)), "{error}");
}

#[test]
fn people_get_a_release_in_their_language() {
    for (tag, language) in [
        ("ja-JP", "ja-JP"),
        ("ja", "ja-JP"),
        ("ja_JP.UTF-8", "ja-JP"),
        ("en", "en-US"),
        ("en-GB", "en-GB"),
        ("en_AU.UTF-8", "en-GB"),
        ("fr_CA.UTF-8", "fr-CA"),
        ("fr-BE", "fr-FR"),
        ("pt_BR.UTF-8", "pt-BR"),
        ("nn_NO.UTF-8", "nb-NO"),
        ("sr_RS.UTF-8@latin", "sr-Latn-RS"),
        ("zh-Hans", "zh-CN"),
        ("zh_CN.UTF-8", "zh-CN"),
        ("zh-Hant", "zh-TW"),
        ("zh_HK.UTF-8", "zh-TW"),
        ("eo", "en-US"),
        ("C.UTF-8", "en-US"),
        ("", "en-US"),
    ] {
        assert_eq!(Release::in_language(tag).language, language, "{tag}");
    }
}

#[test]
fn the_website_knows_every_release() {
    let directory: HashMap<String, Vec<String>> = serde_json::from_str(include_str!(
        "../../../../website/home/public/windows/releases.json"
    ))
    .expect("the directory is valid");
    for tag in ["en-US", "ja-JP", "zh-CN", "zh-TW", "de-DE", "sr-Latn-RS"] {
        let release = Release::in_language(tag);
        assert!(
            directory
                .get(&release.index)
                .is_some_and(|known| !known.is_empty()),
            "{tag}"
        );
    }
}
