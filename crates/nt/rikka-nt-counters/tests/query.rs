use rikka_nt_counters::{Counter, Instance, Item, Query, names};

fn half(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn short(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap())
}

fn text(bytes: &[u8], at: usize) -> String {
    let units = (at..).step_by(2).map(|at| short(bytes, at));
    String::from_utf16(&units.take_while(|unit| *unit != 0).collect::<Vec<_>>()).unwrap()
}

fn instances() -> Vec<Instance> {
    let counters = vec![
        (0, Counter::Word(0x1_0000_0002)),
        (3, Counter::Half(7)),
        (40, Counter::Half(9)),
    ];
    [("0,0", 0), ("0,1", 1), ("_Total", 65)]
        .map(|(name, number)| Instance {
            name: name.to_owned(),
            number,
            counters: counters.clone(),
        })
        .to_vec()
}

fn item(instance: &str) -> Item {
    Item {
        set: "Set".to_owned(),
        instance: instance.to_owned(),
        number: None,
        counters: u64::MAX,
        data: 0xaa55,
        takes_all: true,
    }
}

fn names_in(answer: &[u8]) -> Vec<String> {
    let mut found = Vec::new();
    let mut at = half(answer, 4) as usize;
    while at < answer.len() {
        let end = at + half(answer, at) as usize;
        let mut instance = at + half(answer, at + 4) as usize;
        for _ in 0..half(answer, at + 8) {
            found.push(text(answer, instance + 0x10));
            instance += half(answer, instance) as usize;
        }
        assert_eq!(instance, end);
        at = end;
    }
    found
}

#[test]
fn answer_holds_wanted_counters() {
    let mut query = Query::default();
    query.add(Item {
        counters: 1 | 1 << 40,
        ..item("0,1")
    });
    let answer = query.collect(|set| {
        assert_eq!(set, "Set");
        instances()
    });
    assert_eq!(half(&answer, 0) as usize, answer.len());
    assert_eq!(half(&answer, 8), 1);
    let item = &answer[0x10..];
    assert_eq!(half(item, 8), 1);
    assert_eq!(half(item, 0x18), 0xaa55);
    let instance = &item[0x20..];
    assert_eq!(half(instance, 4), 1);
    assert_eq!(text(instance, 0x10), "0,1");
    assert_eq!(half(instance, 12), 2);
    let first = &instance[half(instance, 8) as usize..];
    assert_eq!((short(first, 4), short(first, 6)), (0, 8));
    assert_eq!((half(first, 8), half(first, 12)), (2, 1));
    let second = &first[half(first, 0) as usize..];
    assert_eq!((short(second, 4), short(second, 6)), (40, 4));
    assert_eq!(half(second, 8), 9);
}

#[test]
fn items_choose_their_instances() {
    let cases = [
        (item("*"), vec!["0,0", "0,1", "_Total"]),
        (item("0,*"), vec!["0,0", "0,1"]),
        (item("?,1"), vec!["0,1"]),
        (item("_total"), vec!["_Total"]),
        (item("*o?l"), vec![]),
        (item("*t*l"), vec!["_Total"]),
        (item("0"), vec![]),
        (item(""), vec![]),
        (
            Item {
                takes_all: false,
                ..item("*")
            },
            vec!["0,0"],
        ),
        (
            Item {
                number: Some(65),
                ..item("*")
            },
            vec!["_Total"],
        ),
    ];
    for (item, expected) in cases {
        let case = format!("{item:?}");
        let mut query = Query::default();
        query.add(item);
        assert_eq!(
            names_in(&query.collect(|_| instances())),
            expected,
            "{case}"
        );
    }
}

#[test]
fn items_come_and_go() {
    let mut query = Query::default();
    let first = query.add(item("0,0"));
    let second = query.add(item("0,1"));
    assert!(query.remove(first));
    assert!(!query.remove(first));
    query.item(second).unwrap().data = 3;
    let answer = query.collect(|_| instances());
    assert_eq!(names_in(&answer), ["0,1"]);
    assert_eq!(half(&answer, 0x10 + 0x18), 3);
}

#[test]
fn items_of_a_set_share_one_measurement() {
    let mut query = Query::default();
    for set in ["Set", "SET", "Other"] {
        query.add(Item {
            set: set.to_owned(),
            ..item("_Total")
        });
    }
    let mut asked = Vec::new();
    let answer = query.collect(|set| {
        asked.push(set.to_owned());
        instances()
    });
    assert_eq!(asked, ["Set", "Other"]);
    assert_eq!(names_in(&answer), ["_Total"; 3]);
}

#[test]
fn lists_names() {
    let answer = names(&instances(), "0,*");
    assert_eq!((half(&answer, 0), half(&answer, 4)), (2, 8));
    assert_eq!(
        (half(&answer, 12), text(&answer, 16)),
        (0, "0,0".to_owned())
    );
    let second = &answer[8 + half(&answer, 8) as usize..];
    assert_eq!((half(second, 4), text(second, 8)), (1, "0,1".to_owned()));
    assert_eq!(half(second, 0) as usize, second.len());
}
