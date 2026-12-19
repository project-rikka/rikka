use serde_json::{Value, json};
use twitter_core::{Cursor, MediaId, ReplyAudience, TweetId};
use twitter_web::{
    Composition, Feed, Method, Relation, SearchTab, compose, home, like, relation, search,
};

fn query_variables(url: &str) -> Value {
    let (_, query) = url.split_once("?variables=").expect("a variables query");
    let decoded = percent_encoding::percent_decode_str(query)
        .decode_utf8()
        .expect("utf-8 variables");
    serde_json::from_str(&decoded).expect("JSON variables")
}

#[test]
fn queries_are_gets_with_encoded_variables_and_provided_flags() {
    let request = home(
        Feed::ForYou,
        Some(&Cursor("C+1/2".to_owned())),
        &[TweetId::new(5)],
    );
    assert_eq!(request.method(), Method::Get);
    let url = request.url();
    assert!(
        url.starts_with(
            "https://x.com/i/api/graphql/tj7MjXSJlkhQxs0kVJHQWw/HomeTimeline?variables="
        )
    );
    let variables = query_variables(&url);
    assert_eq!(variables["cursor"], "C+1/2");
    assert_eq!(variables["count"], 20);
    assert_eq!(variables["seenTweetIds"], json!(["5"]));
    assert_eq!(
        variables["__relay_internal__pv__xclientsfeaturesappviewerisloggedinrelayprovider"],
        true
    );
    assert_eq!(
        variables["__relay_internal__pv__timelineuserbioautotranslationrelayprovider"],
        false
    );
}

#[test]
fn absent_cursors_are_omitted() {
    let variables = query_variables(&search("rust lang", SearchTab::Latest, None).url());
    assert!(variables.get("cursor").is_none());
    assert_eq!(variables["product"], "Latest");
    assert_eq!(variables["rawQuery"], "rust lang");
}

#[test]
fn mutations_post_the_query_id_and_variables() {
    let request = like(TweetId::new(42), true);
    assert_eq!(request.method(), Method::Post);
    assert_eq!(
        request.url(),
        "https://x.com/i/api/graphql/gWHQmsY1Atd_XuOoMR2v5A/FavoriteTweet"
    );
    assert_eq!(
        request.body(),
        Some(json!({ "queryId": "gWHQmsY1Atd_XuOoMR2v5A", "variables": { "tweetId": "42" } }))
    );
}

#[test]
fn compose_carries_reply_media_and_audience() {
    let request = compose(&Composition {
        text: "hi".to_owned(),
        reply_to: Some(TweetId::new(7)),
        media: vec![MediaId::new(9)],
        audience: ReplyAudience::Following,
        ..Composition::default()
    });
    let body = request.body().expect("a body");
    let variables = &body["variables"];
    assert_eq!(variables["tweet_text"], "hi");
    assert_eq!(variables["reply"]["in_reply_to_tweet_id"], "7");
    assert_eq!(variables["media"]["media_entities"][0]["media_id"], "9");
    assert_eq!(variables["conversation_control"]["mode"], "Community");
    assert!(variables.get("attachment_url").is_none());
}

#[test]
fn relations_post_forms_to_rest_paths() {
    let follow = relation(Relation::Follow, twitter_core::UserId::new(3));
    assert_eq!(
        follow.url,
        "https://x.com/i/api/1.1/friendships/create.json"
    );
    assert!(
        follow
            .form
            .contains(&("user_id".to_owned(), "3".to_owned()))
    );
    let mute = relation(Relation::Unmute, twitter_core::UserId::new(3));
    assert_eq!(mute.url, "https://x.com/i/api/1.1/mutes/users/destroy.json");
}
