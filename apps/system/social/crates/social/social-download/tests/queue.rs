use social_download::{Queue, Status, report_steps};

#[test]
fn cancelled_while_preparing_never_starts_saving() {
    let mut queue = Queue::default();
    let (id, _) = queue.begin("clip");
    queue.cancel(id);
    assert!(queue.start_saving(id).is_none());
    assert_eq!(
        queue.get(id).map(|entry| &entry.status),
        Some(&Status::Cancelled)
    );
}

#[test]
fn progress_applies_only_while_saving() {
    let mut queue = Queue::default();
    let (id, _) = queue.begin("clip");
    queue.advance(id, 0.5);
    assert_eq!(
        queue.get(id).map(|entry| &entry.status),
        Some(&Status::Preparing)
    );
    assert_eq!(queue.start_saving(id), Some(&"clip"));
    queue.advance(id, 0.5);
    assert_eq!(
        queue.get(id).map(|entry| &entry.status),
        Some(&Status::Saving(0.5))
    );
    queue.cancel(id);
    queue.advance(id, 0.9);
    assert_eq!(
        queue.get(id).map(|entry| &entry.status),
        Some(&Status::Cancelled)
    );
}

#[test]
fn forget_keeps_active_downloads_and_newest_comes_first() {
    let mut queue = Queue::default();
    let (first, _) = queue.begin("first");
    let (second, _) = queue.begin("second");
    assert_eq!(queue.entries()[0].id, second);
    assert_eq!(queue.active(), 2);
    queue.forget(first);
    assert_eq!(queue.entries().len(), 2);
    queue.fail(first, "offline".to_owned());
    queue.forget(first);
    assert_eq!(queue.entries().len(), 1);
    assert_eq!(queue.active(), 1);
}

#[test]
fn progress_is_reported_in_visible_steps() {
    let mut seen = Vec::new();
    {
        let mut report = report_steps(|fraction| seen.push(fraction));
        for fraction in [0.001, 0.003, 0.006, 0.008, 0.02] {
            report(fraction);
        }
    }
    assert_eq!(seen, [0.006, 0.02]);
}
