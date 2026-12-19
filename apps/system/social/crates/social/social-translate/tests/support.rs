use std::sync::Mutex;

use rikka_languages::Language;
use rikka_translate::{
    Adapter, Call, Dialect, Error, Http, Limits, Result, Service, Translated, Translating,
};

static SERVICE: Service = Service {
    id: "fake",
    label: "Fake",
    dialect: Dialect::new("i").keep("translate=\"no\""),
    targets: &["en", "fr", "ja"],
    aliases: &[],
    limits: Limits::new(100, 5_000),
};

pub(crate) enum Answer {
    Words,
    RateLimited,
    RefusesAny(&'static str),
}

pub(crate) struct Fake {
    answer: Answer,
    calls: Mutex<Vec<Vec<String>>>,
}

impl Fake {
    pub(crate) fn leaked(answer: Answer) -> &'static Fake {
        Box::leak(Box::new(Fake {
            answer,
            calls: Mutex::new(Vec::new()),
        }))
    }

    pub(crate) fn calls(&self) -> Vec<Vec<String>> {
        self.calls.lock().expect("call log lock").clone()
    }
}

impl Adapter for Fake {
    fn service(&self) -> &'static Service {
        &SERVICE
    }

    fn translate<'a>(&'a self, _: &'a Http, call: Call<'a>) -> Translating<'a> {
        let strings: Vec<String> = call
            .strings
            .iter()
            .map(|string| (*string).to_owned())
            .collect();
        self.calls
            .lock()
            .expect("call log lock")
            .push(strings.clone());
        let answer: Result<Vec<Translated>> = match self.answer {
            Answer::RefusesAny(word) if strings.iter().any(|string| string.contains(word)) => {
                Err(Error::MalformedResponse)
            }
            Answer::Words | Answer::RefusesAny(_) => Ok(strings
                .iter()
                .map(|string| Translated {
                    text: string.replace("hello", "bonjour").replace("world", "monde"),
                    detected: Some("en".to_owned()),
                })
                .collect()),
            Answer::RateLimited => Err(Error::RateLimited),
        };
        Box::pin(std::future::ready(answer))
    }
}

pub(crate) fn french() -> Language {
    Language::lookup("fr").expect("French")
}
