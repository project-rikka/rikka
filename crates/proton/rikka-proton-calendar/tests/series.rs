use jiff::Timestamp;
use jiff::tz::TimeZone;
use rikka_proton_calendar::{DateValue, Event, EventStatus, InstanceSource, Series, Zones};

const ZONE: &str = "Europe/Zurich";

fn timestamp(text: &str) -> Timestamp {
    text.parse().unwrap()
}

fn zoned(text: &str) -> DateValue {
    DateValue::parse(text, Some(ZONE)).unwrap()
}

fn weekly() -> Event {
    Event::new("weekly", zoned("20240101T100000"))
        .with_end(zoned("20240101T110000"))
        .with_rule(&"FREQ=WEEKLY;COUNT=6".parse().unwrap())
        .with_exception(zoned("20240115T100000"))
        .with_summary("Standup")
}

#[test]
fn series_merge_rules_and_overrides() {
    let mut main = weekly();
    main.component_mut()
        .push(zoned("20240103T150000").to_line("RDATE"));
    let moved = Event::new("weekly", zoned("20240108T140000"))
        .with_end(zoned("20240108T143000"))
        .with_recurrence_id(zoned("20240108T100000"))
        .with_summary("Moved standup");
    let cancelled = Event::new("weekly", zoned("20240122T100000"))
        .with_recurrence_id(zoned("20240122T100000"))
        .with_status(EventStatus::Cancelled);
    let overrides = [moved, cancelled];

    let instances = Series::new(&main, &overrides)
        .between(
            timestamp("2024-01-01T00:00:00Z"),
            timestamp("2024-03-01T00:00:00Z"),
            &Zones::new(),
            &TimeZone::UTC,
        )
        .unwrap();
    let found: Vec<(String, InstanceSource)> = instances
        .iter()
        .map(|instance| (instance.local_start.to_string(), instance.source))
        .collect();

    assert_eq!(
        found,
        vec![
            ("20240101T100000".to_owned(), InstanceSource::Series),
            ("20240103T150000".to_owned(), InstanceSource::Series),
            ("20240108T140000".to_owned(), InstanceSource::Override(0)),
            ("20240129T100000".to_owned(), InstanceSource::Series),
            ("20240205T100000".to_owned(), InstanceSource::Series),
        ]
    );
    assert_eq!(instances[0].start, timestamp("2024-01-01T09:00:00Z"));
    assert_eq!(instances[0].end, timestamp("2024-01-01T10:00:00Z"));
    assert_eq!(instances[2].end, timestamp("2024-01-08T13:30:00Z"));
}
