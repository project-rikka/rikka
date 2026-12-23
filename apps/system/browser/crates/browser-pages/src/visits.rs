use browser_store::Transition;

const RECORDED_SCHEMES: [&str; 3] = ["http", "https", "file"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    Typed,
    Generated,
    Link,
    BackForward,
    Reload,
    Restored,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Visited {
    pub url: String,
    pub transition: Transition,
}

#[derive(Debug, Default)]
pub struct VisitTracker {
    pending_cause: Option<Cause>,
}

impl Cause {
    fn transition(self) -> Option<Transition> {
        match self {
            Cause::Typed => Some(Transition::Typed),
            Cause::Generated => Some(Transition::Generated),
            Cause::Link => Some(Transition::Link),
            Cause::BackForward => Some(Transition::BackForward),
            Cause::Reload => Some(Transition::Reload),
            Cause::Restored => None,
        }
    }
}

impl VisitTracker {
    pub fn set_cause(&mut self, cause: Cause) {
        self.pending_cause = Some(cause);
    }

    pub fn set_cause_if_unset(&mut self, cause: Cause) {
        self.pending_cause.get_or_insert(cause);
    }

    pub fn visited(&mut self, chain: &[String], found: Option<Transition>) -> Vec<Visited> {
        let transition = match self.pending_cause.take() {
            Some(cause) => cause.transition(),
            None => found,
        };
        let (Some(transition), Some(last)) = (transition, chain.len().checked_sub(1)) else {
            return Vec::new();
        };
        chain
            .iter()
            .enumerate()
            .filter(|(_, url)| is_recorded_scheme(url))
            .map(|(at, url)| Visited {
                url: url.clone(),
                transition: match at == last {
                    true => transition,
                    false => Transition::Redirect,
                },
            })
            .collect()
    }
}

#[must_use]
pub fn is_recorded_scheme(url: &str) -> bool {
    url.split_once(':')
        .is_some_and(|(scheme, _)| RECORDED_SCHEMES.contains(&scheme))
}
