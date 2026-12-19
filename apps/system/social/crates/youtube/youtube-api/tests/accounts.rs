use youtube_api::{PageId, Roster};

use crate::support::answer;

#[test]
fn roster_lists_the_owner_and_brand_channels_of_the_signed_in_account() {
    let roster = Roster::from_response(&answer("accounts"));
    let listed: Vec<(&str, Option<&str>)> = roster
        .channels
        .iter()
        .map(|channel| {
            (
                channel.name.as_str(),
                channel.page.as_ref().map(PageId::as_str),
            )
        })
        .collect();
    assert_eq!(
        listed,
        [
            ("Aiko Tanaka", None),
            ("Aiko Cooks", Some("222222222222222222222")),
            ("Aiko Plays", Some("333333333333333333333")),
        ]
    );
}

#[test]
fn roster_reads_handles_bylines_and_avatars() {
    let roster = Roster::from_response(&answer("accounts"));
    let cooks = &roster.channels[1];
    assert_eq!(cooks.handle.as_deref(), Some("@aikocooks"));
    assert_eq!(cooks.byline.as_deref(), Some("1.2K subscribers"));
    assert!(!cooks.avatar.is_empty());
    assert_eq!(roster.channels[2].handle, None);
}

#[test]
fn roster_of_a_signed_out_answer_is_empty() {
    let roster = Roster::from_response(&serde_json::json!({ "responseContext": {} }));
    assert!(roster.channels.is_empty());
}
