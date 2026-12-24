use std::collections::BTreeMap;

use ade_git::{Line, Repo};
use rikka_test_property::{Property, Source};

use crate::support::{git, repository, write};

const PIECES: [&str; 14] = [
    "a", "b", " ", " b", "\"", "\\", "\t", "\n", "'", "日本", "é", "\u{1}", ".txt", "\\101",
];

fn any_name(source: &mut Source) -> String {
    let folders = source.vec(0..=2, any_part);
    folders
        .into_iter()
        .chain([any_part(source)])
        .collect::<Vec<_>>()
        .join("/")
}

fn any_part(source: &mut Source) -> String {
    let pieces = source.vec(0..=4, |source| source.pick(&PIECES));
    format!("{}{}", source.pick(&["b", "x", "a"]), pieces.concat())
}

#[test]
fn a_commit_names_every_file_it_changed() {
    Property::new().cases(24).check(
        |source| {
            let mut files: Vec<String> = Vec::new();
            for name in source.vec(1..=5, any_name) {
                let clashes = files.iter().any(|known| {
                    *known == name
                        || known.starts_with(&format!("{name}/"))
                        || name.starts_with(&format!("{known}/"))
                });
                if !clashes {
                    files.push(name);
                }
            }
            files
        },
        |names| {
            let (folder, repo) = repository().expect("git makes a repository");
            let root = folder.path();
            let mut expected = BTreeMap::new();
            for (index, name) in names.iter().enumerate() {
                let content = format!("words of file {index}");
                write(root, name, &format!("{content}\n"));
                expected.insert(name.clone(), content);
            }
            git(root, &["add", "--all"]).expect("staged");
            git(root, &["commit", "--quiet", "-m", "names"]).expect("committed");

            assert_eq!(added(&repo, "HEAD"), expected);

            let moved = format!("moved b/{}", names[0]);
            write(root, &moved, &format!("{}\n", expected[&names[0]]));
            std::fs::remove_file(root.join(&names[0])).expect("removed");
            git(root, &["add", "--all"]).expect("staged");
            git(root, &["commit", "--quiet", "-m", "moved"]).expect("committed");
            let patch = repo.patch("HEAD").expect("a patch");
            let [file] = patch.files() else {
                panic!("not one file: {patch:?}");
            };
            assert_eq!(file.path(), std::path::Path::new(&moved));
            assert_eq!(file.from(), Some(std::path::Path::new(&names[0])));
        },
    );
}

fn added(repo: &Repo, commit: &str) -> BTreeMap<String, String> {
    repo.patch(commit)
        .expect("a patch")
        .files()
        .iter()
        .map(|file| {
            let lines: String = file
                .lines()
                .iter()
                .filter_map(|line| match line {
                    Line::Added { content, .. } => Some(content.as_str()),
                    _ => None,
                })
                .collect();
            (file.path().to_string_lossy().into_owned(), lines)
        })
        .collect()
}
