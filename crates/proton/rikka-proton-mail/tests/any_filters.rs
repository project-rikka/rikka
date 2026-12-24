use rikka_proton_mail::{Comparator, Condition, ConditionKind, SimpleFilter};
use rikka_test_property::{Source, check};

const AWKWARD: [&str; 10] = [
    "*",
    "?",
    "\\",
    "\\*",
    "\"",
    "a*",
    "*a",
    "\r\n.\r\n",
    "${1}",
    "}",
];

fn text(source: &mut Source) -> String {
    match source.bool() {
        true => source.string(1..=10),
        false => source.pick(&AWKWARD).to_owned(),
    }
}

fn condition(source: &mut Source) -> Condition {
    let kind = source.pick(&[
        ConditionKind::Subject,
        ConditionKind::Sender,
        ConditionKind::Recipient,
        ConditionKind::Attachments,
    ]);
    let comparator = source.pick(&[
        Comparator::Contains,
        Comparator::Is,
        Comparator::Matches,
        Comparator::Starts,
        Comparator::Ends,
    ]);
    let condition = match kind {
        ConditionKind::Attachments => Condition::has_attachments(),
        kind => Condition::new(kind, comparator, source.vec(1..=3, text)),
    };
    match source.bool() {
        true => condition.negated(),
        false => condition,
    }
}

fn filter(source: &mut Source) -> SimpleFilter {
    let mut filter = match source.bool() {
        true => SimpleFilter::all(),
        false => SimpleFilter::any(),
    };
    for condition in source.vec(1..=3, condition) {
        filter = filter.when(condition);
    }
    for folder in source.vec(0..=2, text) {
        filter = filter.file_into(folder);
    }
    if source.bool() {
        filter = filter.mark_read();
    }
    if source.bool() {
        filter = filter.mark_starred();
    }
    if source.bool() {
        filter = filter.auto_reply(text(source));
    }
    filter
}

#[test]
fn any_filter_keeps_its_meaning_once_written() {
    check(filter, |filter| {
        let script = filter.to_sieve();
        let read = SimpleFilter::from_sieve(&script).expect("a written filter reads");
        assert_eq!(read.to_sieve(), script);
        assert_eq!(read.actions(), filter.actions());
        assert_eq!(read.operator(), filter.operator());
    });
}
