use std::time::Duration;

use ade_turns::{REST, Touch, Turns};
use rikka_types::PointerButton;
use tokio::time::{Instant, sleep, timeout};

fn alone(test: impl Future<Output = ()>) {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime starts")
        .block_on(test);
}

#[test]
fn the_agent_waits_for_the_persons_hands_to_rest() {
    alone(async {
        let turns = Turns::default();
        timeout(Duration::from_millis(100), turns.rested())
            .await
            .expect("nobody else uses the screen");

        let began = Instant::now();
        turns.person(Touch::Used);
        turns.rested().await;
        assert!(began.elapsed() >= REST);
        assert!(turns.take_untold());
        assert!(!turns.take_untold());
    });
}

#[test]
fn a_held_button_keeps_the_turn() {
    alone(async {
        let turns = Turns::default();
        turns.person(Touch::Pressed(PointerButton::Primary));
        let longer = REST + Duration::from_millis(300);
        assert!(timeout(longer, turns.rested()).await.is_err());
        let _agent = turns.at_work();
        assert!(!turns.is_agents(), "a drag in progress stays the person's");

        let letting_go = turns.clone();
        let (began, ()) = tokio::join!(
            async {
                sleep(Duration::from_millis(50)).await;
                letting_go.person(Touch::Released(PointerButton::Primary));
                Instant::now()
            },
            turns.rested()
        );
        assert!(began.elapsed() >= REST - Duration::from_millis(20));
    });
}
