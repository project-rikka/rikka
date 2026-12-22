use std::sync::Arc;
use std::time::{Duration, Instant};

use remote_quality::{Cadence, Coded, DetailChooser, Kind, Pace, Plan, Planner, Rates, Refinement};
use rikka_capture::{
    BufferPool, Captured, Frames, Screen, ScreenOutput, Source, presentation_clock,
};
use rikka_gpu::VideoFormat;
use rikka_remote_link::VideoFrame;
use rikka_remote_wire::FrameFlags;
use rikka_vulkan_video::{Codec, Effort, Encoded, Encoder, Error as EncodeError, Rate, Request};
use rikka_worker::CommandReceiver;

use crate::media::{
    Backlog, DisplayInfo, MediaError, MediaEvent, MediaSink, OutgoingFrame, StreamInfo, Viewport,
};

use super::cursor::{CursorNews, CursorTrack};
use super::gpu::Gpu;
use super::sizing::{self, Size};
use super::{Formats, Recover, VideoCommand, VideoSetup};

const SLOTS: usize = 3;
const REFINE_AFTER: Duration = Duration::from_millis(120);
const REFINE_SPACING: Duration = Duration::from_millis(33);
const VIEWPORT_SETTLE: Duration = Duration::from_millis(250);
const MILLIHERTZ: f64 = 1000.0;
const REFERENCE_SPAN: Duration = Duration::from_millis(150);
const FEWEST_REFERENCES: u8 = 4;
const MOST_REFERENCES: u8 = 16;
const BACKLOG_FRAMES: f64 = 1.5;
const LEAST_BACKLOG: Duration = Duration::from_millis(8);
const LOWEST_QP: u8 = 18;
const HIGHEST_QP: u8 = 40;
const VIRTUAL_BUFFER: Duration = Duration::from_millis(100);
const INTRA_BURST: Duration = Duration::from_millis(150);
const PREDICTED_FRAMES: f64 = 3.0;
const UNKNOWN_REFRESH_HZ: f64 = 60.0;

struct Watched {
    output: ScreenOutput,
    frames: Frames,
    cursor: Option<CursorTrack>,
}

struct Coder {
    encoder: Encoder,
    planner: Option<Planner>,
    size: Size,
    stream: u16,
    rates: Rates,
}

impl Coder {
    fn fresh(&mut self, request: Request, kind: Kind, interval: Duration) -> Request {
        match &mut self.planner {
            Some(planner) => bounded(request, planner.fresh(kind, interval, Instant::now())),
            None => request,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Landed {
    at: Duration,
    coded: bool,
}

#[derive(Clone, Copy, Debug)]
struct Sent {
    frame: u32,
    reference: u32,
    refinement: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Purpose {
    Fresh,
    Refine(Plan),
}

struct Choice {
    request: Request,
    kind: Kind,
    abandons: Option<u32>,
    supersedes: bool,
}

impl Choice {
    fn intra() -> Choice {
        Choice {
            request: Request::intra(),
            kind: Kind::Intra,
            abandons: None,
            supersedes: true,
        }
    }

    fn predicted(reference: u32) -> Choice {
        Choice {
            request: Request::predicted(reference),
            kind: Kind::Predicted,
            abandons: None,
            supersedes: false,
        }
    }
}

enum Flow {
    Continue,
    Stop,
}

pub(super) struct Pipeline {
    screen: Screen,
    gpu: Gpu,
    commands: CommandReceiver<VideoCommand>,
    sink: MediaSink,
    backlog: Arc<Backlog>,
    codec: Codec,
    formats: Formats,
    detail: DetailChooser,
    wanted: Option<String>,
    source: Option<Watched>,
    seen_changes: Option<u64>,
    slots: Option<BufferPool>,
    coder: Option<Coder>,
    rates: Rates,
    viewport: Viewport,
    settling: Option<(Viewport, Instant)>,
    decoding: Option<Duration>,
    largest: Size,
    pointer_locked: bool,
    cadence: Cadence,
    landed: Option<Landed>,
    last: Option<Sent>,
    refine_at: Option<Instant>,
    refine_drain: bool,
    keyframe_due: bool,
    recover: Option<Recover>,
    starved: bool,
    shown: Option<DisplayInfo>,
    next_stream: u16,
}

impl Pipeline {
    pub(super) fn new(
        screen: Screen,
        gpu: Gpu,
        commands: CommandReceiver<VideoCommand>,
        sink: MediaSink,
        backlog: Arc<Backlog>,
        setup: VideoSetup,
    ) -> Pipeline {
        Pipeline {
            screen,
            gpu,
            commands,
            sink,
            backlog,
            codec: setup.codec,
            formats: setup.formats,
            detail: DetailChooser::new(Instant::now()),
            wanted: setup.display,
            source: None,
            seen_changes: None,
            slots: None,
            coder: None,
            rates: setup.rates,
            viewport: setup.viewport,
            settling: None,
            decoding: None,
            largest: setup.largest,
            pointer_locked: false,
            cadence: Cadence::new(),
            landed: None,
            last: None,
            refine_at: None,
            refine_drain: false,
            keyframe_due: true,
            recover: None,
            starved: false,
            shown: None,
            next_stream: 0,
        }
    }

    pub(super) fn run(mut self) {
        if let Err(error) = self.serve() {
            self.emit(MediaEvent::Failed(error));
        }
    }

    fn serve(&mut self) -> Result<(), MediaError> {
        loop {
            let commands: Vec<VideoCommand> = self.commands.drain().collect();
            for command in commands {
                if let Flow::Stop = self.command(command) {
                    return Ok(());
                }
            }
            self.turn()?;
            self.screen.flush().map_err(MediaError::Compositor)?;
            let remaining = self
                .deadline()
                .map(|deadline| deadline.saturating_duration_since(Instant::now()));
            let commands = &self.commands;
            self.screen
                .dispatch_with(|fd| commands.wait_readable(fd, remaining))
                .map_err(MediaError::Compositor)?;
            self.collect();
        }
    }

    fn emit(&self, event: MediaEvent) {
        if self.sink.send(event).is_err() {
            tracing::debug!("the viewer left before the picture stopped");
        }
    }

    fn command(&mut self, command: VideoCommand) -> Flow {
        match command {
            VideoCommand::Rates(rates) => self.rates = rates,
            VideoCommand::Recover(recover) => self.recover = Some(recover),
            VideoCommand::Keyframe => self.keyframe_due = true,
            VideoCommand::Viewport(viewport) => {
                self.settling = (viewport != self.viewport)
                    .then(|| (viewport, Instant::now() + VIEWPORT_SETTLE));
            }
            VideoCommand::Decoding(decoding) => self.decoding = Some(decoding),
            VideoCommand::PointerLock(locked) => self.pointer_locked = locked,
            VideoCommand::Display(display) => {
                self.wanted = display;
                self.seen_changes = None;
            }
            VideoCommand::Drained => {
                self.starved = false;
                self.refine_drain = false;
            }
            VideoCommand::Stop => return Flow::Stop,
        }
        Flow::Continue
    }

    fn turn(&mut self) -> Result<(), MediaError> {
        self.follow_display()?;
        let now = Instant::now();
        self.settle_viewport(now);
        let Some(source) = &mut self.source else {
            return Ok(());
        };
        if let Some(cursor) = &mut source.cursor {
            cursor.pump(&mut self.screen);
        }
        let constraints = source.frames.constraints();
        if constraints.is_empty() {
            return Ok(());
        }
        let stale = self
            .slots
            .as_ref()
            .is_none_or(|slots| slots.generation() != constraints.generation);
        if stale {
            if self.slots.as_ref().is_some_and(BufferPool::is_pending) {
                return Ok(());
            }
            self.coder = None;
            self.slots = None;
            self.landed = None;
            self.slots = Some(
                BufferPool::dmabuf(&mut self.screen, self.gpu.device(), &constraints, SLOTS)
                    .map_err(MediaError::Buffer)?,
            );
            self.show(constraints.width, constraints.height);
        }
        self.prepare_coder(
            Size {
                width: constraints.width,
                height: constraints.height,
            },
            now,
        )?;
        self.retune(now);
        if self.wants_capture() {
            self.capture()?;
            self.screen.flush().map_err(MediaError::Compositor)?;
        }
        self.code(now)
    }

    fn settle_viewport(&mut self, now: Instant) {
        if let Some((viewport, at)) = self.settling
            && now >= at
        {
            self.viewport = viewport;
            self.settling = None;
        }
    }

    fn follow_display(&mut self) -> Result<(), MediaError> {
        let changes = self.screen.changes();
        let stopped = self
            .source
            .as_ref()
            .is_some_and(|source| source.frames.is_stopped());
        if self.seen_changes == Some(changes) && !stopped {
            return Ok(());
        }
        self.seen_changes = Some(changes);
        let outputs = self.screen.outputs();
        let chosen = match &self.wanted {
            Some(name) => outputs
                .iter()
                .find(|output| &output.name == name)
                .or_else(|| {
                    tracing::warn!(display = name, "no such display, showing the first one");
                    outputs.first()
                }),
            None => outputs.first(),
        };
        let Some(chosen) = chosen.cloned() else {
            self.source = None;
            self.slots = None;
            self.coder = None;
            self.landed = None;
            return Ok(());
        };
        let current = self.source.as_ref().map(|source| &source.output);
        if !stopped && current.is_some_and(|output| output.name == chosen.name) {
            if let Some(source) = &mut self.source {
                source.output = chosen;
            }
            return Ok(());
        }
        let selected = Source::Output(chosen.name.clone());
        let frames = self
            .screen
            .frames(&selected, false)
            .map_err(|error| MediaError::Display {
                display: chosen.name.clone(),
                error,
            })?;
        let cursor = CursorTrack::open(&mut self.screen, &selected)
            .inspect_err(|error| tracing::warn!("{error}"))
            .ok();
        tracing::info!(display = chosen.name, "showing the display");
        self.source = Some(Watched {
            output: chosen,
            frames,
            cursor,
        });
        self.slots = None;
        self.coder = None;
        self.landed = None;
        self.cadence = Cadence::new();
        self.shown = None;
        self.keyframe_due = true;
        Ok(())
    }

    fn show(&mut self, width: u32, height: u32) {
        let Some(source) = &self.source else {
            return;
        };
        let output = &source.output;
        let display = DisplayInfo {
            name: output.name.clone(),
            width,
            height,
            refresh_hz: f64::from(output.refresh) / MILLIHERTZ,
        };
        if self.shown.as_ref() == Some(&display) {
            return;
        }
        self.shown = Some(display.clone());
        self.emit(MediaEvent::Display(display));
    }

    fn refresh_hz(&self) -> f64 {
        self.shown
            .as_ref()
            .map(|display| display.refresh_hz)
            .filter(|refresh| *refresh > 0.0)
            .unwrap_or(UNKNOWN_REFRESH_HZ)
    }

    fn frame_rate(&self) -> u32 {
        sizing::decodable(
            sizing::frame_rate(self.refresh_hz(), self.viewport),
            self.decoding,
        )
    }

    fn pace(&self) -> Pace {
        Pace {
            interval: self.interval(),
            refresh: Duration::from_secs_f64(1.0 / self.refresh_hz()),
        }
    }

    fn prepare_coder(&mut self, source: Size, now: Instant) -> Result<(), MediaError> {
        let size = sizing::encoded_size(source, self.viewport, self.largest);
        let format = self.formats.of(self.detail.detail(now));
        if self
            .coder
            .as_ref()
            .is_some_and(|coder| coder.size == size && coder.encoder.format() == format)
        {
            return Ok(());
        }
        self.coder = None;
        let frame_rate = self.frame_rate();
        let encoder = self.open_encoder(size, format, frame_rate)?;
        if let Some(slots) = &mut self.slots {
            slots.bind(|spec| encoder.import(spec))?;
        }
        let stream = self.next_stream;
        self.next_stream = self.next_stream.wrapping_add(1);
        let (width, height) = encoder.size();
        self.emit(MediaEvent::Stream(StreamInfo {
            stream,
            codec: self.codec,
            format: encoder.format(),
            width,
            height,
            frame_rate,
            encoder: encoder.name().to_owned(),
        }));
        let planner = encoder
            .constant_quality()
            .then(|| Planner::new(width * height, self.rates, now));
        self.coder = Some(Coder {
            encoder,
            planner,
            size,
            stream,
            rates: self.rates,
        });
        self.last = None;
        self.refine_at = None;
        self.keyframe_due = true;
        Ok(())
    }

    fn open_encoder(
        &mut self,
        size: Size,
        format: VideoFormat,
        frame_rate: u32,
    ) -> Result<Encoder, MediaError> {
        let opened = Encoder::builder(self.gpu.device(), self.codec, size.width, size.height)
            .format(format)
            .effort(Effort::Quick)
            .frame_rate(frame_rate)
            .references(references(frame_rate))
            .rate(rate(self.rates.average_bps, frame_rate))
            .build();
        match opened {
            Err(error) if format != self.formats.reduced => {
                tracing::warn!("cannot code {format} pictures: {error}");
                self.formats.full = self.formats.reduced;
                self.open_encoder(size, self.formats.reduced, frame_rate)
            }
            opened => Ok(opened?),
        }
    }

    fn retune(&mut self, now: Instant) {
        let frame_rate = self.frame_rate();
        let Some(coder) = &mut self.coder else {
            return;
        };
        if coder.rates == self.rates && coder.encoder.frame_rate() == frame_rate {
            return;
        }
        coder.encoder.set_frame_rate(frame_rate);
        coder
            .encoder
            .set_rate(rate(self.rates.average_bps, frame_rate));
        if let Some(planner) = &mut coder.planner {
            planner.set_rates(self.rates, now);
        }
        coder.rates = self.rates;
    }

    fn interval(&self) -> Duration {
        Duration::from_secs_f64(1.0 / f64::from(self.frame_rate().max(1)))
    }

    fn wants_capture(&self) -> bool {
        self.coder.is_some()
            && self
                .cadence
                .ask_at(self.pace())
                .is_none_or(|at| presentation_clock() >= at)
    }

    fn capture(&mut self) -> Result<(), MediaError> {
        if let (Some(source), Some(slots)) = (&mut self.source, &mut self.slots) {
            slots
                .capture(&mut source.frames)
                .map_err(MediaError::Capture)?;
        }
        Ok(())
    }

    fn deadline(&self) -> Option<Instant> {
        let now = Instant::now();
        let pending = self.slots.as_ref().is_some_and(BufferPool::is_pending);
        let capture = (!pending && self.coder.is_some())
            .then(|| self.cadence.ask_at(self.pace()))
            .flatten()
            .map(|at| now + at.saturating_sub(presentation_clock()));
        let refinable = self.source.is_some()
            && self.coder.is_some()
            && self.slots.as_ref().and_then(BufferPool::latest).is_some();
        let refine = self
            .refine_at
            .filter(|_| refinable && !self.refine_drain && !self.starved);
        let settle = self.settling.map(|(_, at)| at);
        let detail = self.detail.returns_at().filter(|_| refinable);
        [capture, refine, settle, detail]
            .into_iter()
            .flatten()
            .min()
    }

    fn collect(&mut self) {
        let pace = self.pace();
        let Some(source) = &mut self.source else {
            return;
        };
        let mut news = Vec::new();
        if let Some(cursor) = &mut source.cursor {
            cursor.collect(self.pointer_locked, &mut news);
        }
        for captured in source.frames.collect(self.slots.as_mut()) {
            match captured {
                Captured::Ready { presented, .. } => {
                    let at = presented.unwrap_or_else(presentation_clock);
                    self.landed = Some(Landed { at, coded: false });
                    self.cadence.landed(at, pace);
                }
                Captured::Lost => {}
                Captured::Ended => self.seen_changes = None,
            }
        }
        for item in news {
            self.emit(match item {
                CursorNews::Message(message) => MediaEvent::Message(message),
                CursorNews::Pointer { x, y } => MediaEvent::Pointer { x, y },
            });
        }
    }

    fn code(&mut self, now: Instant) -> Result<(), MediaError> {
        let (Some(latest), Some(landed)) = (
            self.slots.as_ref().and_then(BufferPool::latest),
            self.landed,
        ) else {
            return Ok(());
        };
        if self.keyframe_due || self.recover.is_some() {
            return self.encode(latest, landed, Purpose::Fresh);
        }
        if !landed.coded {
            return match self.is_starved() {
                true => Ok(()),
                false => self.encode(latest, landed, Purpose::Fresh),
            };
        }
        match self.refine_at.is_some_and(|at| now >= at) {
            true => self.refine(latest, landed, now),
            false => Ok(()),
        }
    }

    fn is_starved(&mut self) -> bool {
        let allowed = self.interval().mul_f64(BACKLOG_FRAMES).max(LEAST_BACKLOG);
        self.starved = self.starved || !self.backlog.drains_below(allowed);
        self.starved
    }

    fn refine(&mut self, index: usize, landed: Landed, now: Instant) -> Result<(), MediaError> {
        if self.last.is_none() {
            self.refine_at = None;
            return Ok(());
        }
        if self.starved {
            return Ok(());
        }
        if !self.backlog.drains_below(Duration::ZERO) {
            self.refine_drain = true;
            return Ok(());
        }
        let Some(planner) = self.coder.as_mut().and_then(|coder| coder.planner.as_mut()) else {
            self.refine_at = None;
            return Ok(());
        };
        match planner.refinement(now) {
            Refinement::Now(plan) => {
                self.refine_at = Some(now + REFINE_SPACING);
                self.encode(index, landed, Purpose::Refine(plan))
            }
            Refinement::Later(at) => {
                self.refine_at = Some(at);
                Ok(())
            }
            Refinement::Done => {
                self.refine_at = None;
                Ok(())
            }
        }
    }

    fn choose(&mut self, purpose: Purpose, interval: Duration) -> Choice {
        let Some(coder) = &mut self.coder else {
            return Choice::intra();
        };
        let choice = match (self.keyframe_due, self.recover.take(), self.last) {
            (true, _, _) | (_, _, None) => Choice::intra(),
            (false, Some(Recover::From(good)), _) if coder.encoder.holds(good) => {
                if let Some(planner) = &mut coder.planner {
                    planner.rewind(Some(good));
                }
                Choice {
                    supersedes: true,
                    ..Choice::predicted(good)
                }
            }
            (false, Some(_), _) => Choice::intra(),
            (false, None, Some(last))
                if last.refinement
                    && purpose == Purpose::Fresh
                    && self.backlog.holds(last.frame)
                    && coder.encoder.holds(last.reference) =>
            {
                if let Some(planner) = &mut coder.planner {
                    planner.rewind(Some(last.reference));
                }
                Choice {
                    abandons: Some(last.frame),
                    ..Choice::predicted(last.reference)
                }
            }
            (false, None, Some(last)) => Choice::predicted(last.frame),
        };
        let request = match purpose {
            Purpose::Refine(plan) if choice.kind == Kind::Predicted => {
                bounded(choice.request, plan)
            }
            Purpose::Refine(_) | Purpose::Fresh => {
                coder.fresh(choice.request, choice.kind, interval)
            }
        };
        Choice { request, ..choice }
    }

    fn encode(&mut self, index: usize, landed: Landed, purpose: Purpose) -> Result<(), MediaError> {
        let interval = self.interval();
        let choice = self.choose(purpose, interval);
        let (Some(slots), Some(coder)) = (&self.slots, &mut self.coder) else {
            return Ok(());
        };
        let Some(source) = slots.imported(index) else {
            return Ok(());
        };
        let encoded: Encoded = match coder.encoder.encode(source, choice.request) {
            Ok(encoded) => encoded,
            Err(EncodeError::Evicted(frame)) => {
                tracing::debug!(frame, "the reference left the ring; starting over");
                let request = coder.fresh(Request::intra(), Kind::Intra, interval);
                coder.encoder.encode(source, request)?
            }
            Err(error) => return Err(error.into()),
        };
        let now = Instant::now();
        self.keyframe_due = false;
        let refinement = matches!(purpose, Purpose::Refine(_)) && !encoded.intra;
        if let Some(planner) = &mut coder.planner {
            planner.coded(
                Coded {
                    frame: encoded.frame,
                    kind: match encoded.intra {
                        true => Kind::Intra,
                        false => Kind::Predicted,
                    },
                    refinement,
                    qp: encoded.qp,
                    bytes: encoded.data.len(),
                },
                now,
            );
            if !refinement {
                self.refine_at = Some(now + REFINE_AFTER);
            }
        }
        if let Some(qp) = encoded.qp
            && !landed.coded
            && !encoded.intra
        {
            self.detail.coded(qp, now);
        }
        self.landed = Some(Landed {
            coded: true,
            ..landed
        });
        self.last = Some(Sent {
            frame: encoded.frame,
            reference: encoded.reference,
            refinement,
        });
        let frame = VideoFrame {
            stream: coder.stream,
            frame: encoded.frame,
            reference: encoded.reference,
            flags: FrameFlags {
                intra: encoded.intra,
                repeat: landed.coded,
            },
            capture_us: landed.at.as_micros() as u32,
            data: encoded.data,
        };
        self.emit(MediaEvent::Frame(OutgoingFrame {
            frame,
            refinement,
            abandons: choice.abandons,
            supersedes: choice.supersedes || encoded.intra,
            encode: encoded.took,
        }));
        Ok(())
    }
}

fn references(frame_rate: u32) -> u8 {
    let spanned = (f64::from(frame_rate) * REFERENCE_SPAN.as_secs_f64()).ceil() as u8;
    spanned.clamp(FEWEST_REFERENCES, MOST_REFERENCES)
}

fn bounded(request: Request, plan: Plan) -> Request {
    request.constant(plan.qp).at_most(plan.limit)
}

fn rate(bitrate: u64, frame_rate: u32) -> Rate {
    Rate {
        bitrate,
        buffer: VIRTUAL_BUFFER,
        min_qp: LOWEST_QP,
        max_qp: HIGHEST_QP,
        intra_burst: INTRA_BURST,
        predicted_burst: Duration::from_secs_f64(PREDICTED_FRAMES / f64::from(frame_rate.max(1))),
    }
}
