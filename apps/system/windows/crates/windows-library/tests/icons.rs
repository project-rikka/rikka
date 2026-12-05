use std::fs;

use windows_library::{AppId, Error, IconSource, Icons};

use crate::support::{APP_EXE, APP_ICO, data_path};

fn icons() -> (tempfile::TempDir, Icons) {
    let dir = tempfile::tempdir().unwrap();
    let icons = Icons::new(dir.path().join("windows"));
    (dir, icons)
}

fn decoded_size(path: &std::path::Path) -> (u32, u32) {
    let bytes = fs::read(path).unwrap();
    assert!(bytes.starts_with(b"\x89PNG"));
    rikka_image::read(bytes.as_slice())
        .decode()
        .unwrap()
        .dimensions()
}

#[test]
fn executable_icon_becomes_a_256_pixel_png() {
    let (_dir, icons) = icons();
    let id = AppId::generate();
    let path = icons
        .extract(&id, &IconSource::new(data_path(APP_EXE)))
        .unwrap()
        .unwrap();
    assert_eq!(path, icons.path(&id));
    assert!(path.ends_with(format!("icons/{id}.png")));
    assert_eq!(decoded_size(&path), (256, 256));
}

#[test]
fn icon_files_are_extracted_too() {
    let (_dir, icons) = icons();
    let id = AppId::generate();
    let path = icons
        .extract(&id, &IconSource::new(data_path(APP_ICO)))
        .unwrap()
        .unwrap();
    assert_eq!(decoded_size(&path), (256, 256));
}

#[test]
fn rendered_icon_is_decoded_without_writing() {
    let image = IconSource::new(data_path(APP_EXE))
        .render()
        .unwrap()
        .unwrap();
    let (width, height) = image.dimensions();
    assert!(width > 0 && height > 0);
    let garbage = tempfile::tempdir().unwrap();
    let path = garbage.path().join("garbage.exe");
    fs::write(&path, b"not a program").unwrap();
    assert!(IconSource::new(&path).render().unwrap().is_none());
}

#[test]
fn unknown_icon_index_falls_back_to_the_first_group() {
    let (_dir, icons) = icons();
    for index in [7, -7] {
        let source = IconSource {
            path: data_path(APP_EXE),
            index,
        };
        let path = icons.extract(&AppId::generate(), &source).unwrap();
        assert!(path.is_some(), "index {index}");
    }
}

#[test]
fn sources_without_icons_give_none_and_clear_the_old_icon() {
    let (dir, icons) = icons();
    let id = AppId::generate();
    let path = icons
        .extract(&id, &IconSource::new(data_path(APP_EXE)))
        .unwrap()
        .unwrap();
    let garbage = dir.path().join("garbage.exe");
    fs::write(&garbage, b"not a program").unwrap();
    assert_eq!(
        icons.extract(&id, &IconSource::new(&garbage)).unwrap(),
        None
    );
    assert!(!path.exists());
    let broken_ico = dir.path().join("broken.ico");
    fs::write(&broken_ico, b"nope").unwrap();
    assert_eq!(
        icons.extract(&id, &IconSource::new(&broken_ico)).unwrap(),
        None
    );
}

#[test]
fn missing_source_is_an_error() {
    let (dir, icons) = icons();
    let error = icons
        .extract(
            &AppId::generate(),
            &IconSource::new(dir.path().join("missing.exe")),
        )
        .unwrap_err();
    assert!(matches!(error, Error::Io { .. }), "{error}");
}

#[test]
fn remove_deletes_the_icon_and_tolerates_none() {
    let (_dir, icons) = icons();
    let id = AppId::generate();
    icons.remove(&id).unwrap();
    let path = icons
        .extract(&id, &IconSource::new(data_path(APP_EXE)))
        .unwrap()
        .unwrap();
    icons.remove(&id).unwrap();
    assert!(!path.exists());
}
