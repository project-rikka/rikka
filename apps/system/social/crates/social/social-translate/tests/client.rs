use rikka_languages::Language;
use rikka_translate::Failure;
use social_translate::{Client, Passage, Piece, Role};

use crate::support::{Answer, Fake, french};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Mark {
    Mention,
    Bold,
}

#[tokio::test]
async fn concurrent_passages_share_one_request_and_keep_their_marks() {
    let fake = Fake::leaked(Answer::Words);
    let client = Client::new().expect("create client");
    let marked = Passage::from_spans(
        "hello @world, world",
        [
            (6..12, Role::Keep(Mark::Mention)),
            (14..19, Role::Style(Mark::Bold)),
        ],
    );
    let plain: Passage<Mark> = Passage::plain("hello\nworld");
    let (first, second) = tokio::join!(
        client.translate(fake, french(), marked),
        client.translate(fake, french(), plain),
    );
    let first = first.expect("first translation");
    let second = second.expect("second translation");
    assert_eq!(fake.calls().len(), 1);
    assert_eq!(
        first.passage().flattened(),
        (
            "bonjour @world, monde".to_owned(),
            vec![(8..14, Mark::Mention), (16..21, Mark::Bold)]
        )
    );
    assert_eq!(first.source(), Language::lookup("en"));
    assert_eq!(
        second.passage().paragraphs(),
        [vec![Piece::Text("bonjour\nmonde".to_owned())]]
    );
}

#[tokio::test]
async fn wordless_passages_are_not_sent() {
    let fake = Fake::leaked(Answer::Words);
    let client = Client::new().expect("create client");
    let passage = Passage::from_spans("@world 🎉", [(0..6, Role::Keep(Mark::Mention))]);
    let translated = client
        .translate(fake, french(), passage.clone())
        .await
        .expect("untouched passage");
    assert_eq!(translated.passage(), &passage);
    assert!(fake.calls().is_empty());
}

#[tokio::test]
async fn long_paragraphs_are_split_and_joined_again() {
    let fake = Fake::leaked(Answer::Words);
    let client = Client::new().expect("create client");
    let line = "hello world ".repeat(40);
    let text = format!("{}\n", line.trim_end()).repeat(20);
    let translated = client
        .translate::<Mark>(fake, french(), Passage::plain(text.clone()))
        .await
        .expect("long translation");
    let calls = fake.calls();
    assert!(calls.concat().len() > 1, "{} strings", calls.concat().len());
    assert_eq!(
        translated.passage().flattened().0,
        text.replace("hello", "bonjour").replace("world", "monde")
    );
}

#[tokio::test]
async fn a_failed_shared_batch_is_retried_per_passage() {
    let fake = Fake::leaked(Answer::RefusesAny("broken"));
    let client = Client::new().expect("create client");
    let (good, bad) = tokio::join!(
        client.translate::<Mark>(fake, french(), Passage::plain("hello")),
        client.translate::<Mark>(fake, french(), Passage::plain("broken world")),
    );
    assert_eq!(
        good.expect("the good passage").passage().flattened().0,
        "bonjour"
    );
    assert_eq!(bad, Err(Failure::Service));
    assert_eq!(fake.calls().len(), 3);
}

#[tokio::test]
async fn a_rate_limit_rests_the_service() {
    let fake = Fake::leaked(Answer::RateLimited);
    let client = Client::new().expect("create client");
    let first = client
        .translate::<Mark>(fake, french(), Passage::plain("hello"))
        .await;
    assert_eq!(first, Err(Failure::Busy));
    let second = client
        .translate::<Mark>(fake, french(), Passage::plain("world"))
        .await;
    assert_eq!(second, Err(Failure::Busy));
    assert_eq!(fake.calls().len(), 1);
}
