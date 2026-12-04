use std::collections::BTreeMap;

use rikka_nix_edit::{AttrPath, Document, Error, Expr, Formals, Set};
use rikka_test_nixfmt::assert_formatted;
use rikka_test_property::{Property, Source};

const HEADS: [&str; 4] = ["services", "boot", "rikka-shell", "two words"];
const LEAVES: [&str; 4] = ["enable", "name", "x-y", "with space"];
const KEPT: &str = "--- kept ---";

fn path(source: &mut Source) -> AttrPath {
    AttrPath::new([source.pick(&HEADS), source.pick(&LEAVES)]).expect("a static path")
}

fn scalar(source: &mut Source) -> Expr {
    match source.below(4) {
        0 => Expr::Null,
        1 => Expr::Bool(source.bool()),
        2 => Expr::Int(source.int(i64::MIN + 1..)),
        _ => Expr::String(source.string(0..=12)),
    }
}

fn value(source: &mut Source) -> Expr {
    match source.chance(0.8) {
        true => scalar(source),
        false => Expr::List(source.vec(0..=3, scalar)),
    }
}

#[derive(Debug)]
enum Edit {
    Set(AttrPath, Expr),
    Remove(AttrPath),
    Unwritable(AttrPath),
}

#[derive(Debug)]
struct Script {
    initial: Vec<(AttrPath, Expr)>,
    edits: Vec<Edit>,
}

fn script(source: &mut Source) -> Script {
    Script {
        initial: source.vec(0..=6, |source| (path(source), value(source))),
        edits: source.vec(0..=12, |source| match source.below(10) {
            0..=6 => Edit::Set(path(source), value(source)),
            7 | 8 => Edit::Remove(path(source)),
            _ => Edit::Unwritable(path(source)),
        }),
    }
}

fn agrees(document: &Document, model: &BTreeMap<AttrPath, Expr>) {
    let reparsed = Document::parse(document.source()).expect("the edited source re-parses");
    let mut paths = reparsed.paths().expect("the body is readable");
    paths.sort();
    assert_eq!(paths, model.keys().cloned().collect::<Vec<_>>());
    for (path, value) in model {
        assert_eq!(
            reparsed.get::<Expr>(path),
            Ok(Some(value.clone())),
            "{path:?}"
        );
    }
    assert!(document.source().contains(KEPT), "the comment was lost");
}

#[test]
fn edits_change_only_what_they_name_and_stay_nixfmt_formatted() {
    Property::new().cases(64).check(script, |script| {
        let mut model: BTreeMap<AttrPath, Expr> = script.initial.iter().cloned().collect();
        let mut body = Set::new().comment(KEPT);
        for (path, value) in &model {
            body = body.bind(path.clone(), value.clone());
        }
        let mut document = Document::new(Expr::lambda(Formals::new(["pkgs"]).ellipsis(), body))
            .expect("generated values are writable");
        assert_formatted(document.source());
        agrees(&document, &model);
        for edit in &script.edits {
            match edit {
                Edit::Set(path, value) => {
                    if !model.contains_key(path) {
                        let mut probe = document.clone();
                        probe.set(path.clone(), value.clone()).unwrap();
                        probe.remove(path.clone()).unwrap();
                        assert_eq!(
                            probe.source(),
                            document.source(),
                            "set then remove {path:?}"
                        );
                    }
                    document.set(path.clone(), value.clone()).unwrap();
                    model.insert(path.clone(), value.clone());
                }
                Edit::Remove(path) => {
                    document.remove(path.clone()).unwrap();
                    model.remove(path);
                }
                Edit::Unwritable(path) => {
                    let before = document.source().to_owned();
                    assert!(matches!(
                        document.set(path.clone(), Expr::Int(i64::MIN)),
                        Err(Error::Number(_))
                    ));
                    assert_eq!(document.source(), before);
                }
            }
            agrees(&document, &model);
        }
        assert_formatted(document.source());
    });
}
