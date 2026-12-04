use std::io::ErrorKind;
use std::panic::Location;
use std::path::PathBuf;

use crate::random::fnv1a;

const REPLAY: &str = "RIKKA_PROPERTY_REPLAY";
const TESTS: &str = "tests/";
const REGRESSIONS: &str = "data/regressions";
const LIBTEST_MAIN: &str = "main";

#[derive(Debug)]
pub(crate) struct Identity {
    pub(crate) test: String,
    file: &'static str,
}

impl Identity {
    pub(crate) fn new(location: &'static Location<'static>) -> Identity {
        let test = std::thread::current()
            .name()
            .filter(|name| *name != LIBTEST_MAIN)
            .map_or_else(
                || format!("{}:{}", location.file(), location.line()),
                str::to_owned,
            );
        Identity {
            test,
            file: location.file(),
        }
    }

    pub(crate) fn seed(&self) -> u64 {
        fnv1a(&[self.file, &self.test])
    }

    pub(crate) fn replay(&self) -> Option<Vec<u64>> {
        let value = match std::env::var(REPLAY) {
            Ok(value) => value,
            Err(std::env::VarError::NotPresent) => return None,
            Err(error) => panic!("{REPLAY}: {error}"),
        };
        let (test, choices) = value
            .split_once('=')
            .unwrap_or_else(|| panic!("{REPLAY} must be <test>=<choices>, got {value:?}"));
        if test != self.test {
            return None;
        }
        Some(
            decode(choices)
                .unwrap_or_else(|| panic!("{REPLAY} holds malformed choices {choices:?}")),
        )
    }

    fn crate_tests(&self) -> Option<&'static str> {
        let file = self.file;
        let at = file
            .match_indices(TESTS)
            .map(|(at, _)| at)
            .filter(|&at| at == 0 || file.as_bytes()[at - 1] == b'/')
            .last()?;
        Some(&file[..at + TESTS.len()])
    }

    pub(crate) fn regressions(&self) -> Option<PathBuf> {
        let file = format!(
            "{}.txt",
            self.test.replace("::", "__").replace(['/', ':'], "_")
        );
        self.crate_tests()
            .map(|tests| PathBuf::from(tests).join(REGRESSIONS).join(file))
    }

    pub(crate) fn stored(&self) -> Vec<Vec<u64>> {
        let Some(path) = self.regressions() else {
            return Vec::new();
        };
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => return Vec::new(),
            Err(error) => panic!("failed to read {}: {error}", path.display()),
        };
        text.lines()
            .map(str::trim)
            .enumerate()
            .filter(|(_, line)| !line.is_empty() && !line.starts_with('#'))
            .map(|(index, line)| {
                decode(line).unwrap_or_else(|| {
                    panic!(
                        "malformed choices on line {} of {}",
                        index + 1,
                        path.display()
                    )
                })
            })
            .collect()
    }

    pub(crate) fn reproduction(&self, choices: &[u64]) -> String {
        let target = std::env::var("TEST_TARGET").unwrap_or_else(|_| {
            let package = self.crate_tests().map_or("", |tests| {
                tests.trim_end_matches(TESTS).trim_end_matches('/')
            });
            format!("//{package}:main")
        });
        format!(
            "{REPLAY}={}={} bazel test {target} --test_arg={}",
            self.test,
            encode(choices),
            self.test
        )
    }
}

pub(crate) fn encode(choices: &[u64]) -> String {
    if choices.is_empty() {
        return "0".to_owned();
    }
    choices
        .iter()
        .map(|choice| format!("{choice:x}"))
        .collect::<Vec<_>>()
        .join(",")
}

fn decode(text: &str) -> Option<Vec<u64>> {
    text.trim()
        .split(',')
        .map(|choice| u64::from_str_radix(choice.trim(), 16).ok())
        .collect()
}
