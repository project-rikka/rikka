use jiff::Timestamp;
use rikka_proton_calendar::{
    Alarm, AlarmAction, Attendee, DateValue, Duration, Error, Event, Method, Organizer,
    ParticipationStatus, Trigger, reply_calendar, request_calendar,
};

const PROD_ID: &str = "-//Proton AG//test 1.0//EN";

fn timestamp(text: &str) -> Timestamp {
    text.parse().unwrap()
}

fn organized() -> Event {
    let start = DateValue::parse("20240610T090000", Some("Europe/Paris")).unwrap();
    Event::new("meeting@proton.me", start.clone())
        .with_end(DateValue::parse("20240610T100000", Some("Europe/Paris")).unwrap())
        .with_rule(&"FREQ=WEEKLY;COUNT=3".parse().unwrap())
        .with_summary("Planning")
        .with_description("Private notes")
        .with_sequence(1)
        .with_stamp(timestamp("2024-06-01T08:00:00Z"))
        .with_organizer(Organizer::new("boss@proton.me").with_name("Boss"))
        .with_attendee(Attendee::new("ann@example.com").with_token("token-ann"))
        .with_attendee(Attendee::new("bob@example.com"))
        .with_alarm(Alarm::new(
            AlarmAction::Display,
            Trigger::before_start(Duration::minutes(10)),
        ))
}

#[test]
fn requests_strip_personal_data() {
    let mut event = organized();
    event.set_color(Some("#ABCDEF"));
    let sent = timestamp("2024-06-02T12:00:00Z");
    let calendar = request_calendar(&event, PROD_ID, Vec::new(), sent);

    assert_eq!(calendar.method(), Some(Method::Request));
    assert_eq!(calendar.prod_id().as_deref(), Some(PROD_ID));
    let invite = &calendar.events().unwrap()[0];
    assert!(invite.alarms().unwrap().is_empty());
    assert!(invite.color().is_none());
    assert_eq!(invite.stamp().unwrap(), Some(DateValue::utc(sent)));
    assert_eq!(invite.attendees().len(), 2);
    assert_eq!(invite.description().as_deref(), Some("Private notes"));

    let untitled = Event::new("x", DateValue::utc(sent)).with_end(DateValue::utc(sent));
    let request = request_calendar(&untitled, PROD_ID, Vec::new(), sent);
    let untitled = &request.events().unwrap()[0];
    assert_eq!(untitled.summary().as_deref(), Some(""));
    assert!(untitled.end().unwrap().is_none());
}

#[test]
fn replies_carry_only_replying_attendee() {
    let sent = timestamp("2024-06-03T07:00:00Z");
    let calendar = reply_calendar(
        &organized(),
        "ANN@example.com",
        ParticipationStatus::Accepted,
        PROD_ID,
        Vec::new(),
        sent,
    )
    .unwrap();

    assert_eq!(calendar.method(), Some(Method::Reply));
    let reply = &calendar.events().unwrap()[0];
    let attendees = reply.attendees();
    assert_eq!(attendees.len(), 1);
    assert_eq!(attendees[0].email(), "ann@example.com");
    assert_eq!(attendees[0].status(), ParticipationStatus::Accepted);
    assert!(attendees[0].name().is_none());
    assert!(attendees[0].token().is_none());
    assert_eq!(reply.sequence(), 1);
    assert_eq!(reply.uid().as_deref(), Some("meeting@proton.me"));
    assert_eq!(
        reply
            .organizer()
            .map(|organizer| organizer.email())
            .as_deref(),
        Some("boss@proton.me")
    );
    assert!(reply.description().is_none());
    assert!(reply.rule().unwrap().is_some());

    let single = organized()
        .with_recurrence_id(DateValue::parse("20240617T090000", Some("Europe/Paris")).unwrap());
    let single_reply = reply_calendar(
        &single,
        "ann@example.com",
        ParticipationStatus::Declined,
        PROD_ID,
        Vec::new(),
        sent,
    )
    .unwrap();
    assert!(single_reply.events().unwrap()[0].rule().unwrap().is_none());

    assert!(matches!(
        reply_calendar(
            &organized(),
            "eve@example.com",
            ParticipationStatus::Accepted,
            PROD_ID,
            Vec::new(),
            sent
        ),
        Err(Error::NotInvited(_))
    ));
}
