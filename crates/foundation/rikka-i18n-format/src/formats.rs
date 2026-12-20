use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, SystemTime};

use fixed_decimal::Decimal;
use icu_datetime::DateTimeFormatter;
use icu_datetime::fieldsets::enums::{
    CompositeDateTimeFieldSet, DateAndTimeFieldSet, DateFieldSet, TimeFieldSet,
};
use icu_datetime::fieldsets::{T, YMD, YMDE};
use icu_decimal::DecimalFormatter;
use icu_experimental::dimension::currency::CurrencyType;
use icu_experimental::dimension::currency::formatter::CurrencyFormatter;
use icu_experimental::dimension::percent::formatter::PercentFormatter;
use icu_experimental::duration::options::{BaseStyle, DurationFormatterOptions};
use icu_experimental::duration::{
    Duration as Span, DurationFormatter, ValidatedDurationFormatterOptions,
};
use icu_experimental::relativetime::options::Numeric;
use icu_experimental::relativetime::{RelativeTimeFormatter, RelativeTimeFormatterOptions};
use icu_list::ListFormatter;
use icu_list::options::ListFormatterOptions;
use icu_locale_core::Locale;
use rikka_i18n::DateLength;
use writeable::Writeable;

use crate::error::Error;
use crate::moment;
use crate::numbers::{Fraction, Number};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RelativeUnit {
    Second,
    Minute,
    Hour,
    Day,
    Week,
    Month,
    Quarter,
    Year,
}

impl RelativeUnit {
    const ALL: [Self; 8] = [
        Self::Second,
        Self::Minute,
        Self::Hour,
        Self::Day,
        Self::Week,
        Self::Month,
        Self::Quarter,
        Self::Year,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ListKind {
    And,
    Or,
    Unit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ByteUnits {
    Decimal,
    Binary,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DurationStyle {
    Long,
    Short,
    Narrow,
    Digital,
}

impl DurationStyle {
    const ALL: [Self; 4] = [Self::Long, Self::Short, Self::Narrow, Self::Digital];
}

const DATE_LENGTHS: [DateLength; 4] = [
    DateLength::Short,
    DateLength::Medium,
    DateLength::Long,
    DateLength::Full,
];

#[derive(Clone, Copy)]
enum Clock {
    Minutes,
    Seconds,
}

impl Clock {
    fn of(length: DateLength) -> Self {
        match length {
            DateLength::Short => Self::Minutes,
            DateLength::Medium | DateLength::Long | DateLength::Full => Self::Seconds,
        }
    }
}

const RELATIVE_STEPS: [(RelativeUnit, f64, f64); 7] = [
    (RelativeUnit::Second, 1.0, 60.0),
    (RelativeUnit::Minute, 60.0, 60.0),
    (RelativeUnit::Hour, 3_600.0, 24.0),
    (RelativeUnit::Day, 86_400.0, 7.0),
    (RelativeUnit::Week, 604_800.0, 4.0),
    (RelativeUnit::Month, 2_629_746.0, 12.0),
    (RelativeUnit::Year, 31_556_952.0, f64::INFINITY),
];

type Moment = DateTimeFormatter<CompositeDateTimeFieldSet>;

/// Every formatter of one locale, loaded together so formatting itself cannot fail.
pub struct Formats {
    tag: String,
    locale: Locale,
    decimal: DecimalFormatter,
    percent: PercentFormatter<DecimalFormatter>,
    dates: [Moment; 4],
    times: [Moment; 2],
    date_times: [[Moment; 2]; 4],
    relative: [RelativeTimeFormatter; 8],
    lists: [ListFormatter; 3],
    durations: [DurationFormatter; 4],
}

impl Formats {
    pub fn new(tag: &str) -> Result<Self, Error> {
        let locale = Locale::try_from_str(tag).map_err(|_| Error::InvalidLocale(tag.to_owned()))?;
        let data = |error: &dyn std::fmt::Display| Error::Data {
            locale: tag.to_owned(),
            reason: error.to_string(),
        };
        let moment = |fields: CompositeDateTimeFieldSet| {
            DateTimeFormatter::try_new((&locale).into(), fields).map_err(|error| data(&error))
        };
        let clocks = [Clock::Minutes, Clock::Seconds];

        Ok(Self {
            decimal: DecimalFormatter::try_new((&locale).into(), Default::default())
                .map_err(|error| data(&error))?,
            percent: PercentFormatter::try_new((&locale).into(), Default::default())
                .map_err(|error| data(&error))?,
            dates: try_map(DATE_LENGTHS, |length| moment(date_fields(length)))?,
            times: try_map(clocks, |clock| moment(time_fields(clock)))?,
            date_times: try_map(DATE_LENGTHS, |length| {
                try_map(clocks, |clock| moment(date_time_fields(length, clock)))
            })?,
            relative: try_map(RelativeUnit::ALL, |unit| {
                relative_formatter(&locale, unit).map_err(|error| data(&error))
            })?,
            lists: try_map([ListKind::And, ListKind::Or, ListKind::Unit], |kind| {
                let prefs = (&locale).into();
                let options = ListFormatterOptions::default();
                match kind {
                    ListKind::And => ListFormatter::try_new_and(prefs, options),
                    ListKind::Or => ListFormatter::try_new_or(prefs, options),
                    ListKind::Unit => ListFormatter::try_new_unit(prefs, options),
                }
                .map_err(|error| data(&error))
            })?,
            durations: try_map(DurationStyle::ALL, |style| {
                let mut options = DurationFormatterOptions::default();
                options.base = match style {
                    DurationStyle::Long => BaseStyle::Long,
                    DurationStyle::Short => BaseStyle::Short,
                    DurationStyle::Narrow => BaseStyle::Narrow,
                    DurationStyle::Digital => BaseStyle::Digital,
                };
                let options = ValidatedDurationFormatterOptions::validate(options)
                    .map_err(|error| data(&error))?;
                DurationFormatter::try_new((&locale).into(), options).map_err(|error| data(&error))
            })?,
            tag: tag.to_owned(),
            locale,
        })
    }

    /// The calling thread's formats of one locale, kept while it keeps asking for that locale.
    pub fn shared(tag: &str) -> Result<Rc<Self>, Error> {
        thread_local! {
            static LAST: RefCell<Option<Rc<Formats>>> = const { RefCell::new(None) };
        }
        if let Some(formats) = LAST.with_borrow(|last| {
            last.as_ref()
                .filter(|formats| formats.tag == tag)
                .map(Rc::clone)
        }) {
            return Ok(formats);
        }
        let formats = Rc::new(Self::new(tag)?);
        LAST.set(Some(Rc::clone(&formats)));
        Ok(formats)
    }

    pub fn tag(&self) -> &str {
        &self.tag
    }

    pub fn number(&self, value: f64, fraction: Fraction) -> String {
        let mut out = String::new();
        Number::new(value, fraction, 0).write(&mut out, |decimal, out| {
            out.push_str(&self.decimal.format(decimal).write_to_string());
        });
        out
    }

    pub fn integer(&self, value: i64) -> String {
        self.decimal
            .format(&Decimal::from(value))
            .write_to_string()
            .into_owned()
    }

    /// Formats a ratio as a percentage: 0.25 is 25 %.
    pub fn percent(&self, ratio: f64, fraction: Fraction) -> String {
        let mut out = String::new();
        Number::new(ratio, fraction, 2).write(&mut out, |decimal, out| {
            out.push_str(&self.percent.format(decimal).write_to_string());
        });
        out
    }

    pub fn currency(&self, amount: f64, code: &str) -> Result<String, Error> {
        let currency = CurrencyType::try_from_str(code)
            .map_err(|_| Error::InvalidCurrency(code.to_owned()))?;
        let formatter =
            CurrencyFormatter::try_new_symbol((&self.locale).into(), currency, Default::default())
                .map_err(|error| Error::Data {
                    locale: self.tag.clone(),
                    reason: error.to_string(),
                })?;
        let mut out = String::new();
        Number::new(amount, Fraction::STANDARD, 0).write(&mut out, |decimal, out| {
            out.push_str(&formatter.format_fixed_decimal(decimal).write_to_string());
        });
        Ok(out)
    }

    pub fn date(&self, at: SystemTime, length: DateLength) -> String {
        format_moment(&self.dates[length_index(length)], at)
    }

    pub fn time(&self, at: SystemTime, length: DateLength) -> String {
        format_moment(&self.times[Clock::of(length) as usize], at)
    }

    pub fn date_time(&self, at: SystemTime, date: DateLength, time: DateLength) -> String {
        format_moment(
            &self.date_times[length_index(date)][Clock::of(time) as usize],
            at,
        )
    }

    /// Formats `value` units from now, as in "in 3 days", "yesterday" or "now".
    pub fn relative(&self, value: i64, unit: RelativeUnit) -> String {
        self.relative[unit as usize]
            .format(Decimal::from(value))
            .write_to_string()
            .into_owned()
    }

    /// Formats `at` relative to `now` in the largest unit that keeps the value whole.
    pub fn relative_to(&self, at: SystemTime, now: SystemTime) -> String {
        let seconds = moment::seconds_between(at, now);
        let (value, unit) = RELATIVE_STEPS
            .iter()
            .find_map(|&(unit, size, limit)| {
                let value = (seconds / size).round();
                (value.abs() < limit).then_some((value, unit))
            })
            .unwrap_or((0.0, RelativeUnit::Second));
        #[expect(
            clippy::cast_possible_truncation,
            reason = "the value is a whole number of years at most, far inside i64"
        )]
        self.relative(value as i64, unit)
    }

    pub fn list<S: AsRef<str>>(&self, items: &[S], kind: ListKind) -> String {
        self.lists[kind as usize]
            .format(items.iter().map(AsRef::as_ref))
            .write_to_string()
            .into_owned()
    }

    pub fn bytes(&self, bytes: u64, units: ByteUnits) -> String {
        let (base, symbols): (f64, [&str; 7]) = match units {
            ByteUnits::Decimal => (1000.0, ["B", "kB", "MB", "GB", "TB", "PB", "EB"]),
            ByteUnits::Binary => (1024.0, ["B", "KiB", "MiB", "GiB", "TiB", "PiB", "EiB"]),
        };
        #[expect(
            clippy::cast_precision_loss,
            reason = "byte counts are shown to one decimal place"
        )]
        let mut value = bytes as f64;
        let mut symbol = 0;
        while value >= base && symbol + 1 < symbols.len() {
            value /= base;
            symbol += 1;
        }
        let number = match symbol {
            0 => self.integer(i64::try_from(bytes).unwrap_or(i64::MAX)),
            _ => self.number(value, Fraction::BYTES),
        };
        format!("{number}\u{a0}{}", symbols[symbol])
    }

    pub fn duration(&self, duration: Duration, style: DurationStyle) -> String {
        let total = duration.as_secs();
        let mut span = Span::new();
        span.hours = total / 3_600;
        span.minutes = total / 60 % 60;
        span.seconds = total % 60;
        if total == 0 && style != DurationStyle::Digital {
            span.milliseconds = u64::from(duration.subsec_millis());
        }
        self.durations[style as usize]
            .format(&span)
            .write_to_string()
            .into_owned()
    }
}

impl std::fmt::Debug for Formats {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Formats")
            .field("tag", &self.tag)
            .finish_non_exhaustive()
    }
}

fn try_map<T: Copy, U, const N: usize>(
    items: [T; N],
    mut make: impl FnMut(T) -> Result<U, Error>,
) -> Result<[U; N], Error> {
    let mut made = Vec::with_capacity(N);
    for item in items {
        made.push(make(item)?);
    }
    Ok(made
        .try_into()
        .unwrap_or_else(|_| unreachable!("one value per item")))
}

fn length_index(length: DateLength) -> usize {
    match length {
        DateLength::Short => 0,
        DateLength::Medium => 1,
        DateLength::Long => 2,
        DateLength::Full => 3,
    }
}

fn date_fields(length: DateLength) -> CompositeDateTimeFieldSet {
    CompositeDateTimeFieldSet::Date(match length {
        DateLength::Short => DateFieldSet::YMD(YMD::short()),
        DateLength::Medium => DateFieldSet::YMD(YMD::medium()),
        DateLength::Long => DateFieldSet::YMD(YMD::long()),
        DateLength::Full => DateFieldSet::YMDE(YMDE::long()),
    })
}

fn time_fields(clock: Clock) -> CompositeDateTimeFieldSet {
    CompositeDateTimeFieldSet::Time(TimeFieldSet::T(match clock {
        Clock::Minutes => T::hm(),
        Clock::Seconds => T::hms(),
    }))
}

fn date_time_fields(length: DateLength, clock: Clock) -> CompositeDateTimeFieldSet {
    let ymd = match length {
        DateLength::Short => YMD::short(),
        DateLength::Medium => YMD::medium(),
        DateLength::Long => YMD::long(),
        DateLength::Full => {
            let full = YMDE::long();
            return CompositeDateTimeFieldSet::DateTime(DateAndTimeFieldSet::YMDET(match clock {
                Clock::Minutes => full.with_time_hm(),
                Clock::Seconds => full.with_time_hms(),
            }));
        }
    };
    CompositeDateTimeFieldSet::DateTime(DateAndTimeFieldSet::YMDT(match clock {
        Clock::Minutes => ymd.with_time_hm(),
        Clock::Seconds => ymd.with_time_hms(),
    }))
}

fn relative_formatter(
    locale: &Locale,
    unit: RelativeUnit,
) -> Result<RelativeTimeFormatter, impl std::fmt::Display> {
    let prefs = locale.into();
    let options = RelativeTimeFormatterOptions::default().with_numeric(Numeric::Auto);
    match unit {
        RelativeUnit::Second => RelativeTimeFormatter::try_new_long_second(prefs, options),
        RelativeUnit::Minute => RelativeTimeFormatter::try_new_long_minute(prefs, options),
        RelativeUnit::Hour => RelativeTimeFormatter::try_new_long_hour(prefs, options),
        RelativeUnit::Day => RelativeTimeFormatter::try_new_long_day(prefs, options),
        RelativeUnit::Week => RelativeTimeFormatter::try_new_long_week(prefs, options),
        RelativeUnit::Month => RelativeTimeFormatter::try_new_long_month(prefs, options),
        RelativeUnit::Quarter => RelativeTimeFormatter::try_new_long_quarter(prefs, options),
        RelativeUnit::Year => RelativeTimeFormatter::try_new_long_year(prefs, options),
    }
}

fn format_moment(formatter: &Moment, at: SystemTime) -> String {
    match moment::local(at) {
        Some(local) => formatter.format(&local).write_to_string().into_owned(),
        None => {
            tracing::warn!(?at, "cannot format a time outside the calendar's range");
            String::new()
        }
    }
}
