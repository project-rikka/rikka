use std::panic::{self, AssertUnwindSafe};

pub(crate) fn report(property: impl FnOnce()) -> String {
    let payload =
        panic::catch_unwind(AssertUnwindSafe(property)).expect_err("property should fail");
    match payload.downcast::<String>() {
        Ok(text) => *text,
        Err(_) => panic!("property failure is reported as text"),
    }
}

pub(crate) fn line<'r>(report: &'r str, label: &str) -> &'r str {
    report
        .lines()
        .find_map(|line| line.strip_prefix(label))
        .unwrap_or_else(|| panic!("report has no {label:?} line:\n{report}"))
}
