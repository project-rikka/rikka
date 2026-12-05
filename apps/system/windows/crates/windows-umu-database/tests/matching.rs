use windows_umu_database::{Query, Reason};

use crate::support;

struct Case {
    title: &'static str,
    executable: Option<&'static str>,
    top: Option<(&'static str, Reason)>,
    confident: bool,
}

const fn case(
    title: &'static str,
    executable: Option<&'static str>,
    top: Option<(&'static str, Reason)>,
    confident: bool,
) -> Case {
    Case {
        title,
        executable,
        top,
        confident,
    }
}

#[test]
fn ranking_table() {
    use Reason::{Acronym, ExactTitle, Executable, Fuzzy, Words};
    let cases = [
        case(
            "Cyberpunk 2077",
            None,
            Some(("umu-1091500", ExactTitle)),
            true,
        ),
        case(
            "  cyberpunk -- 2077!",
            None,
            Some(("umu-1091500", ExactTitle)),
            true,
        ),
        case(
            "Assassins Creed Valhalla",
            None,
            Some(("umu-2208920", ExactTitle)),
            true,
        ),
        case(
            "Beyond Good and Evil",
            None,
            Some(("umu-15130", ExactTitle)),
            true,
        ),
        case("zero zone", None, Some(("umu-zerozone", ExactTitle)), true),
        case("bg3", None, Some(("umu-1086940", Acronym)), true),
        case("GTA V", None, Some(("umu-271590", Acronym)), true),
        case("FNV", None, Some(("umu-22380", Acronym)), true),
        case(
            "Skyrim Special Edition",
            None,
            Some(("umu-489830", Words)),
            true,
        ),
        case("The Last of Us", None, Some(("umu-1888930", Words)), true),
        case("witcher 2", None, Some(("umu-20920", Words)), false),
        case("Skyrm Special", None, Some(("umu-489830", Fuzzy)), false),
        case(
            "Duet Night",
            Some("C:\\Games\\EMLAUNCHER.EXE"),
            Some(("umu-3950020", Executable)),
            true,
        ),
        case(
            "",
            Some("alanwake2.exe"),
            Some(("umu-93f2a8c3547846eda966cb3c152a026e", Executable)),
            false,
        ),
        case("Notepad", Some("notepad.exe"), None, false),
        case("zzzz", None, None, false),
        case("", None, None, false),
        case("the", None, None, false),
    ];
    let database = support::database();
    for case in cases {
        let mut query = Query::new(case.title);
        if let Some(executable) = case.executable {
            query = query.with_executable(executable);
        }
        let name = format!("{:?} {:?}", case.title, case.executable);
        let found = database.suggest(&query);
        let top = found
            .first()
            .map(|top| (top.record.umu_id.as_str(), top.reason));
        assert_eq!(top, case.top, "{name}");
        let confident = database.best_confident(&query);
        assert_eq!(confident.is_some(), case.confident, "{name}");
        if let Some(confident) = confident {
            assert_eq!(Some(&confident), found.first(), "{name}");
            assert!(confident.score.is_confident(), "{name}");
        }
    }
}

#[test]
fn ambiguous_titles_are_never_picked() {
    let database = support::database();
    for title in ["Alien Breed", "Fallout", "Genshin Impact"] {
        let query = Query::new(title);
        assert!(database.suggest(&query).len() >= 2, "{title}");
        assert_eq!(database.best_confident(&query), None, "{title}");
    }
}

#[test]
fn suggestions_are_distinct_games_best_first() {
    let database = support::database();
    let found = database.suggest(&Query::new("Fallout").with_limit(10));
    let ids: Vec<&str> = found
        .iter()
        .map(|found| found.record.umu_id.as_str())
        .collect();
    assert_eq!(ids.len(), 3);
    assert_eq!(
        ids.iter().collect::<std::collections::HashSet<_>>().len(),
        ids.len()
    );
    assert!(found.windows(2).all(|pair| pair[0].score >= pair[1].score));
    assert_eq!(found[0].record.title, "Fallout 4");
}

#[test]
fn limit_caps_suggestions() {
    let database = support::database();
    assert_eq!(
        database
            .suggest(&Query::new("Alien Breed").with_limit(2))
            .len(),
        2
    );
    assert!(
        database
            .suggest(&Query::new("Alien Breed").with_limit(0))
            .is_empty()
    );
}
