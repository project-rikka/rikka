use rikka_llm::{Effort, ModelInfo};
use rikka_llm_accounts::{AccountId, Endpoint, EndpointCredentials, Llm, Selection, Wire};

use crate::support::Desk;

const OPUS: (&str, &str) = ("opus", "Claude Opus");
const HAIKU: (&str, &str) = ("haiku", "Claude Haiku");
const SONNET: (&str, &str) = ("sonnet", "Claude Sonnet");

fn endpoint(llm: &mut Llm, name: &str, models: &[(&str, &str)]) -> AccountId {
    let account = llm.add_endpoint(
        name,
        Endpoint::new("https://gateway.example/v1", Wire::Messages)
            .expect("address should be accepted"),
        EndpointCredentials::default(),
    );
    for (id, named) in models {
        llm.add_model(
            account,
            ModelInfo::new(*id, *named, 200_000, 32_000)
                .with_efforts(vec![Effort::Low, Effort::High]),
        );
    }
    account
}

#[test]
fn named_models_resolve_on_the_asking_account_first() {
    let desk = Desk::fresh();
    let Some(mut llm) = desk.load() else {
        return;
    };
    let subscription = endpoint(&mut llm, "Subscription", &[OPUS]);
    let api = endpoint(&mut llm, "Api", &[OPUS, HAIKU]);
    let other = endpoint(&mut llm, "Other", &[HAIKU, SONNET]);
    llm.select_account(other);
    let roster = llm.roster();

    let cases = [
        ((subscription, "opus"), "Claude Opus", "Subscription"),
        ((subscription, "opus"), "claude-opus", "Subscription"),
        ((api, "opus"), "Claude Opus", "Api"),
        ((subscription, "opus"), "Claude Haiku", "Api"),
        ((subscription, "opus"), "Claude Sonnet", "Other"),
        ((other, "haiku"), "Claude Haiku", "Other"),
    ];
    for ((account, model), named, expected) in cases {
        let parent = roster
            .connect(Some(&Selection::new(account, model, Effort::High)))
            .expect("the parent should connect");
        let hired = parent
            .connect_named(named, None)
            .expect("the named model should be offered");
        let asked = parent.account_label();
        assert_eq!(
            hired.account_label(),
            Some(expected),
            "{named} from {asked:?}"
        );
        assert_eq!(hired.effort(), Some(Effort::High), "{named} from {asked:?}");
    }

    let unknown = AccountId::from_id("endpoint:00000000000000ff").expect("id should parse");
    let fallen_back = roster
        .connect_named("Claude Haiku", None, &[unknown])
        .expect("an unknown account falls back to the others");
    assert_eq!(fallen_back.account(), Some(api));
}
