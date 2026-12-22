use rikka_assist::{Answer, handles, tool_named};
use rikka_tool::{Progress, Reply};
use tokio::sync::oneshot;

#[derive(Clone, Copy)]
enum Pose {
    Look,
    Walk,
}

fn stem(pose: Pose) -> &'static str {
    match pose {
        Pose::Look => "look",
        Pose::Walk => "walk",
    }
}

#[test]
fn handles_number_repeated_names() {
    let names = ["Miku", "Rin", "Miku", "Miku", "Rin"].map(str::to_owned);
    assert_eq!(
        handles(names),
        ["Miku", "Rin", "Miku (2)", "Miku (3)", "Rin (2)"]
    );
}

#[test]
fn tool_named_finds_stems_and_lists_the_rest() {
    let tools = [Pose::Look, Pose::Walk];
    assert_eq!(
        stem(tool_named("Dance", &tools, stem, "walk").unwrap()),
        "walk"
    );
    assert_eq!(
        tool_named("Dance", &tools, stem, "run").err().unwrap(),
        "Dance has no tool \"run\"; its tools are look, walk"
    );
}

#[tokio::test]
async fn an_answer_is_headed_by_all_the_news() {
    let (sender, answered) = oneshot::channel();
    let answer = Answer::<String>::new(sender, Progress::unfollowed())
        .telling(None)
        .telling(Some("The person drew a line.".into()))
        .telling(Some("The person undid it.".into()));
    answer.send(Ok(Reply::new("Done.")));
    let reply = answered.await.expect("answered").expect("a reply");
    assert_eq!(
        reply.text(),
        "The person drew a line.\nThe person undid it.\nDone."
    );

    let (sender, answered) = oneshot::channel();
    Answer::<String>::new(sender, Progress::unfollowed())
        .telling(Some("The person left.".into()))
        .send(Err("Nothing was changed.".into()));
    assert_eq!(
        answered.await.expect("answered").map(|_| ()),
        Err("The person left.\nNothing was changed.".to_owned())
    );
}
