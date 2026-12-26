use std::borrow::Borrow;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::sync::Arc;

use ade_outline::{CallAt, Detail, Outline, Piece, Run};
use ade_thread::{Answer, Attachment, Body, Call, Round, RoundSummary, Speaker, Thread, Turn};
use rikka_ui::search::{Action, Found};

use crate::amendment::Amendment;
use crate::attachment;
use crate::call::{self, CallContext, CallState};
use crate::call_summary::SummarizeCall;
use crate::card::{CARD_INSET, card};
use crate::chat::Chat;
use crate::composer::DOCK;
use crate::expanded::Expanded;
use crate::finding::{Block, Counting, Finding, Marks, Says, Searched};
use crate::mcp::kept_attachments;
use crate::prelude::*;
use crate::printed::PrintedDocuments;
use crate::spoken::{self, Amend};
use rikka_widgets::{column, row};

const READING: f32 = 760.0;
const GLYPH: f32 = 15.0;
const TURN: f32 = 20.0;
const ROUND: f32 = Corner::Panel.radius();
const STEP: f32 = 10.0;
const GUESS: f32 = 120.0;
const SENT_RISE: f32 = 24.0;

const ARRIVING: u64 = u64::MAX;
const EMPTY: &str = "chat-transcript-empty";
const LIST: &str = "chat-transcript-list";

#[derive(State)]
pub struct Transcript {
    #[state]
    blocks: Blocks,
    expanded: Tracked<Rc<Expanded>>,
    finding: Tracked<Finding>,
    amendable: Tracked<bool>,
    amending: Tracked<Option<Amendment>>,
    #[untracked]
    documents: Rc<PrintedDocuments>,
    #[untracked]
    place: Place,
    summarizer: Tracked<Summarizer>,
}

#[derive(Clone)]
struct Summarizer {
    calls: Rc<dyn SummarizeCall>,
    revision: u64,
}

impl Transcript {
    pub fn new(summarizer: impl SummarizeCall, detail: Detail) -> Transcript {
        Transcript {
            blocks: Blocks::default(),
            expanded: Tracked::new(Rc::new(Expanded::new(detail))),
            finding: Tracked::default(),
            amendable: Tracked::new(false),
            amending: Tracked::new(None),
            documents: Rc::default(),
            place: Place::default(),
            summarizer: Tracked::new(Summarizer {
                calls: Rc::new(summarizer),
                revision: 0,
            }),
        }
    }

    /// Names every call anew, for when `summarizer` knows more tools than the one before.
    pub fn summarize_with(&mut self, summarizer: impl SummarizeCall) {
        *self.summarizer = Summarizer {
            calls: Rc::new(summarizer),
            revision: self.summarizer.revision + 1,
        };
    }

    /// Shows calls in `detail` from the next [`refresh`](Transcript::refresh) on, each as folded
    /// as that detail has it.
    pub fn show_detail(&mut self, detail: Detail) {
        if self.expanded.detail() != detail {
            *self.expanded = Rc::new(Expanded::new(detail));
        }
    }

    pub fn refresh(&mut self, thread: Option<&Thread>, answering: Option<&Answer>) {
        let layout = BlockLayout {
            detail: self.expanded.detail(),
            summarizer: &*self.summarizer.calls,
        };
        self.blocks.refresh(thread, answering, &layout);
        self.recount();
    }

    pub fn stream(&self, answering: Option<&Answer>) -> bool {
        !self.finding.is_open() && self.blocks.stream(answering)
    }

    pub fn grow(&self, thread: Option<&Thread>, answering: Option<&Answer>) -> bool {
        !self.finding.is_open() && self.blocks.grow(thread, answering)
    }

    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    pub fn finding(&self) -> &Finding {
        &self.finding
    }

    pub fn forget(&mut self) {
        if !self.expanded.is_untouched() {
            *self.expanded = Rc::new(Expanded::new(self.expanded.detail()));
        }
        self.amending.set(None);
        self.documents.forget();
    }

    pub fn allow_amends(&mut self, allowed: bool) {
        self.amendable.set(allowed);
    }

    pub fn amend(&mut self, stamp: u64, text: &str) {
        if *self.amendable {
            self.amending.set(Some(Amendment::new(stamp, text)));
        }
    }

    pub fn amend_touched(&mut self, stamp: u64, paths: Vec<String>) {
        let Some(amending) = self.amending.as_ref().filter(|it| it.stamp() == stamp) else {
            return;
        };
        let mut measured = amending.clone();
        measured.touching(paths);
        self.amending.set(Some(measured));
    }

    #[must_use]
    pub fn amending(&self) -> Option<&Amendment> {
        self.amending.as_ref()
    }

    pub fn stop_amending(&mut self) {
        self.amending.set(None);
    }

    pub(crate) fn toggle_restore(&mut self) {
        let Some(amending) = self.amending.as_ref() else {
            return;
        };
        let mut toggled = amending.clone();
        toggled.toggle_restore();
        self.amending.set(Some(toggled));
    }

    pub fn open_find(&mut self) {
        self.finding.open(None);
        self.recount();
    }

    pub fn find(&mut self, action: Action) {
        self.finding.act(action);
        self.recount();
    }

    pub(crate) fn toggle_call(&mut self, call: String) {
        Rc::make_mut(&mut *self.expanded).toggle(call);
    }

    pub(crate) fn toggle_only_call(&mut self, call: String) {
        Rc::make_mut(&mut *self.expanded).toggle_only(call);
    }

    pub(crate) fn toggle_run(&mut self, calls: &[String]) {
        Rc::make_mut(&mut *self.expanded).toggle_run(calls);
    }

    pub fn toggle_summary(&mut self, turn: u64) {
        Rc::make_mut(&mut *self.expanded).toggle_summary(turn);
    }

    fn recount(&mut self) {
        if self.finding.is_idle() {
            return;
        }
        let Some(recount) = self.finding.recount(&self.blocks) else {
            return;
        };
        spawn_blocking(
            move || Arc::new(recount.count()),
            |transcript: &mut Transcript, counting: Arc<Counting>| {
                transcript.finding.counted(&counting);
            },
        );
    }
}

impl std::fmt::Debug for Transcript {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Transcript")
            .field("blocks", &self.blocks)
            .field("finding", &*self.finding)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
enum Part {
    Whole,
    Said(usize),
    Call(CallAt),
    Run(Run),
    Noticed(usize, usize),
    Text(usize),
    Running { call: CallAt, others: usize },
    Waiting,
    Folding,
}

impl From<Piece> for Part {
    fn from(piece: Piece) -> Part {
        match piece {
            Piece::Said(round) => Part::Said(round),
            Piece::Call(at) => Part::Call(at),
            Piece::Run(run) => Part::Run(run),
            Piece::Noticed(round, at) => Part::Noticed(round, at),
        }
    }
}

impl Part {
    fn is_work(self) -> bool {
        matches!(self, Part::Call(_) | Part::Run(_))
    }

    fn calls<R: Borrow<Round>>(self, rounds: &[R]) -> Vec<&Call> {
        match self {
            Part::Call(at) => at.of(rounds).into_iter().collect(),
            Part::Run(run) => run.finished(rounds).collect(),
            _ => Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Spot {
    turn: usize,
    part: Part,
    lead: f32,
}

impl Spot {
    fn name(self) -> u64 {
        let part = match self.part {
            Part::Text(round) => Part::Said(round),
            Part::Run(run) => Part::Call(run.first()),
            Part::Running { .. } => Part::Waiting,
            part => part,
        };
        let mut hasher = DefaultHasher::new();
        (self.turn, part).hash(&mut hasher);
        hasher.finish()
    }
}

#[derive(Clone, Copy, Debug, Hash)]
struct Named {
    thread: u64,
    turn: usize,
    part: Part,
}

impl Named {
    fn new(thread: u64, spot: Spot) -> Self {
        Self {
            thread,
            turn: spot.turn,
            part: spot.part,
        }
    }
}

struct BlockLayout<'a> {
    detail: Detail,
    summarizer: &'a dyn SummarizeCall,
}

impl BlockLayout<'_> {
    fn outline<S: Borrow<RoundSummary>>(
        &self,
        rounds: impl Iterator<Item = (usize, S)>,
    ) -> Outline {
        Outline::new(rounds, self.detail, |tool| {
            self.summarizer.stands_alone(tool)
        })
    }
}

#[derive(Debug, Default, State)]
pub(crate) struct Blocks {
    finished: Tracked<Arc<SettledBlocks>>,
    arrivals: Tracked<Arc<[Spot]>>,
    live: Tracked<Arc<Live>>,
    #[untracked]
    streamed: MarkdownStream,
    #[untracked]
    revision: u64,
}

#[derive(Debug, Default, Clone)]
struct SettledBlocks {
    thread: u64,
    detail: Detail,
    spots: Vec<Spot>,
    turns: Vec<Arc<Turn>>,
    sent: Option<usize>,
}

#[derive(Debug, Default)]
struct Live {
    spots: Arc<[Spot]>,
    rounds: Vec<Arc<Round>>,
}

impl Live {
    fn is_compacting(&self) -> bool {
        self.spots
            .last()
            .is_some_and(|last| last.part == Part::Folding)
    }
}

impl Blocks {
    fn refresh(
        &mut self,
        thread: Option<&Thread>,
        answering: Option<&Answer>,
        layout: &BlockLayout<'_>,
    ) {
        let settled = self.settle(thread, layout);
        let arrived = self.arrive(answering, layout);
        if settled || arrived {
            self.revision += 1;
        }
        self.arrivals.set(Arc::clone(&self.live.spots));
    }

    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    fn stream(&self, answering: Option<&Answer>) -> bool {
        let Some((round, text)) = answering.map(Answer::open_round) else {
            return false;
        };
        self.streamed.grow(round, text)
    }

    fn grow(&self, thread: Option<&Thread>, answering: Option<&Answer>) -> bool {
        let Some(answer) = answering else {
            return false;
        };
        let turns = thread.map(Thread::turns).unwrap_or_default();
        self.finished.thread == contents(thread)
            && turns.len() == self.finished.turns.len()
            && follows(&self.finished.turns, turns)
            && answer.is_compacting() == self.live.is_compacting()
            && only_said_more(answer.rounds(), &self.live.rounds)
            && self.stream(answering)
    }

    fn is_empty(&self) -> bool {
        self.finished.spots.is_empty() && self.arrivals.is_empty()
    }

    pub(crate) fn says(&self) -> Vec<Block> {
        let settled_blocks =
            self.finished
                .spots
                .iter()
                .map(|spot| match self.finished.turns.get(spot.turn) {
                    Some(turn) => block(spot.part, turn),
                    None => arriving(spot.part, &self.live.rounds),
                });
        let live = self
            .live
            .spots
            .iter()
            .map(|spot| arriving(spot.part, &self.live.rounds));
        settled_blocks.chain(live).collect()
    }

    fn view<C: Chat>(&self, state: TranscriptState) -> TranscriptView<C> {
        TranscriptView {
            finished: Arc::clone(&self.finished),
            state,
            chat: std::marker::PhantomData,
        }
    }

    fn arriving<C: Chat>(&self, state: TranscriptState) -> Arriving<C> {
        Arriving {
            thread: self.finished.thread,
            after: self.finished.spots.len(),
            live: Arc::clone(&self.live),
            streamed: self.streamed.clone(),
            state,
            chat: std::marker::PhantomData,
        }
    }

    fn settle(&mut self, thread: Option<&Thread>, layout: &BlockLayout<'_>) -> bool {
        let id = contents(thread);
        let turns = thread.map(Thread::turns).unwrap_or_default();
        if self.finished.thread != id
            || self.finished.detail != layout.detail
            || !follows(&self.finished.turns, turns)
        {
            *self.finished = Arc::new(SettledBlocks::new(id, turns, layout));
            return true;
        }
        if turns.len() == self.finished.turns.len() {
            return false;
        }
        let blocks = Arc::make_mut(&mut *self.finished);
        blocks.sent = None;
        for (index, turn) in turns.iter().enumerate().skip(blocks.turns.len()) {
            if turn.speaker() == Speaker::User {
                blocks.sent = Some(blocks.spots.len());
            }
            let before = blocks.spots.last().map(|last| last.turn);
            turned(before, &mut blocks.spots, index, turn, layout);
            blocks.turns.push(Arc::clone(turn));
        }
        true
    }

    fn arrive(&mut self, answering: Option<&Answer>, layout: &BlockLayout<'_>) -> bool {
        match answering.map(Answer::open_round) {
            Some((round, text)) => self.streamed.follow(Some(round), text),
            None => self.streamed.follow(None, ""),
        }
        let Some(answer) = answering else {
            if self.live.spots.is_empty() && self.live.rounds.is_empty() {
                return false;
            }
            *self.live = Arc::default();
            return true;
        };
        let spots = self.live_spots(answer, layout);
        if spots[..] == self.live.spots[..] && !said_more(answer.rounds(), &self.live.rounds) {
            return false;
        }
        *self.live = Arc::new(Live {
            spots: spots.into(),
            rounds: answer.rounds().to_vec(),
        });
        true
    }

    fn live_spots(&self, answer: &Answer, layout: &BlockLayout<'_>) -> Vec<Spot> {
        let before = self.finished.spots.last().map(|last| last.turn);
        let turn = self.finished.turns.len();
        let mut spots = Vec::new();
        let outline = layout.outline(live(answer));
        outlined(before, &mut spots, turn, &outline);
        let is_running = answer
            .rounds()
            .iter()
            .flat_map(|round| round.calls())
            .any(Call::is_running);
        let status = match outline.running() {
            _ if answer.is_compacting() => Some(Part::Folding),
            [call, others @ ..] => Some(Part::Running {
                call: *call,
                others: others.len(),
            }),
            [] => (!is_running).then_some(Part::Waiting),
        };
        if let Some(status) = status {
            let lead = match spots.last().is_some_and(|last| last.part.is_work()) {
                true => STEP,
                false => ROUND,
            };
            spot(before, &mut spots, turn, status, lead);
        }
        spots
    }
}

impl SettledBlocks {
    fn new(thread: u64, turns: &[Arc<Turn>], layout: &BlockLayout<'_>) -> SettledBlocks {
        let mut spots = Vec::new();
        for (index, turn) in turns.iter().enumerate() {
            let before = spots.last().map(|last: &Spot| last.turn);
            turned(before, &mut spots, index, turn, layout);
        }
        SettledBlocks {
            thread,
            detail: layout.detail,
            spots,
            turns: turns.to_vec(),
            sent: None,
        }
    }
}

fn follows(previous: &[Arc<Turn>], turns: &[Arc<Turn>]) -> bool {
    previous.len() <= turns.len()
        && std::iter::zip(previous, turns).all(|(previous, turn)| Arc::ptr_eq(previous, turn))
}

fn said_more(rounds: &[Arc<Round>], previous: &[Arc<Round>]) -> bool {
    rounds.len() != previous.len()
        || std::iter::zip(rounds, previous).any(|(round, previous)| {
            round.text().len() != previous.text().len() || acted(round) != acted(previous)
        })
}

fn only_said_more(rounds: &[Arc<Round>], previous: &[Arc<Round>]) -> bool {
    let (Some((open, earlier)), Some((was, before))) = (rounds.split_last(), previous.split_last())
    else {
        return false;
    };
    earlier.len() == before.len()
        && std::iter::zip(earlier, before).all(|(round, previous)| Arc::ptr_eq(round, previous))
        && open.text().trim().is_empty() == was.text().trim().is_empty()
        && acted(open) == acted(was)
}

fn acted(round: &Round) -> (usize, usize, usize, usize) {
    let output = round
        .calls()
        .iter()
        .map(|call| call.output().map_or(0, str::len))
        .sum();
    let running = round
        .calls()
        .iter()
        .filter(|call| call.is_running())
        .count();
    (round.calls().len(), round.notices().len(), output, running)
}

#[derive(Clone)]
struct TranscriptState {
    expanded: Rc<Expanded>,
    documents: Rc<PrintedDocuments>,
    summarizer: Summarizer,
    marks: Marks,
    amend: Amend,
}

impl TranscriptState {
    fn new(transcript: &Transcript) -> TranscriptState {
        TranscriptState {
            expanded: Rc::clone(&transcript.expanded),
            documents: Rc::clone(&transcript.documents),
            summarizer: (*transcript.summarizer).clone(),
            marks: transcript.finding.marks(),
            amend: Amend {
                allowed: *transcript.amendable,
                editing: (*transcript.amending).clone(),
            },
        }
    }

    fn call_context(&self, state: CallState) -> CallContext<'_> {
        CallContext {
            state,
            summarizer: &*self.summarizer.calls,
            expanded: &self.expanded,
            documents: &self.documents,
        }
    }

    fn hash_look(&self, part: Part, hasher: &mut DefaultHasher) {
        if part.is_work() || matches!(part, Part::Running { .. }) {
            self.expanded.detail().hash(hasher);
            self.summarizer.revision.hash(hasher);
        }
    }
}

pub fn transcript<C: Chat, V: View>(transcript: &Transcript, empty: impl FnOnce() -> V) -> Element {
    let blocks = &transcript.blocks;
    let settled_count = blocks.finished.spots.len();
    let count = settled_count + blocks.arrivals.len();
    if count == 0 {
        return column! {
            motion::swap(EMPTY, empty());
        }
        .grow(1.0)
        .fill_width()
        .any();
    }

    let thread = blocks.finished.thread;
    let finding = &transcript.finding;
    let view = blocks.view::<C>(TranscriptState::new(transcript));
    let names = Names {
        settled: Arc::clone(&blocks.finished),
        arrivals: Arc::clone(&blocks.arrivals),
    };

    let list = lazy_column(count, move |slot| {
        match slot.index.checked_sub(settled_count) {
            None => view.block(slot.index),
            Some(at) => component_with(|transcript: &Transcript| transcript, at, arrived::<C>),
        }
    })
    .named(move |index| names.name(index))
    .padding(Space::LOOSE)
    .estimate(GUESS)
    .follow(true)
    .shows(thread)
    .reveals(finding.reveals().map(|block| block.min(count - 1)))
    .place(&transcript.place)
    .grow(1.0)
    .fill_width();
    column! {
        motion::swap(
            (LIST, thread),
            jump_to_end(list, &transcript.place)
                .above(DOCK)
                .grow(1.0)
                .fill_width(),
        );
    }
    .grow(1.0)
    .fill_width()
    .any()
}

struct Names {
    settled: Arc<SettledBlocks>,
    arrivals: Arc<[Spot]>,
}

impl Names {
    fn name(&self, index: usize) -> u64 {
        let spot = match index.checked_sub(self.settled.spots.len()) {
            None => self.settled.spots[index],
            Some(at) => self.arrivals[at],
        };
        spot.name()
    }
}

fn arrived<C: Chat>(transcript: &Transcript, at: &usize) -> Element {
    transcript
        .blocks
        .arriving::<C>(TranscriptState::new(transcript))
        .block(*at)
}

fn contents(thread: Option<&Thread>) -> u64 {
    let mut hasher = DefaultHasher::new();
    thread.map(Thread::id).unwrap_or_default().hash(&mut hasher);
    hasher.finish()
}

fn block(part: Part, turn: &Arc<Turn>) -> Block {
    let says = match part {
        Part::Whole if turn.speaker() == Speaker::User => {
            Says::Plain(Searched::Turn(Arc::clone(turn)))
        }
        Part::Text(_) => Says::Marked(Searched::Turn(Arc::clone(turn))),
        Part::Said(round) => Says::Marked(Searched::Round(Arc::clone(turn), round)),
        Part::Whole
        | Part::Call(_)
        | Part::Run(_)
        | Part::Noticed(..)
        | Part::Running { .. }
        | Part::Waiting
        | Part::Folding => Says::Nothing,
    };
    let mut hasher = DefaultHasher::new();
    turn.stamp().hash(&mut hasher);
    part.hash(&mut hasher);
    Block {
        stamp: hasher.finish(),
        says,
    }
}

fn arriving(part: Part, live: &[Arc<Round>]) -> Block {
    let says = match part {
        Part::Said(round) => match live.get(round) {
            Some(round) => Says::Marked(Searched::Arriving(Arc::clone(round))),
            None => Says::Nothing,
        },
        _ => Says::Nothing,
    };
    let content = match &says {
        Says::Nothing => 0,
        Says::Plain(content) | Says::Marked(content) => content.read(str::len),
    };
    let mut hasher = DefaultHasher::new();
    ARRIVING.hash(&mut hasher);
    part.hash(&mut hasher);
    content.hash(&mut hasher);
    Block {
        stamp: hasher.finish(),
        says,
    }
}

fn turned(
    before: Option<usize>,
    spots: &mut Vec<Spot>,
    index: usize,
    turn: &Turn,
    layout: &BlockLayout<'_>,
) {
    match turn.speaker() {
        Speaker::Model => {
            let outline = layout.outline(turn.round_summaries().iter().enumerate());
            outlined(before, spots, index, &outline);
            if turn.spoke() {
                let answered = turn.round_summaries().len();
                spot(before, spots, index, Part::Text(answered), ROUND);
            }
        }
        _ => spot(before, spots, index, Part::Whole, TURN),
    }
}

fn live(answer: &Answer) -> impl Iterator<Item = (usize, RoundSummary)> + '_ {
    answer
        .rounds()
        .iter()
        .enumerate()
        .filter(|(_, round)| !round.is_empty())
        .map(|(index, round)| (index, RoundSummary::new(round)))
}

fn outlined(before: Option<usize>, spots: &mut Vec<Spot>, turn: usize, outline: &Outline) {
    for piece in outline.pieces() {
        let lead = match piece {
            Piece::Said(_) => ROUND,
            Piece::Call(_) | Piece::Run(_) | Piece::Noticed(..) => STEP,
        };
        spot(before, spots, turn, Part::from(*piece), lead);
    }
}

fn spot(before: Option<usize>, spots: &mut Vec<Spot>, turn: usize, part: Part, lead: f32) {
    let lead = match spots.last().map(|last| last.turn).or(before) {
        None => 0.0,
        Some(last) if last != turn => TURN,
        Some(_) => lead,
    };
    spots.push(Spot { turn, part, lead });
}

struct TranscriptView<C> {
    finished: Arc<SettledBlocks>,
    state: TranscriptState,
    chat: std::marker::PhantomData<C>,
}

impl<C: Chat> TranscriptView<C> {
    fn block(&self, index: usize) -> Element {
        let Some(spot) = self.finished.spots.get(index).copied() else {
            return spacer().any();
        };
        let Some(turn) = self.finished.turns.get(spot.turn) else {
            return spacer().any();
        };
        let (marked, found) = self.state.marks.at(index);
        let named = Named::new(self.finished.thread, spot);
        let turn = Arc::clone(turn);
        let state = self.state.clone();
        let sent = self.finished.sent == Some(index);
        let stamp = stamp(spot, &turn, &state, marked, sent);
        lazy(stamp, move || {
            let body = turn.body();
            let content = settled_turn::<C>(named, &turn, &body, &state, &found);
            let content = match sent {
                true => content.transition(fade() + offset(0.0, SENT_RISE)),
                false => content,
            };
            read(spot.lead, content)
        })
        .fill_width()
        .any()
    }
}

struct Arriving<C> {
    thread: u64,
    after: usize,
    live: Arc<Live>,
    streamed: MarkdownStream,
    state: TranscriptState,
    chat: std::marker::PhantomData<C>,
}

impl<C> Clone for Arriving<C> {
    fn clone(&self) -> Self {
        Arriving {
            thread: self.thread,
            after: self.after,
            live: Arc::clone(&self.live),
            streamed: self.streamed.clone(),
            state: self.state.clone(),
            chat: std::marker::PhantomData,
        }
    }
}

impl<C: Chat> Arriving<C> {
    fn block(&self, at: usize) -> Element {
        let Some(spot) = self.live.spots.get(at).copied() else {
            return spacer().any();
        };
        let (marked, found) = self.state.marks.at(self.after + at);
        let named = Named::new(self.thread, spot);
        let arriving = self.clone();
        lazy(self.stamp(spot, marked), move || {
            read(spot.lead, arriving.content(named, &found))
        })
        .fill_width()
        .any()
    }

    fn stamp(&self, spot: Spot, marked: u64) -> u64 {
        let mut hasher = DefaultHasher::new();
        ARRIVING.hash(&mut hasher);
        self.thread.hash(&mut hasher);
        spot.lead.to_bits().hash(&mut hasher);
        marked.hash(&mut hasher);
        spot.part.hash(&mut hasher);
        let rounds = &self.live.rounds;
        match spot.part {
            Part::Said(round) if self.streamed.carries(round) => true.hash(&mut hasher),
            Part::Said(round) => round_text(rounds, round).hash(&mut hasher),
            part => {
                for call in part.calls(rounds) {
                    hash_call(call, &mut hasher);
                    self.state.expanded.hash_toggles(call.id(), &mut hasher);
                }
            }
        }
        self.state.hash_look(spot.part, &mut hasher);
        hasher.finish()
    }

    fn content(&self, named: Named, found: &Found) -> Element {
        let rounds = &self.live.rounds;
        let context = self.state.call_context(CallState::Arriving);
        match named.part {
            Part::Said(round) if self.streamed.carries(round) => {
                prose(streamed_markdown(&self.streamed), named, found)
            }
            Part::Said(round) => prose(markdown(round_text(rounds, round)), named, found),
            Part::Noticed(..) => noticed::<C>().any(),
            Part::Call(at) => called::<C, _>(rounds, at, &context),
            Part::Run(run) => ran(rounds, run, &context),
            Part::Running { call, others } => match call.of(rounds) {
                Some(call) => call::running(call, others, context.summarizer),
                None => spacer().any(),
            },
            Part::Waiting => call::status(C::answering()),
            Part::Folding => call::status(C::folding()),
            Part::Whole | Part::Text(_) => spacer().any(),
        }
    }
}

fn read(lead: f32, content: Element) -> Element {
    container(
        column! {
            content;
        }
        .max_width(READING)
        .fill_width(),
    )
    .align_x(Align::Center)
    .padding(Inset::edges(lead, 0.0, 0.0, 0.0))
    .fill_width()
    .any()
}

fn stamp(spot: Spot, turn: &Turn, state: &TranscriptState, marked: u64, sent: bool) -> u64 {
    let expanded = &state.expanded;
    let mut hasher = DefaultHasher::new();
    spot.lead.to_bits().hash(&mut hasher);
    marked.hash(&mut hasher);
    turn.stamp().hash(&mut hasher);
    spot.part.hash(&mut hasher);
    sent.hash(&mut hasher);
    state.hash_look(spot.part, &mut hasher);
    if spot.part.is_work() && !expanded.is_untouched() {
        for call in spot.part.calls(turn.body().rounds()) {
            expanded.hash_toggles(call.id(), &mut hasher);
        }
    }
    match turn.speaker() {
        Speaker::Summary => expanded.holds_summary(turn.stamp()).hash(&mut hasher),
        Speaker::User => state.amend.mark(turn.stamp(), &mut hasher),
        Speaker::Model | Speaker::Notice => {}
    }
    hasher.finish()
}

fn round_text<R: Borrow<Round>>(rounds: &[R], round: usize) -> &str {
    rounds
        .get(round)
        .map(|round| round.borrow().text())
        .unwrap_or_default()
}

fn hash_call(call: &Call, hasher: &mut DefaultHasher) {
    call.id().hash(hasher);
    call.is_running().hash(hasher);
    call.is_failed().hash(hasher);
    call.output().map(str::len).hash(hasher);
    call.detail().is_some().hash(hasher);
}

fn called<C: Chat, R: Borrow<Round>>(
    rounds: &[R],
    at: CallAt,
    context: &CallContext<'_>,
) -> Element {
    match at.of(rounds) {
        Some(call) => call::view::<C>(call, context),
        None => spacer().any(),
    }
}

fn ran<R: Borrow<Round>>(rounds: &[R], run: Run, context: &CallContext<'_>) -> Element {
    let calls: Vec<&Call> = run.finished(rounds).collect();
    match run.first().of(rounds) {
        Some(first) if !calls.is_empty() => call::run(first.id(), &calls, context),
        _ => spacer().any(),
    }
}

fn settled_turn<C: Chat>(
    named: Named,
    turn: &Turn,
    body: &Body,
    state: &TranscriptState,
    found: &Found,
) -> Element {
    let context = state.call_context(CallState::Settled);
    match named.part {
        Part::Whole => whole::<C>(turn, body, state, named, found),
        Part::Text(_) => prose(markdown(body.text()), named, found),
        Part::Said(round) => prose(markdown(round_text(body.rounds(), round)), named, found),
        Part::Noticed(..) => noticed::<C>().any(),
        Part::Call(at) => called::<C, _>(body.rounds(), at, &context),
        Part::Run(run) => ran(body.rounds(), run, &context),
        Part::Running { .. } | Part::Waiting | Part::Folding => spacer().any(),
    }
}

fn prose(markdown: Markdown, named: Named, found: &Found) -> Element {
    markdown
        .selectable(named)
        .found(found.clone())
        .fill_width()
        .any()
}

fn whole<C: Chat>(
    turn: &Turn,
    body: &Body,
    state: &TranscriptState,
    named: Named,
    found: &Found,
) -> Element {
    match turn.speaker() {
        Speaker::User => {
            let given = kept_attachments(body.text(), body.sent_text(), body.attachments());
            match (state.amend.editing(turn.stamp()), C::amend()) {
                (Some(amending), Some(amends)) => {
                    spoken::editor::<C>(amending, amends, &given, state.amend.allowed)
                }
                _ => spoken::person::<C>(
                    bubble::<C>(body.text(), &given, named, found),
                    body.text(),
                    turn.stamp(),
                    state.amend.allowed,
                ),
            }
        }
        Speaker::Summary => summarised::<C>(
            body,
            turn.stamp(),
            state.expanded.holds_summary(turn.stamp()),
            named,
        ),
        Speaker::Model | Speaker::Notice => noticed::<C>().any(),
    }
}

fn bubble<C: Chat>(said: &str, given: &[Attachment], named: Named, found: &Found) -> Element {
    container(
        column! {
            if !given.is_empty() {
                attachment::settled::<C>(given);
            }
            if !said.is_empty() {
                rich_text(said)
                    .selectable(named)
                    .found(found.clone())
                    .label()
                    .color(palette().on_selection);
            }
        }
        .gap(Space::SNUG),
    )
    .background(palette().selection)
    .radius(Corner::Panel)
    .padding(Inset::xy(14.0, 10.0))
    .any()
}

fn summarised<C: Chat>(body: &Body, stamp: u64, open: bool, named: Named) -> Element {
    let heading = container(aside(MaterialSymbol::COMPRESS, C::folded(), Some(open)))
        .fill_width()
        .on_press(move |transcript: &mut Transcript| transcript.toggle_summary(stamp))
        .focusless();

    column! {
        heading;
        collapsible(open.then(|| {
                card(
                    column! {
                        markdown(body.text()).selectable(named).fill_width();
                    },
                    Inset::xy(CARD_INSET, 10.0),
                    palette().outline,
                )
            })).lead(Space::SNUG).fill_width();
    }
    .fill_width()
    .any()
}

fn noticed<C: Chat>() -> impl View {
    aside(MaterialSymbol::NOTIFICATIONS_ACTIVE, C::noticed(), None)
}

fn aside(symbol: MaterialSymbol, label: Label, after: Option<bool>) -> Flex {
    row! {
        rule().width(Length::HUG).grow(1.0);
        icon(symbol)
            .extent(Length::px(GLYPH))
            .color(palette().text_muted);
        text(label).caption().muted();
        if let Some(open) = after {
            expand_chevron(open, GLYPH, palette().text_muted);
        }
        rule().width(Length::HUG).grow(1.0);
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
}
