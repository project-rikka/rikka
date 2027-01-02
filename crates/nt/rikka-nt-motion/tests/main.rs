mod bonds;
mod formulas;
mod glides;
mod keyframes;
mod outlines;
mod playheads;
mod segments;
mod spaces;

fn words(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

#[track_caller]
fn assert_near(found: f32, expected: f32) {
    assert!(
        (found - expected).abs() < 1e-3,
        "{found} is not close to {expected}"
    );
}
