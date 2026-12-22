use std::time::{Duration, Instant};

use social_playback::{Contender, leading};

#[test]
fn playing_clip_leads_over_later_paused_one() {
    let start = Instant::now();
    let contender = |view: &'static str, playing: bool, at: u64| Contender {
        view,
        playing,
        resumed: start + Duration::from_secs(at),
    };

    assert_eq!(leading(Vec::<Contender<&str>>::new()), None);
    assert_eq!(
        leading([
            contender("first", true, 1),
            contender("second", true, 2),
            contender("paused", false, 3),
        ]),
        Some("second")
    );
    assert_eq!(
        leading([contender("later", false, 3), contender("earlier", false, 1)]),
        Some("later")
    );
}
