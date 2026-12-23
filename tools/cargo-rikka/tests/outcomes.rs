use std::time::Duration;

use cargo_rikka::Outcome;

#[test]
fn results_are_read_from_the_runner() {
    let outcomes = Outcome::parse(
        "noise\n\
         result\t0\t1500\t0\tmath::adds\n\
         result\t101\t20\t1\tmath::divides by zero\n\
         result\t124\t60000000\t2\tslow\n",
    )
    .expect("the runner's lines are well formed");
    assert_eq!(outcomes.len(), 3);
    assert!(outcomes[0].passed());
    assert_eq!(outcomes[0].took, Duration::from_micros(1500));
    assert_eq!(outcomes[1].name, "math::divides by zero");
    assert!(!outcomes[1].passed() && !outcomes[1].timed_out());
    assert!(outcomes[2].timed_out());
}

#[test]
fn a_line_cut_short_is_an_error() {
    assert!(Outcome::parse("result\t0\t15").is_err());
}
