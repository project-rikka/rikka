use rikka_sparse::{Limits, Triplets};

#[test]
fn a_chain_of_springs_settles_on_a_line() {
    let size = 200;
    let mut triplets = Triplets::new(size);
    for index in 0..size {
        triplets.add(index, index, 1.0);
        triplets.add(index, index, 1.0);
        if index > 0 {
            triplets.add(index, index - 1, -1.0);
            triplets.add(index - 1, index, -1.0);
        }
    }
    let matrix = triplets.build();
    let mut right = vec![0.0; size];
    right[size - 1] = 1.0;
    let mut solution = vec![0.0; size];
    assert!(matrix.solve(&right, &mut solution, Limits::default()));
    for (index, value) in solution.iter().enumerate() {
        let expected = (index + 1) as f64 / (size + 1) as f64;
        assert!((value - expected).abs() < 1e-5, "{index}: {value}");
    }
}
