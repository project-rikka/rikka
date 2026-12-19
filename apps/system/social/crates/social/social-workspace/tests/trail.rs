use social_kit::ViewId;
use social_workspace::{Held, MOST_RESTING, MOST_STOPS, Pick, Shown, Trail};

fn service(service: &'static str) -> (Shown, ViewId) {
    let view = ViewId::next();
    (Shown::Service { service, view }, view)
}

fn pick(id: &str) -> Pick {
    Pick {
        service: "discord",
        account: "me".to_owned(),
        id: id.to_owned(),
        view: ViewId::next(),
    }
}

#[test]
fn switching_back_raises_the_kept_view() {
    let (discord, discord_view) = service("discord");
    let (youtube, _) = service("youtube");
    let mut trail = Trail::new(Shown::Start);
    assert_eq!(trail.show(discord.clone()), Some(Vec::new()));
    assert_eq!(trail.show(youtube.clone()), Some(Vec::new()));
    assert_eq!(trail.find("discord", |_| true), Some(discord_view));
    assert_eq!(trail.show(discord.clone()), Some(Vec::new()));
    assert_eq!(trail.shown(), &discord);
    assert_eq!(trail.held().count(), 2);
    assert_eq!(trail.back(), Some(Vec::new()));
    assert_eq!(trail.shown(), &youtube);
    assert_eq!(trail.back(), Some(Vec::new()));
    assert_eq!(trail.shown(), &Shown::Start);
    assert_eq!(trail.back(), None);
}

#[test]
fn going_back_sets_the_view_aside_for_later() {
    let (discord, discord_view) = service("discord");
    let mut trail = Trail::new(Shown::Start);
    trail.show(discord.clone());
    assert_eq!(trail.back(), Some(Vec::new()));
    assert_eq!(trail.find("discord", |_| true), Some(discord_view));
    assert_eq!(
        trail.held().collect::<Vec<_>>(),
        [Held {
            service: "discord",
            view: discord_view
        }]
    );
    trail.show(discord.clone());
    assert_eq!(trail.shown(), &discord);
    assert_eq!(trail.held().count(), 1);
}

#[test]
fn find_prefers_the_latest_fitting_view() {
    let (first, first_view) = service("x");
    let (second, second_view) = service("x");
    let mut trail = Trail::new(first);
    trail.show(second);
    assert_eq!(trail.find("x", |_| true), Some(second_view));
    assert_eq!(trail.find("x", |view| view == first_view), Some(first_view));
    assert_eq!(trail.find("youtube", |_| true), None);
}

#[test]
fn the_inbox_keeps_its_pick() {
    let (discord, _) = service("discord");
    let mut trail = Trail::new(Shown::Inbox(None));
    let chosen = pick("1");
    assert_eq!(trail.pick(chosen.clone()), None);
    trail.show(discord);
    assert_eq!(trail.show(Shown::Inbox(None)), Some(Vec::new()));
    assert_eq!(trail.shown(), &Shown::Inbox(Some(chosen.clone())));
    assert_eq!(trail.show(Shown::Inbox(None)), None);
    let next = pick("2");
    assert_eq!(trail.pick(next.clone()), Some(chosen.held()));
    trail.show(Shown::Alerts);
    assert_eq!(trail.back(), Some(Vec::new()));
    assert_eq!(trail.back(), Some(vec![next.held()]));
}

#[test]
fn picking_outside_the_inbox_releases_the_pick() {
    let mut trail = Trail::new(Shown::Alerts);
    let stray = pick("1");
    assert_eq!(trail.pick(stray.clone()), Some(stray.held()));
    assert_eq!(trail.shown(), &Shown::Alerts);
}

#[test]
fn the_oldest_views_close_beyond_the_limits() {
    let views: Vec<(Shown, ViewId)> = (0..MOST_STOPS + MOST_RESTING + 1)
        .map(|_| service("x"))
        .collect();
    let mut trail = Trail::new(Shown::Start);
    let mut closed = Vec::new();
    for (shown, _) in &views {
        closed.extend(trail.show(shown.clone()).unwrap_or_default());
    }
    assert_eq!(
        closed,
        views[..1]
            .iter()
            .map(|(_, view)| Held {
                service: "x",
                view: *view
            })
            .collect::<Vec<_>>()
    );
    assert_eq!(trail.held().count(), MOST_STOPS + MOST_RESTING);
    assert_eq!(trail.find("x", |view| view == views[0].1), None);
    assert_eq!(trail.find("x", |view| view == views[1].1), Some(views[1].1));
}
