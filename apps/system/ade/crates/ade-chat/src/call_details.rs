use std::borrow::Cow;

use ade_thread::{Call, OutputLog, SideEffect};
use ade_tools::ToolAction;

use crate::call_summary::CallSummary;
use crate::card::{CARD_INSET, card};
use crate::mono::{CODE_FONT_SIZE, LINE_HEIGHT_FACTOR};
use crate::prelude::*;
use crate::printed::PrintedDocuments;
use crate::shown;
use rikka_widgets::column;

const MAX_INPUT_HEIGHT: f32 = 200.0;
const MAX_OUTPUT_HEIGHT: f32 = 300.0;
const MAX_LOG_BYTES: usize = 2 * 1024 * 1024;

pub(crate) fn has_any(call: &Call, summary: &CallSummary<'_>) -> bool {
    has_input(call, &summary.action) || inline_output(call).is_some() || has_pictures(call, summary)
}

pub(crate) fn view(
    call: &Call,
    summary: &CallSummary<'_>,
    documents: &PrintedDocuments,
) -> impl View {
    let input = has_input(call, &summary.action).then(|| input(call, &summary.action));
    let log = output_log(call).map(|log| fetch_log(call.id(), log));
    let output = log
        .as_ref()
        .and_then(fetched_text)
        .or_else(|| inline_output(call));
    let is_split = input.is_some() && output.is_some();

    column! {
        if input.is_some() || output.is_some() {
            card(
                column! {
                    if let Some(input) = input {
                        printed(
                            &documents.document(&format!("{}/input", call.id()), &input),
                            MAX_INPUT_HEIGHT,
                            palette().text,
                        );
                    }
                    if is_split {
                        rule();
                    }
                    if let Some(output) = output {
                        printed(
                            &documents.document(call.id(), output),
                            MAX_OUTPUT_HEIGHT,
                            palette().text_muted,
                        );
                    }
                },
                Inset::NONE,
                palette().outline,
            )
            .clip_content();
        }
        if has_pictures(call, summary) {
            shown::view(call.displayed());
        }
    }
    .gap(Space::SNUG)
    .fill_width()
}

fn has_input(call: &Call, action: &ToolAction<'_>) -> bool {
    match command(action) {
        Some(command) => !command.trim().is_empty(),
        None => call
            .input()
            .as_object()
            .is_some_and(|fields| !fields.is_empty()),
    }
}

fn input<'a>(call: &Call, action: &ToolAction<'a>) -> Cow<'a, str> {
    match command(action) {
        Some(command) => Cow::Borrowed(command.trim_end()),
        None => Cow::Owned(format!("{:#}", call.input())),
    }
}

fn command<'a>(action: &ToolAction<'a>) -> Option<&'a str> {
    match action {
        ToolAction::Command { command } | ToolAction::Inspect { command, .. } => Some(command),
        _ => None,
    }
}

fn has_pictures(call: &Call, summary: &CallSummary<'_>) -> bool {
    summary.pictures && !call.is_failed() && !call.displayed().is_empty()
}

fn inline_output(call: &Call) -> Option<&str> {
    call.output()
        .map(str::trim_end)
        .filter(|output| !output.is_empty())
}

fn output_log(call: &Call) -> Option<&OutputLog> {
    call.detail().and_then(SideEffect::output_log)
}

fn fetch_log(call: &str, log: &OutputLog) -> Fetch<String> {
    let reader = log.clone();
    fetch_blocking((call, log.at.as_str()), move || reader.read(MAX_LOG_BYTES))
}

fn fetched_text(fetch: &Fetch<String>) -> Option<&str> {
    match fetch {
        Fetch::Ready(output) => Some(output),
        Fetch::Failed(error) => Some(error),
        Fetch::Loading => None,
    }
}

fn printed(document: &TextDocument, tallest: f32, color: Color) -> impl View {
    container(
        text_editor(document)
            .read_only(true)
            .gutter(false)
            .fits_text(0.0..=tallest)
            .font_size(CODE_FONT_SIZE)
            .line_height((CODE_FONT_SIZE * LINE_HEIGHT_FACTOR).round())
            .family(Family::parse(font::JETBRAINS_MONO))
            .color(color)
            .fill_width(),
    )
    .padding(Inset::xy(CARD_INSET, 8.0))
    .fill_width()
}
