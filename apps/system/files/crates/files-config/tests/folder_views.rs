use std::path::PathBuf;

use files_config::{FolderView, FolderViews};
use files_core::{Location, SortKey, Sorting, ViewMode};

fn store() -> (tempfile::TempDir, PathBuf) {
    let state = tempfile::tempdir().expect("create temporary directory");
    let path = state.path().join("files").join("folder-views.json");
    (state, path)
}

fn folder(name: &str) -> Location {
    Location::from_path(format!("/home/someone/{name}"))
}

#[test]
fn choices_survive_a_restart() {
    let (_state, path) = store();
    let pictures = folder("Pictures");
    let by_size = Sorting::new().toggled(SortKey::Size);

    let first = FolderViews::at(&path);
    first.choose_view(&pictures, ViewMode::Icons);
    first.choose_sorting(&pictures, by_size);
    first.save().expect("save folder views");

    let restarted = FolderViews::at(&path);
    assert_eq!(
        restarted.recall(&pictures),
        FolderView {
            view: Some(ViewMode::Icons),
            sorting: Some(by_size),
        }
    );
    assert_eq!(restarted.recall(&folder("Music")), FolderView::default());
}

#[test]
fn saves_keep_choices_made_by_another_process() {
    let (_state, path) = store();
    let (pictures, documents) = (folder("Pictures"), folder("Documents"));
    let by_date = Sorting::new().toggled(SortKey::Modified);

    let manager = FolderViews::at(&path);
    let dialog = FolderViews::at(&path);
    manager.choose_view(&pictures, ViewMode::Icons);
    manager.save().expect("save from the manager");
    dialog.choose_sorting(&documents, by_date);
    dialog.save().expect("save from the dialog");

    assert_eq!(manager.recall(&documents).sorting, Some(by_date));
    let restarted = FolderViews::at(&path);
    assert_eq!(restarted.recall(&pictures).view, Some(ViewMode::Icons));
    assert_eq!(restarted.recall(&documents).sorting, Some(by_date));
}

#[test]
fn the_newer_choice_for_a_folder_wins() {
    let (_state, path) = store();
    let pictures = folder("Pictures");

    let earlier = FolderViews::at(&path);
    let later = FolderViews::at(&path);
    earlier.choose_view(&pictures, ViewMode::Icons);
    earlier.save().expect("save the earlier choice");
    later.choose_view(&pictures, ViewMode::Details);
    later.save().expect("save the later choice");
    earlier.choose_view(&folder("Music"), ViewMode::Icons);
    earlier.save().expect("save another folder");

    assert_eq!(
        FolderViews::at(&path).recall(&pictures).view,
        Some(ViewMode::Details)
    );
}

#[test]
fn administrator_views_share_the_folder_choice() {
    let (_state, path) = store();
    let etc = Location::from_path("/etc");
    let admin = etc
        .privileged()
        .expect("local folders have an administrator view");

    let views = FolderViews::at(&path);
    views.choose_view(&admin, ViewMode::Icons);

    assert_eq!(views.recall(&etc).view, Some(ViewMode::Icons));
}

#[test]
fn only_the_most_recent_choices_are_kept() {
    let (_state, path) = store();
    let views = FolderViews::at(&path);
    for index in 0..=FolderViews::REMEMBERED {
        views.choose_view(&folder(&index.to_string()), ViewMode::Icons);
    }
    views.save().expect("save folder views");

    let restarted = FolderViews::at(&path);
    assert_eq!(restarted.recall(&folder("0")), FolderView::default());
    assert_eq!(restarted.recall(&folder("1")).view, Some(ViewMode::Icons));
    let newest = FolderViews::REMEMBERED.to_string();
    assert_eq!(
        restarted.recall(&folder(&newest)).view,
        Some(ViewMode::Icons)
    );
}

#[test]
fn an_unreadable_file_is_kept_beside_the_new_one() {
    let (_state, path) = store();
    std::fs::create_dir_all(path.parent().expect("file has a folder")).expect("create folder");
    std::fs::write(&path, "not json").expect("write a broken file");
    let pictures = folder("Pictures");

    let views = FolderViews::at(&path);
    assert_eq!(views.recall(&pictures), FolderView::default());
    views.choose_view(&pictures, ViewMode::Icons);
    views.save().expect("save over the broken file");

    let kept = path.with_file_name("folder-views.json.unreadable");
    assert_eq!(
        std::fs::read_to_string(kept).expect("the broken file"),
        "not json"
    );

    assert_eq!(
        FolderViews::at(&path).recall(&pictures).view,
        Some(ViewMode::Icons)
    );
}
