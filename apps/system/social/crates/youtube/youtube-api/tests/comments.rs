use youtube_api::Comments;

use crate::support::answer;

#[test]
fn comments_join_threads_with_entities() {
    let comments = Comments::from_response(&answer("comments"));
    assert!(
        comments
            .count
            .as_deref()
            .is_some_and(|count| count.contains("2,463,700"))
    );
    let first = &comments.threads[0];
    assert_eq!(first.comment.id, "UgwPwTibxdgqCHZxktd4AaABAg");
    assert_eq!(first.comment.author, "@bdr8823");
    assert_eq!(first.comment.published, "7 年前");
    assert_eq!(first.comment.likes.as_deref(), Some("7.6万"));
    assert_eq!(first.comment.replies.as_deref(), Some("772"));
    assert!(first.comment.text.text.contains("algebra teacher"));
    assert!(first.replies.is_some());
    assert!(!first.comment.hearted);
}

#[test]
fn comments_offer_sortings() {
    let comments = Comments::from_response(&answer("comments"));
    assert_eq!(comments.sortings.len(), 2);
    assert!(comments.sortings[0].selected);
    assert!(!comments.sortings[1].selected);
    assert_ne!(
        comments.sortings[0].continuation.token,
        comments.sortings[1].continuation.token
    );
}
