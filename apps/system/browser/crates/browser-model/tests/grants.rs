use browser_model::{Ask, Plan, plan};
use browser_store::Decision;

#[test]
fn plans_follow_every_remembered_decision() {
    let asks = || Some(vec![Ask::Camera, Ask::Microphone]);
    let cases = [
        (None, None, Plan::Prompt(vec![Ask::Camera, Ask::Microphone])),
        (
            Some(Decision::Allow),
            None,
            Plan::Prompt(vec![Ask::Camera, Ask::Microphone]),
        ),
        (Some(Decision::Allow), Some(Decision::Allow), Plan::Allow),
        (Some(Decision::Allow), Some(Decision::Deny), Plan::Deny),
    ];
    for (camera, microphone, expected) in cases {
        let decided = |ask: Ask| match ask {
            Ask::Camera => camera,
            Ask::Microphone => microphone,
            _ => None,
        };
        assert_eq!(plan(asks(), decided), expected, "{camera:?} {microphone:?}");
    }
    assert_eq!(plan(None, |_| Some(Decision::Allow)), Plan::Deny);
}
