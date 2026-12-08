#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LabelError {
    #[error("label is longer than {limit} characters")]
    TooLong { limit: usize },
    #[error("label cannot contain {0:?}")]
    Forbidden(char),
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Measure {
    Bytes,
    Utf16,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Rule {
    pub(crate) limit: usize,
    pub(crate) measure: Measure,
    pub(crate) forbidden: &'static str,
    pub(crate) ascii_upper: bool,
}

pub(crate) const FAT_FORBIDDEN: &str = "\"*+,./:;<=>?[\\]|";
pub(crate) const WINDOWS_FORBIDDEN: &str = "\"*/:<>?\\|";

impl Rule {
    pub(crate) fn normalize(self, label: &str) -> Result<String, LabelError> {
        let label = label.trim();
        if let Some(bad) = label.chars().find(|c| self.refuses(*c)) {
            return Err(LabelError::Forbidden(bad));
        }
        let normalized = if self.ascii_upper {
            label.to_ascii_uppercase()
        } else {
            label.to_owned()
        };
        if self.length(&normalized) > self.limit {
            return Err(LabelError::TooLong { limit: self.limit });
        }
        Ok(normalized)
    }

    pub(crate) fn fit(self, label: &str) -> String {
        let mut fitted = String::new();
        for c in label.trim().chars() {
            let c = if self.refuses(c) { '_' } else { c };
            let c = if self.ascii_upper {
                c.to_ascii_uppercase()
            } else {
                c
            };
            fitted.push(c);
            if self.length(&fitted) > self.limit {
                fitted.pop();
                break;
            }
        }
        fitted.trim_end().to_owned()
    }

    fn refuses(self, c: char) -> bool {
        c.is_control() || self.forbidden.contains(c) || (self.ascii_upper && !c.is_ascii())
    }

    fn length(self, label: &str) -> usize {
        match self.measure {
            Measure::Bytes => label.len(),
            Measure::Utf16 => label.encode_utf16().count(),
        }
    }
}
