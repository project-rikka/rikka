use std::time::Duration;

use serde_json::json;
use youtube_api::Notifications;

use crate::support::answer;

#[test]
fn the_bell_menu_lists_notifications_in_order_with_their_targets() {
    let listed = Notifications::from_response(&answer("notifications"));
    let ids: Vec<&str> = listed.items.iter().map(|item| item.id.as_str()).collect();
    assert_eq!(ids, ["7001", "7000"]);
    let first = &listed.items[0];
    assert_eq!(first.message, "Aiko Cooks uploaded: Five-minute ramen");
    assert_eq!(first.sent, "3 hours ago");
    assert_eq!(
        first.url.as_deref(),
        Some("https://www.youtube.com/watch?v=aaaaaaaaaaa")
    );
    assert_eq!(first.opening.as_deref(), Some("CAEQ-first"));
    assert!(!first.read);
    assert!(!first.face.is_empty());
    assert!(!first.picture.is_empty());
    let second = &listed.items[1];
    assert_eq!(second.message, "Aiko Plays is live: Late night run");
    assert!(second.read);
    assert_eq!(second.opening, None);
    assert_eq!(listed.continuation.as_deref(), Some("next-page"));
}

#[test]
fn sent_times_become_ages_in_every_interface_language() {
    let age = |sent: &str| {
        let answer = json!({ "notificationRenderer": {
            "notificationId": "1",
            "shortMessage": { "simpleText": "message" },
            "sentTimeText": { "simpleText": sent },
        } });
        Notifications::from_response(&answer).items[0].age
    };
    let minutes = |count: u64| Some(Duration::from_secs(count * 60));
    assert_eq!(age("3 hours ago"), minutes(180));
    assert_eq!(age("1 minute ago"), minutes(1));
    assert_eq!(age("2 weeks ago"), minutes(2 * 7 * 24 * 60));
    assert_eq!(age("1,200 seconds ago"), minutes(20));
    assert_eq!(age("5 分前"), minutes(5));
    assert_eq!(age("2 時間前"), minutes(120));
    assert_eq!(age("3 日前"), minutes(3 * 24 * 60));
    assert_eq!(age("1 か月前"), minutes(30 * 24 * 60));
    assert_eq!(age("4小时前"), minutes(240));
    assert_eq!(age("2个月前"), minutes(2 * 30 * 24 * 60));
    assert_eq!(age("1 年前"), minutes(365 * 24 * 60));
    assert_eq!(age("Premiering soon"), None);
}

#[test]
fn unseen_counts_read_both_answer_shapes() {
    assert_eq!(
        Notifications::unseen_from_response(&json!({ "unseenCount": 4 })),
        4
    );
    assert_eq!(
        Notifications::unseen_from_response(&json!({ "actions": [
            { "updateNotificationsUnseenCountAction": { "unseenCount": 7 } }
        ] })),
        7
    );
    assert_eq!(
        Notifications::unseen_from_response(&json!({ "responseContext": {} })),
        0
    );
}
