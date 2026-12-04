use glam::Vec3;

const PATH: &str = "crates/model/rikka-spatial/tests/data/weld.txt";

pub(crate) struct Fixture {
    pub(crate) distance: f32,
    pub(crate) points: Vec<Vec3>,
    pub(crate) weld_groups: Vec<Vec<u32>>,
}

fn numbers<T: std::str::FromStr>(line: &str) -> Vec<T> {
    line.split_whitespace()
        .map(|number| {
            number
                .parse()
                .unwrap_or_else(|_| panic!("a number: {number}"))
        })
        .collect()
}

pub(crate) fn load() -> Fixture {
    let text = std::fs::read_to_string(PATH).expect("the weld fixture");
    let mut sections: Vec<(&str, Vec<&str>)> = Vec::new();
    for line in text.lines().filter(|line| !line.is_empty()) {
        match line.strip_prefix('[') {
            Some(name) => sections.push((name.trim_end_matches(']'), Vec::new())),
            None => sections.last_mut().expect("a section header").1.push(line),
        }
    }
    let section = |name: &str| -> &[&str] {
        &sections
            .iter()
            .find(|(candidate, _)| *candidate == name)
            .unwrap_or_else(|| panic!("section {name}"))
            .1
    };
    Fixture {
        distance: numbers(section("distance")[0])[0],
        points: section("points")
            .iter()
            .map(|line| {
                let [x, y, z] = numbers::<f32>(line)[..] else {
                    panic!("a point: {line}");
                };
                Vec3::new(x, y, z)
            })
            .collect(),
        weld_groups: section("weld_groups")
            .iter()
            .map(|line| numbers(line))
            .collect(),
    }
}
