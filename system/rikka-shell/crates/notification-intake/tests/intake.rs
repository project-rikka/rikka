use std::sync::Arc;

use notification_intake::admitted;
use rikka_bus::Picture;
use rikka_notifications::{Image, Link, Notification};

#[test]
fn only_web_and_mail_links_stay() {
    let mut notification = Notification::new("Chat", "Message");
    notification.body.text = "links".to_owned();
    notification.body.links = [
        "https://example.com/",
        "file:///home/person/Downloads/run.desktop",
        "smb://other.example/share",
        "mailto:someone@example.com",
        "/usr/bin/true",
        "",
    ]
    .map(|href| Link {
        range: 0..5,
        href: href.to_owned(),
    })
    .to_vec();

    let kept = admitted(notification).body.links;

    let kept: Vec<&str> = kept.iter().map(|link| link.href.as_str()).collect();
    assert_eq!(kept, ["https://example.com/", "mailto:someone@example.com"]);
}

#[test]
fn pictures_are_kept_no_larger_than_shown() {
    for ((width, height), expected) in [
        ((2048, 1024), (256, 128)),
        ((64, 1024), (16, 256)),
        ((256, 100), (256, 100)),
    ] {
        let picture = Picture {
            width,
            height,
            pixels: Arc::from(vec![200; (width * height * 4) as usize]),
        };
        let notification = Notification::new("Player", "Song").image(Image::Pixels(picture));

        let Some(Image::Pixels(kept)) = admitted(notification).image else {
            panic!("the {width}x{height} picture was dropped");
        };

        assert_eq!((kept.width, kept.height), expected);
        assert_eq!(
            kept.pixels.len(),
            (expected.0 * expected.1 * 4) as usize,
            "{width}x{height}"
        );
    }
}
