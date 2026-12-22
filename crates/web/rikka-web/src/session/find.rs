use rikka_engine_protocol::messages::{Find as WireFind, FindResult as WireResult};

#[must_use]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Find {
    text: String,
    backward: bool,
    match_case: bool,
}

impl Find {
    pub fn text(text: impl Into<String>) -> Find {
        Find {
            text: text.into(),
            ..Find::default()
        }
    }

    pub fn backward(mut self, backward: bool) -> Find {
        self.backward = backward;
        self
    }

    pub fn match_case(mut self, match_case: bool) -> Find {
        self.match_case = match_case;
        self
    }

    pub(crate) fn wire(self, tab: i32) -> WireFind {
        WireFind {
            tab,
            text: self.text,
            backward: self.backward,
            match_case: self.match_case,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FindResult {
    pub matches: u32,
    pub active: Option<u32>,
    pub complete: bool,
}

impl From<WireResult> for FindResult {
    fn from(result: WireResult) -> FindResult {
        FindResult {
            matches: result.matches,
            active: (result.active > 0).then_some(result.active),
            complete: result.r#final,
        }
    }
}
