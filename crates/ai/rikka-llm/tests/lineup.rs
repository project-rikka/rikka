use jiff::civil::{Date, date};
use rikka_llm::wire::{ListedModel, lineup};
use rikka_llm::{Effort, ModelInfo, ThinkingOff};

fn listed(id: &str, name: &str, released: Date) -> ListedModel {
    ListedModel::new(id)
        .with_name(Some(name.to_owned()))
        .with_context(Some(1_000_000))
        .with_released(Some(released))
}

fn shown(models: &[ModelInfo]) -> (Vec<&str>, Vec<&str>) {
    let (current, superseded): (Vec<&ModelInfo>, Vec<&ModelInfo>) =
        models.iter().partition(|model| !model.is_superseded());
    (
        current.into_iter().map(ModelInfo::id).collect(),
        superseded.into_iter().map(ModelInfo::id).collect(),
    )
}

#[test]
fn listing_keeps_the_newest_of_each_line_current() {
    let models = lineup(vec![
        listed("claude-opus-5", "Claude Opus 5", date(2026, 5, 1)),
        listed("claude-haiku-4-5", "Claude Haiku 4.5", date(2025, 10, 1)),
        listed("claude-opus-5-5", "Claude Opus 5.5", date(2026, 9, 22))
            .with_output(Some(128_000))
            .with_vision(Some(true))
            .with_efforts(Some(vec![Effort::High, Effort::Off, Effort::Low]))
            .with_thinking_off(Some(ThinkingOff::BetweenTools)),
        listed(
            "claude-mythos-5-2",
            "Claude Mythos 5.2 (Preview)",
            date(2026, 9, 1),
        )
        .with_deprecated(true),
        listed("claude-sonnet-5-5", "Claude Sonnet 5.5", date(2026, 9, 29)),
        ListedModel::new("claude-embedding-1").with_released(Some(date(2026, 9, 30))),
        ListedModel::new("gpt-oss-120b-medium").with_context(Some(114_000)),
    ]);

    assert_eq!(
        shown(&models),
        (
            vec![
                "claude-sonnet-5-5",
                "claude-opus-5-5",
                "gpt-oss-120b-medium"
            ],
            vec!["claude-mythos-5-2", "claude-opus-5", "claude-haiku-4-5"]
        )
    );
    let opus = &models[1];
    assert_eq!(opus.name(), "Claude Opus 5.5");
    assert_eq!((opus.context(), opus.output()), (1_000_000, 128_000));
    assert!(opus.vision());
    assert_eq!(opus.efforts(), [Effort::Off, Effort::Low, Effort::High]);
    assert_eq!(opus.thinking_off(), ThinkingOff::BetweenTools);
    let unnamed = &models[2];
    assert_eq!(
        (unnamed.name(), unnamed.context(), unnamed.output()),
        ("gpt-oss-120b-medium", 114_000, 0)
    );
    assert!(unnamed.efforts().is_empty() && !unnamed.vision());
    assert!(models.iter().all(|model| model.price().is_none()));
}
