use rikka_nt_measures::levels::{Leaf, Level, levels};

const TOP: Leaf = Leaf {
    window: 1,
    within: 1,
    is_painted: true,
    is_apart: false,
    has_pictures: false,
    has_pictures_above: false,
};

fn plain(window: u32, within: u32) -> Leaf {
    Leaf {
        window,
        within,
        ..Leaf::default()
    }
}

fn painted(window: u32, within: u32) -> Leaf {
    Leaf {
        is_painted: true,
        ..plain(window, within)
    }
}

fn pictured(window: u32, within: u32) -> Leaf {
    Leaf {
        has_pictures: true,
        ..plain(window, within)
    }
}

fn apart(window: u32, within: u32) -> Leaf {
    Leaf {
        is_apart: true,
        ..plain(window, within)
    }
}

#[test]
fn painted_windows_show_above_the_pictures_they_are_in() {
    let cases: [(&str, Vec<Leaf>, Vec<Level>); 8] = [
        (
            "a shadow over painted windows, with a painted window of its own",
            vec![TOP, painted(2, 1), apart(3, 1), painted(4, 3)],
            vec![Level::Painted(3), Level::Painted(4)],
        ),
        (
            "a field in a window that is all pictures",
            vec![TOP, pictured(2, 1), plain(3, 2), painted(4, 3)],
            vec![Level::Pictures(2), Level::Painted(4)],
        ),
        (
            "windows that never painted",
            vec![TOP, pictured(2, 1), plain(3, 2), pictured(4, 3)],
            vec![Level::Pictures(2), Level::Pictures(4)],
        ),
        (
            "painted windows beside pictures",
            vec![TOP, pictured(2, 1), painted(3, 1)],
            vec![Level::Pictures(2)],
        ),
        (
            "painted windows in painted ones",
            vec![TOP, pictured(2, 1), painted(3, 2), painted(4, 3)],
            vec![Level::Pictures(2), Level::Painted(3)],
        ),
        (
            "pictures between painted windows",
            vec![
                TOP,
                pictured(2, 1),
                painted(3, 2),
                pictured(4, 3),
                painted(5, 4),
            ],
            vec![
                Level::Pictures(2),
                Level::Painted(3),
                Level::Pictures(4),
                Level::Painted(5),
            ],
        ),
        (
            "a painted window with pictures of its own",
            vec![
                TOP,
                pictured(2, 1),
                Leaf {
                    is_painted: true,
                    ..pictured(3, 2)
                },
            ],
            vec![Level::Pictures(2), Level::Painted(3), Level::Pictures(3)],
        ),
        (
            "pictures above all children",
            vec![
                TOP,
                Leaf {
                    has_pictures_above: true,
                    ..pictured(2, 1)
                },
                painted(3, 2),
                painted(4, 1),
            ],
            vec![
                Level::Pictures(2),
                Level::Painted(3),
                Level::PicturesAbove(2),
            ],
        ),
    ];
    for (name, tree, expected) in cases {
        assert_eq!(levels(&tree), expected, "{name}");
    }
}
