use ade_outline::Detail;
use ade_thread::{Call, SideEffect};
use ade_tools::ToolAction;
use rikka_llm::Value;

use crate::call_details;
use crate::call_summary::{CallSummary, SummarizeCall};
use crate::chat::Chat;
use crate::elapsed::elapsed;
use crate::expanded::Expanded;
use crate::mono::{CODE_FONT_SIZE, mono};
use crate::prelude::*;
use crate::printed::PrintedDocuments;
use crate::tally::Tally;
use crate::transcript::Transcript;
use crate::{diff, question_answers};
use rikka_widgets::{column, row};

const GLYPH: f32 = 15.0;
const CHEVRON: f32 = 16.0;
const PITCH: f32 = 1.4;
const RISE: f32 = 8.0;
const LINE_INSET: f32 = 6.0;
const NEST: f32 = GLYPH + LINE_INSET;
const RUNNING: &str = "chat-running-call";
const STATUS: &str = "chat-status";

const GLANCE_HEIGHT: f32 = 240.0;
const FULL_HEIGHT: f32 = 420.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CallState {
    Settled,
    Arriving,
}

pub(crate) struct CallContext<'a> {
    pub(crate) summarizer: &'a dyn SummarizeCall,
    pub(crate) expanded: &'a Expanded,
    pub(crate) documents: &'a PrintedDocuments,
    pub(crate) state: CallState,
}

impl CallContext<'_> {
    fn arrives(&self, element: Element) -> Element {
        match self.state {
            CallState::Settled => element,
            CallState::Arriving => element.transition(fade() + offset(0.0, RISE)),
        }
    }

    fn tallest_change(&self) -> f32 {
        match self.expanded.detail() {
            Detail::Grouped => GLANCE_HEIGHT,
            Detail::Every => FULL_HEIGHT,
        }
    }
}

pub(crate) fn view<C: Chat>(call: &Call, context: &CallContext<'_>) -> Element {
    let summary = context.summarizer.summarize(call);
    let body = match context.summarizer.stands_alone(call.tool()) {
        true => body::<C>(call, &summary, context),
        false => None,
    };
    let content = match body {
        Some(body) => column! {
            line(mark(call, &summary, context.state), &summary, None, None);
            container(body).padding(nested()).fill_width();
        }
        .gap(Space::TIGHT)
        .fill_width()
        .build(),
        None => {
            let id = call.id().to_owned();
            folding(call, &summary, context, move |transcript| {
                transcript.toggle_call(id.clone());
            })
        }
    };
    context.arrives(content.keyed(call.id()))
}

pub(crate) fn run(first: &str, calls: &[&Call], context: &CallContext<'_>) -> Element {
    let content = match calls {
        [only] => {
            let id = only.id().to_owned();
            folding(
                only,
                &context.summarizer.summarize(only),
                context,
                move |transcript| transcript.toggle_only_call(id.clone()),
            )
        }
        _ => group(calls, context),
    };
    context.arrives(content.keyed(first))
}

pub(crate) fn running(call: &Call, others: usize, summarizer: &dyn SummarizeCall) -> Element {
    let summary = summarizer.summarize(call);
    let others = (others > 0).then(|| {
        text(tr!("chat.calls.others", count = others as i64))
            .caption()
            .muted()
            .no_wrap()
    });
    let trailing = row! {
        if let Some(others) = others {
            others;
        }
        if let Some(since) = call.running_since() {
            elapsed(since);
        }
    }
    .gap(Space::SNUG)
    .align_items(Align::Center);
    let spinner = spinner().extent(Length::px(GLYPH)).any();
    motion::swap(
        (RUNNING, call.id()),
        line(
            spinner,
            &summary,
            summary.gist.clone(),
            Some(trailing.any()),
        ),
    )
}

pub(crate) fn status(label: Label) -> Element {
    motion::swap(
        (STATUS, label.to_string()),
        pressable(
            row! {
                spinner().extent(Length::px(GLYPH));
                text(label).label().muted().no_wrap();
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width(),
        ),
    )
}

fn group(calls: &[&Call], context: &CallContext<'_>) -> Element {
    let summaries: Vec<CallSummary<'_>> = calls
        .iter()
        .map(|call| context.summarizer.summarize(call))
        .collect();
    let mut tally = Tally::default();
    for (call, summary) in calls.iter().zip(&summaries) {
        tally.add(&summary.kind, call.is_failed());
    }
    let open = context
        .expanded
        .holds_run(calls.iter().map(|call| call.id()));
    let ids: Vec<String> = calls.iter().map(|call| call.id().to_owned()).collect();
    let heading = pressable(
        row! {
            glyph(MaterialSymbol::CONSTRUCTION, palette().text_muted);
            text(tally.summary())
                .label()
                .muted()
                .no_wrap()
                .odometer(Counting::Up);
            if let Some(failures) = tally.failures() {
                text(failures).label().danger().no_wrap().odometer(Counting::Up);
            }
            expand_chevron(open, CHEVRON, palette().text_muted);
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width(),
    )
    .on_press(move |transcript: &mut Transcript| transcript.toggle_run(&ids))
    .focusless();

    let members = open.then(|| {
        container(
            column_of(calls.iter().zip(&summaries).map(|(call, summary)| {
                let id = call.id().to_owned();
                let member = folding(call, summary, context, move |transcript| {
                    transcript.toggle_call(id.clone());
                });
                context.arrives(member.keyed(call.id()))
            }))
            .fill_width(),
        )
        .padding(nested())
        .fill_width()
    });

    column! {
        heading;
        collapsible(members).reveals_on_open().fill_width();
    }
    .fill_width()
    .build()
}

fn folding(
    call: &Call,
    summary: &CallSummary<'_>,
    context: &CallContext<'_>,
    toggle: impl Fn(&mut Transcript) + 'static,
) -> Element {
    let has_details = call_details::has_any(call, summary);
    let open = has_details && context.expanded.holds(call.id());
    let chevron = has_details.then(|| expand_chevron(open, CHEVRON, palette().text_muted));
    let heading = line(
        mark(call, summary, context.state),
        summary,
        summary.gist.clone(),
        chevron,
    );
    let heading = match has_details {
        true => heading.on_press(toggle).focusless(),
        false => heading,
    };
    let details = open.then(|| {
        container(call_details::view(call, summary, context.documents))
            .padding(nested())
            .fill_width()
    });

    column! {
        heading;
        collapsible(details)
            .lead(Space::TIGHT)
            .reveals_on_open()
            .fill_width();
    }
    .fill_width()
    .build()
}

fn body<C: Chat>(
    call: &Call,
    summary: &CallSummary<'_>,
    context: &CallContext<'_>,
) -> Option<Element> {
    if call.is_failed() {
        return None;
    }
    let tallest = context.tallest_change();
    match &summary.action {
        ToolAction::Write { path, content } => {
            Some(diff::arriving::<C>(path, content, tallest).any())
        }
        ToolAction::Edit { path } => {
            let change = call.detail().and_then(SideEffect::file_change);
            Some(match change {
                Some(change) => diff::changed::<C>(change, tallest).any(),
                None => diff::replacing::<C>(path, &proposed(call.input()), tallest).any(),
            })
        }
        ToolAction::Ask { questions } => {
            Some(question_answers::view(questions, call.output()).any())
        }
        _ => None,
    }
}

fn proposed(input: &Value) -> Vec<(String, &str)> {
    input
        .get("edits")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|edit| {
            let text = |field: &str| edit.get(field).and_then(Value::as_str);
            let old = match (text("old_string")?, text("old_string_end")) {
                (head, Some(end)) => format!("{head}\n…\n{end}"),
                (head, None) => head.to_owned(),
            };
            Some((old, text("new_string").unwrap_or_default()))
        })
        .collect()
}

fn line(
    mark: Element,
    summary: &CallSummary<'_>,
    gist: Option<String>,
    trailing: Option<Element>,
) -> Container {
    let gist = gist.map(|gist| match summary.action {
        ToolAction::Command { .. } => mono(gist, CODE_FONT_SIZE),
        _ => text(gist).label(),
    });
    pressable(
        row! {
            mark;
            text(summary.name.clone())
                .label()
                .medium()
                .color(palette().text)
                .no_wrap();
            if let Some(gist) = gist {
                gist.muted().no_wrap().grow(1.0);
            }
            if let Some(trailing) = trailing {
                trailing;
            }
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width(),
    )
}

fn pressable(line: Flex) -> Container {
    container(line.min_height(Length::px(line_height())))
        .radius(Corner::Item)
        .padding(Inset::xy(LINE_INSET, 2.0))
        .fill_width()
}

fn nested() -> Inset {
    Inset::edges(0.0, 0.0, 0.0, NEST)
}

fn mark(call: &Call, summary: &CallSummary<'_>, state: CallState) -> Element {
    let running = call.is_running();
    let mark = match (running, call.is_failed()) {
        (true, _) => spinner().extent(Length::px(GLYPH)).any(),
        (false, true) => glyph(MaterialSymbol::ERROR, palette().danger),
        (false, false) => glyph(summary.symbol, palette().text_muted),
    };
    match state {
        CallState::Arriving => mark.transition(fade_scale()).keyed(running),
        CallState::Settled => mark,
    }
}

fn glyph(symbol: MaterialSymbol, color: Color) -> Element {
    icon(symbol).extent(Length::px(GLYPH)).color(color).any()
}

fn line_height() -> f32 {
    (env().font_size * TextRole::Label.scale() * PITCH).round()
}
