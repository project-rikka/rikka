use std::time::Duration;

use rikka_mpris::{Command, Status};
use social_playback::{Clip, NowPlaying, Order, Track};

fn seconds(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

fn video() -> Clip {
    Clip {
        track: Track {
            id: "youtube:1".into(),
            title: "Video".into(),
            length: Some(seconds(100)),
            ..Track::default()
        },
        playing: true,
        ready: true,
        position: seconds(40),
        volume: 0.5,
        next: true,
        previous: false,
    }
}

fn paused() -> Clip {
    Clip {
        playing: false,
        ..video()
    }
}

fn live() -> Clip {
    Clip {
        track: Track {
            length: None,
            ..video().track
        },
        next: false,
        ..video()
    }
}

fn starting() -> Clip {
    Clip {
        ready: false,
        ..video()
    }
}

fn skip(forward: bool, by: u64) -> Command {
    Command::SeekBy {
        forward,
        by: seconds(by),
    }
}

#[test]
fn commands_become_orders_that_change_something() {
    let last = Clip {
        next: false,
        ..video()
    };
    let cases = [
        (video(), Command::Play, None),
        (video(), Command::Pause, Some(Order::Toggle)),
        (paused(), Command::Play, Some(Order::Toggle)),
        (paused(), Command::Pause, None),
        (paused(), Command::PlayPause, Some(Order::Toggle)),
        (video(), Command::Stop, Some(Order::Stop)),
        (live(), Command::Stop, Some(Order::Stop)),
        (video(), skip(true, 10), Some(Order::SeekTo(seconds(50)))),
        (video(), skip(false, 60), Some(Order::SeekTo(seconds(0)))),
        (video(), skip(true, 90), Some(Order::Next)),
        (last, skip(true, 90), Some(Order::SeekTo(seconds(100)))),
        (live(), skip(true, 10), None),
        (live(), Command::SeekTo(seconds(5)), None),
        (starting(), Command::PlayPause, None),
        (starting(), Command::Stop, None),
        (starting(), Command::SeekTo(seconds(5)), None),
        (starting(), Command::Next, Some(Order::Next)),
        (video(), Command::Volume(1.5), Some(Order::SetVolume(1.0))),
    ];
    for (clip, command, expected) in cases {
        assert_eq!(
            NowPlaying::from(clip.clone()).order(&command),
            expected,
            "{command:?} on {clip:?}"
        );
    }
}

#[test]
fn only_stepping_works_before_the_title_is_known() {
    assert_eq!(
        NowPlaying::Arriving.order(&Command::Next),
        Some(Order::Next)
    );
    assert_eq!(NowPlaying::Arriving.order(&Command::PlayPause), None);
    assert_eq!(NowPlaying::Nothing.order(&Command::Next), None);
}

#[test]
fn playback_offers_only_what_the_clip_can_do() {
    let playback = video().playback();
    assert_eq!(playback.status, Status::Playing);
    assert!(playback.abilities.seek && playback.abilities.next && !playback.abilities.previous);

    let playback = live().playback();
    assert!(playback.abilities.pause && !playback.abilities.seek);

    let playback = starting().playback();
    assert_eq!(playback.status, Status::Playing);
    assert!(!playback.abilities.pause && !playback.abilities.seek);
}
