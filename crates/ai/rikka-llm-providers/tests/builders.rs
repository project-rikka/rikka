use rikka_llm::Error;
use rikka_llm_providers::{Anthropic, OpenRouter};

const KEY: &str = "notarealkey";

#[test]
fn invalid_header_fails_at_build() {
    for error in [
        Anthropic::new(KEY)
            .model("claude-opus-5")
            .header("a name with spaces", "value")
            .build()
            .expect_err("the name is not a header's"),
        OpenRouter::new(KEY)
            .model("anthropic/claude-opus-5")
            .header("x-note", "a value with a \n in it")
            .build()
            .expect_err("the value is not a header's"),
    ] {
        assert!(matches!(&error, Error::Rejected(what) if what == "a header is not valid"));
    }
}
