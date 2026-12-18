use rikka_sum_tree::SumTree;
use rikka_test_property::{Property, Source, StateMachine};

#[derive(Debug)]
enum Operation {
    Splice {
        start: usize,
        end: usize,
        values: Vec<i64>,
    },
    Set {
        index: usize,
        value: i64,
    },
    Rebuild(Vec<i64>),
}

struct Machine {
    tree: SumTree<i64>,
    model: Vec<i64>,
}

fn values(source: &mut Source, most: usize) -> Vec<i64> {
    let len = source.int(0..=most);
    (0..len).map(|_| source.int(0..=9)).collect()
}

impl StateMachine for Machine {
    type Operation = Operation;

    fn operation(&self, source: &mut Source) -> Operation {
        let len = self.model.len();
        match source.weighted(&[(6, 0), (3, 1), (1, 2)]) {
            0 => {
                let start = source.int(0..=len);
                let end = source.int(start..=(start + 40).min(len));
                let most = source.pick(&[3, 40, 700]);
                Operation::Splice {
                    start,
                    end,
                    values: values(source, most),
                }
            }
            1 if len > 0 => Operation::Set {
                index: source.int(0..len),
                value: source.int(0..=9),
            },
            _ => Operation::Rebuild(values(source, 300)),
        }
    }

    fn apply(&mut self, operation: &Operation) {
        match operation {
            Operation::Splice { start, end, values } => {
                self.tree.splice(*start..*end, values.iter().copied());
                self.model.splice(*start..*end, values.iter().copied());
            }
            Operation::Set { index, value } => {
                let old = self.tree.set(*index, *value);
                assert_eq!(old, self.model[*index]);
                self.model[*index] = *value;
            }
            Operation::Rebuild(values) => {
                self.tree = values.iter().copied().collect();
                self.model.clone_from(values);
            }
        }
        self.agrees();
    }
}

impl Machine {
    fn agrees(&self) {
        assert_eq!(self.tree.len(), self.model.len());
        assert_eq!(self.tree.total(), self.model.iter().sum::<i64>());
        let prefixes: Vec<i64> = std::iter::once(0)
            .chain(self.model.iter().scan(0, |sum, value| {
                *sum += value;
                Some(*sum)
            }))
            .collect();
        for (index, value) in self.model.iter().enumerate() {
            assert_eq!(
                self.tree.before(index),
                prefixes[index],
                "prefix before {index}"
            );
            assert_eq!(self.tree.get(index), Some(*value), "value at {index}");
        }
        let total = prefixes[self.model.len()];
        assert_eq!(self.tree.before(self.model.len()), total);
        assert_eq!(self.tree.get(self.model.len()), None);
        for limit in [0, 1, 7, total / 3, total / 2, total, total + 1] {
            let expected = prefixes.iter().rposition(|&sum| sum <= limit).unwrap_or(0);
            assert_eq!(
                self.tree.find(|sum| sum <= limit),
                (expected, prefixes[expected]),
                "find within {limit}"
            );
        }
    }
}

#[test]
fn sum_tree_matches_a_vector() {
    Property::new().steps(1..60).check_machine(|| Machine {
        tree: SumTree::default(),
        model: Vec::new(),
    });
}

#[test]
fn appending_one_value_at_a_time_keeps_prefixes() {
    let mut tree = SumTree::default();
    for value in 0..5000_i64 {
        tree.splice(tree.len()..tree.len(), [value % 7]);
    }
    let model: Vec<i64> = (0..5000).map(|value| value % 7).collect();
    assert_eq!(tree.len(), model.len());
    for index in (0..=model.len()).step_by(97) {
        assert_eq!(tree.before(index), model[..index].iter().sum::<i64>());
    }
    for _ in 0..4990 {
        tree.splice(0..1, []);
    }
    assert_eq!(tree.len(), 10);
    assert_eq!(tree.total(), model[4990..].iter().sum::<i64>());
}
