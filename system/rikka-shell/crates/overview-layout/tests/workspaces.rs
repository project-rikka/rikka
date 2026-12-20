use overview_layout::{listed, stepped};

const COUNT: usize = 10;

#[test]
fn every_workspace_up_to_the_next_free_one_is_listed() {
    let cases: [(&str, &[usize], usize, &[usize]); 6] = [
        ("an empty desktop", &[], 1, &[1, 2]),
        ("windows only on the second", &[2], 2, &[1, 2, 3]),
        ("a gap between occupied ones", &[1, 4], 1, &[1, 2, 3, 4, 5]),
        (
            "an empty shown workspace past the windows",
            &[2],
            5,
            &[1, 2, 3, 4, 5, 6],
        ),
        (
            "the last workspace occupied",
            &[10],
            10,
            &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
        ),
        (
            "the one before the last shown",
            &[],
            9,
            &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
        ),
    ];
    for (case, occupied, showing, expected) in cases {
        assert_eq!(
            listed(occupied.iter().copied(), showing, COUNT),
            expected,
            "{case}"
        );
    }
}

#[test]
fn steps_stay_within_the_listed_workspaces() {
    let spaces = [1, 2, 3];
    let cases: [(usize, i32, Option<usize>); 5] = [
        (2, -1, Some(1)),
        (2, 1, Some(3)),
        (1, -1, None),
        (3, 1, None),
        (1, 5, Some(3)),
    ];
    for (showing, step, expected) in cases {
        assert_eq!(
            stepped(&spaces, showing, step),
            expected,
            "from {showing} by {step}"
        );
    }
}
