use browser_pages::{Cause, VisitTracker};
use browser_store::Transition;

fn seen(
    tracker: &mut VisitTracker,
    chain: &[&str],
    found: Option<Transition>,
) -> Vec<(String, Transition)> {
    let chain: Vec<String> = chain.iter().map(|url| (*url).to_owned()).collect();
    tracker
        .visited(&chain, found)
        .into_iter()
        .map(|visited| (visited.url, visited.transition))
        .collect()
}

#[test]
fn the_cause_set_by_the_app_names_the_next_visit_only() {
    let cases = [
        (Cause::Typed, Some(Transition::Typed)),
        (Cause::Generated, Some(Transition::Generated)),
        (Cause::Link, Some(Transition::Link)),
        (Cause::BackForward, Some(Transition::BackForward)),
        (Cause::Reload, Some(Transition::Reload)),
        (Cause::Restored, None),
    ];
    for (cause, expected) in cases {
        let mut tracker = VisitTracker::default();
        tracker.set_cause(cause);
        tracker.set_cause_if_unset(Cause::Generated);
        let first = seen(
            &mut tracker,
            &["https://a.example/"],
            Some(Transition::Link),
        );
        assert_eq!(
            first.first().map(|(_, transition)| *transition),
            expected,
            "{cause:?}"
        );
        assert_eq!(
            seen(
                &mut tracker,
                &["https://a.example/next"],
                Some(Transition::Link)
            ),
            [("https://a.example/next".to_owned(), Transition::Link)],
            "{cause:?} is spent"
        );
    }
}

#[test]
fn a_redirect_chain_keeps_the_cause_for_its_last_page() {
    let mut tracker = VisitTracker::default();
    tracker.set_cause(Cause::Typed);
    assert_eq!(
        seen(
            &mut tracker,
            &[
                "http://a.example/",
                "about:blank",
                "https://a.example/",
                "https://www.a.example/"
            ],
            None
        ),
        [
            ("http://a.example/".to_owned(), Transition::Redirect),
            ("https://a.example/".to_owned(), Transition::Redirect),
            ("https://www.a.example/".to_owned(), Transition::Typed),
        ]
    );
}
