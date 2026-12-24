use reqwest::redirect::Policy;

use crate::reach::Reach;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Redirect {
    None,
    Limited(usize),
}

impl Redirect {
    pub(crate) fn policy(self, reach: Reach) -> Policy {
        match (self, reach) {
            (Redirect::None, _) => Policy::none(),
            (Redirect::Limited(limit), Reach::Anywhere) => Policy::limited(limit),
            (Redirect::Limited(limit), Reach::Public) => {
                let limited = Policy::limited(limit);
                Policy::custom(move |attempt| match reach.admits(attempt.url()) {
                    Ok(()) => limited.redirect(attempt),
                    Err(private) => attempt.error(private),
                })
            }
        }
    }
}

impl Default for Redirect {
    fn default() -> Redirect {
        Redirect::Limited(10)
    }
}
