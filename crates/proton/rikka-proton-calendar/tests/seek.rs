use jiff::tz::TimeZone;
use rikka_proton_calendar::{DateValue, Event, Series, Zones};

const ZONE: &str = "America/New_York";

#[test]
fn seek_matches_iteration() {
    let cases = [
        ("19900102T093000", "FREQ=WEEKLY;INTERVAL=3;BYDAY=TU,FR"),
        (
            "19850131T080000",
            "FREQ=MONTHLY;BYMONTHDAY=-1,15;BYHOUR=8,20",
        ),
        ("19960229T120000", "FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=29"),
        ("19971225T000000", "FREQ=DAILY;INTERVAL=11"),
        ("20000105T060000", "FREQ=HOURLY;INTERVAL=13;BYDAY=MO,WE"),
        (
            "19900101T000000",
            "FREQ=YEARLY;BYWEEKNO=1,-1;BYDAY=MO;UNTIL=20400101T000000Z",
        ),
    ];
    let from: jiff::Timestamp = "2023-12-20T00:00:00Z".parse().unwrap();
    let to: jiff::Timestamp = "2024-03-05T00:00:00Z".parse().unwrap();

    for (start, rule) in cases {
        let start = DateValue::parse(start, Some(ZONE)).unwrap();
        let event = Event::new("seek", start).with_rule(&rule.parse().unwrap());
        let series = Series::single(&event);
        let windowed = series
            .between(from, to, &Zones::new(), &TimeZone::UTC)
            .unwrap();
        let walked: Vec<_> = series
            .first(40_000, &Zones::new(), &TimeZone::UTC)
            .unwrap()
            .into_iter()
            .filter(|instance| instance.overlaps(from, to))
            .collect();
        assert!(!walked.is_empty(), "{rule}");
        assert_eq!(windowed, walked, "{rule}");
    }
}
