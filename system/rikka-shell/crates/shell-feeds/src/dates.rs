use jiff::civil::{Date, Weekday};
use rikka_ui::{Label, tr};

use crate::days::day_key;

#[must_use]
pub fn day_month(date: Date) -> Label {
    tr!(
        "shell.desk.widget.date.day-month",
        day = date.day(),
        month = date.month(),
    )
}

#[must_use]
pub fn month(date: Date) -> Label {
    tr!("shell.desk.widget.date.month", month = date.month())
}

#[must_use]
pub fn month_of_year(date: Date) -> Label {
    tr!(
        "shell.desk.widget.date.month-year",
        month = date.month(),
        year = date.year(),
    )
}

#[must_use]
pub fn initial(day: Weekday) -> Label {
    tr!(&format!("shell.desk.widget.date.initial.{}", day_key(day)))
}

#[must_use]
pub fn time(hour: i8, minute: i8) -> String {
    format!("{hour:02}:{minute:02}")
}
