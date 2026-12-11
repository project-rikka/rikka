use rikka_polymesh::{Influence, VertexWeights};

fn influence(group: u32, weight: f32) -> Influence {
    Influence { group, weight }
}

fn rows() -> Vec<Vec<Influence>> {
    vec![
        vec![influence(2, 0.25), influence(0, 0.75)],
        Vec::new(),
        vec![influence(1, 1.0)],
        vec![influence(3, 0.5), influence(1, 0.25), influence(0, 0.25)],
    ]
}

#[test]
fn rows_round_trip() {
    let weights: VertexWeights = rows().into_iter().collect();
    assert_eq!(weights.len(), 4);
    assert!(!weights.is_empty());
    let read: Vec<Vec<Influence>> = weights.rows().map(<[Influence]>::to_vec).collect();
    assert_eq!(read, rows());
    assert_eq!(weights.row(3), rows()[3].as_slice());
    assert_eq!(weights.get(4), None);
    assert_eq!(weights.weight(3, 1), 0.25);
    assert_eq!(weights.weight(1, 1), 0.0);
}

#[test]
fn gather_keeps_rows_and_entry_order() {
    let weights: VertexWeights = rows().into_iter().collect();
    let gathered = weights.gather(&[3, 3, 1, 0]);
    let expected: Vec<Vec<Influence>> = [3, 3, 1, 0].map(|row| rows()[row].clone()).into();
    let read: Vec<Vec<Influence>> = gathered.rows().map(<[Influence]>::to_vec).collect();
    assert_eq!(read, expected);
    assert_eq!(weights.gather(&[]), VertexWeights::new());
}

#[test]
fn edits_keep_other_rows_in_place() {
    let mut weights: VertexWeights = rows().into_iter().collect();
    weights.set(1, 4, 0.5);
    weights.set(0, 2, 0.125);
    weights.edit_rows(|row, influences| {
        if row == 2 {
            influences.clear();
        }
    });
    weights.push_copy(3);
    let mut expected = rows();
    expected[1].push(influence(4, 0.5));
    expected[0][0].weight = 0.125;
    expected[2].clear();
    expected.push(expected[3].clone());
    let read: Vec<Vec<Influence>> = weights.rows().map(<[Influence]>::to_vec).collect();
    assert_eq!(read, expected);

    let joined = VertexWeights::concat([
        weights.gather(&[0, 1]),
        VertexWeights::new(),
        weights.gather(&[3]),
    ]);
    assert_eq!(joined, weights.gather(&[0, 1, 3]));

    weights.resize(2);
    assert_eq!(weights.len(), 2);
    weights.resize(3);
    assert_eq!(weights.row(2), &[]);
    weights.resize(0);
    assert!(weights.is_empty());
    assert_eq!(VertexWeights::with_rows(0), VertexWeights::new());
}
