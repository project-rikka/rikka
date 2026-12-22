use std::collections::VecDeque;
use std::ptr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ash::vk;
use rikka_annexb::NalSyntax;
use rikka_dmabuf_convert::{Converter, Imported};
use rikka_gpu::{DmabufSpec, Gpu, VideoFormat};

use crate::Codec;
use crate::capabilities::Capabilities;
use crate::convert::Target;
use crate::device::VideoDevice;
use crate::error::{Error, Result};
use crate::picture::Dpb;
use crate::profile::Profile;
use crate::ring::Ring;
use crate::session::{Session, SessionRequest};
use crate::slot::{Flight, Slot, SlotRequest};
use crate::syntax::{Layout, Plan, RateChain, RateSettings, Syntax};

const HEAVY_SAMPLE_RATE: u64 = 2560 * 1440 * 60 * 3 / 2;
const QP_PER_OCTAVE: f64 = 6.0;
const SMALLEST_RAISE: u8 = 2;
const MOST_RETRIES: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rate {
    pub bitrate: u64,
    pub buffer: Duration,
    pub min_qp: u8,
    pub max_qp: u8,
    pub intra_burst: Duration,
    pub predicted_burst: Duration,
}

impl Default for Rate {
    fn default() -> Rate {
        Rate {
            bitrate: 10_000_000,
            buffer: Duration::from_millis(100),
            min_qp: 0,
            max_qp: 51,
            intra_burst: Duration::from_millis(250),
            predicted_burst: Duration::from_millis(50),
        }
    }
}

/// What the encoder spends its time on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Effort {
    /// Smaller pictures, for as long as the frame rate allows.
    #[default]
    Thorough,
    /// Every picture done as soon as possible, for a few percent more bytes.
    Quick,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    Rate,
    Constant(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    reference: Option<u32>,
    quality: Quality,
    limit: Option<usize>,
}

impl Request {
    #[must_use]
    pub fn intra() -> Request {
        Request {
            reference: None,
            quality: Quality::Rate,
            limit: None,
        }
    }

    #[must_use]
    pub fn predicted(reference: u32) -> Request {
        Request {
            reference: Some(reference),
            ..Request::intra()
        }
    }

    #[must_use]
    pub fn constant(self, qp: u8) -> Request {
        Request {
            quality: Quality::Constant(qp),
            ..self
        }
    }

    #[must_use]
    pub fn at_most(self, bytes: usize) -> Request {
        Request {
            limit: Some(bytes.max(1)),
            ..self
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Encoded {
    pub frame: u32,
    pub reference: u32,
    pub intra: bool,
    pub qp: Option<u8>,
    pub data: Vec<u8>,
    pub took: Duration,
}

#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub struct Pending {
    ticket: u64,
    frame: u32,
}

impl Pending {
    #[must_use]
    pub fn frame(&self) -> u32 {
        self.frame
    }
}

impl std::fmt::Debug for Encoded {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Encoded")
            .field("frame", &self.frame)
            .field("reference", &self.reference)
            .field("intra", &self.intra)
            .field("qp", &self.qp)
            .field("bytes", &self.data.len())
            .field("took", &self.took)
            .finish()
    }
}

#[derive(Debug)]
#[must_use]
pub struct EncoderBuilder<'a> {
    gpu: &'a Gpu,
    codec: Codec,
    format: VideoFormat,
    width: u32,
    height: u32,
    frame_rate: u32,
    references: u8,
    in_flight: u8,
    rate: Rate,
    effort: Effort,
}

impl EncoderBuilder<'_> {
    pub fn effort(self, effort: Effort) -> Self {
        EncoderBuilder { effort, ..self }
    }

    /// How the coded pictures store their samples; 4:2:0 8-bit unless told otherwise.
    pub fn format(self, format: VideoFormat) -> Self {
        EncoderBuilder { format, ..self }
    }

    pub fn in_flight(self, pictures: u8) -> Self {
        EncoderBuilder {
            in_flight: pictures.max(1),
            ..self
        }
    }

    pub fn frame_rate(self, frame_rate: u32) -> Self {
        EncoderBuilder {
            frame_rate: frame_rate.max(1),
            ..self
        }
    }

    pub fn references(self, references: u8) -> Self {
        EncoderBuilder {
            references: references.max(1),
            ..self
        }
    }

    pub fn rate(self, rate: Rate) -> Self {
        EncoderBuilder { rate, ..self }
    }

    pub fn build(self) -> Result<Encoder> {
        Encoder::open(self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Applied {
    mode: vk::VideoEncodeRateControlModeFlagsKHR,
    rate: Rate,
    frame_rate: u32,
}

pub struct Encoder {
    codec: Codec,
    format: VideoFormat,
    picture: vk::Extent2D,
    coded: vk::Extent2D,
    frame_rate: u32,
    capabilities: Capabilities,
    syntax: Syntax,
    ring: Ring,
    rate: Rate,
    rated_mode: vk::VideoEncodeRateControlModeFlagsKHR,
    applied: Option<Applied>,
    quality: u32,
    references_ready: bool,
    converter: Converter,
    timeline: vk::Semaphore,
    timeline_value: u64,
    commands: vk::CommandPool,
    queries: vk::QueryPool,
    slots: Vec<Slot>,
    submitted: u64,
    finished: VecDeque<(u64, Result<Encoded>)>,
    dpb: Dpb,
    session: Session,
    profile: Profile,
    name: String,
    device: Arc<VideoDevice>,
}

unsafe impl Send for Encoder {}

impl Encoder {
    pub fn builder(gpu: &Gpu, codec: Codec, width: u32, height: u32) -> EncoderBuilder<'_> {
        EncoderBuilder {
            gpu,
            codec,
            format: VideoFormat::default(),
            width,
            height,
            frame_rate: 60,
            references: Syntax::most_references(codec),
            in_flight: 1,
            rate: Rate::default(),
            effort: Effort::default(),
        }
    }

    pub fn supports(gpu: &Gpu, codec: Codec, format: VideoFormat) -> bool {
        let Ok(device) = VideoDevice::open(gpu) else {
            return false;
        };
        Profile::negotiate(&device, codec, format).is_ok()
    }

    fn open(builder: EncoderBuilder<'_>) -> Result<Encoder> {
        let device = VideoDevice::open(builder.gpu)?;
        let (profile, capabilities) = Profile::negotiate(&device, builder.codec, builder.format)?;
        let picture = vk::Extent2D {
            width: builder.width & !1,
            height: builder.height & !1,
        };
        let coded = Syntax::coded(builder.codec, picture.width, picture.height, &capabilities);
        if coded.width > capabilities.max_extent.width
            || coded.height > capabilities.max_extent.height
            || coded.width < capabilities.min_extent.width
            || coded.height < capabilities.min_extent.height
        {
            return Err(Error::Unsupported(format!(
                "{} pictures of {}x{}",
                builder.codec, picture.width, picture.height
            )));
        }
        let slots_cap = capabilities.dpb_slots.saturating_sub(1).max(1);
        let references = u32::from(builder.references)
            .min(slots_cap)
            .min(u32::from(Syntax::most_references(builder.codec))) as u8;
        let layout = Layout {
            picture,
            coded,
            references,
            frame_rate: builder.frame_rate,
            format: builder.format,
        };
        let syntax = Syntax::new(layout, &capabilities);
        let sample_rate =
            builder.format.samples(coded.width, coded.height) * u64::from(builder.frame_rate);
        let quality = match builder.effort {
            Effort::Quick => 0,
            Effort::Thorough if sample_rate > HEAVY_SAMPLE_RATE => {
                (capabilities.quality_levels - 1) / 3
            }
            Effort::Thorough => (capabilities.quality_levels - 1) / 2,
        };
        let session = Session::new(
            &device,
            &SessionRequest {
                profile: &profile,
                capabilities: &capabilities,
                syntax: &syntax,
                coded,
                slots: u32::from(references) + 1,
                quality,
            },
        )?;
        let dpb = Dpb::new(
            &device,
            &capabilities,
            &profile,
            coded,
            u32::from(references) + 1,
        )?;
        let converter = Converter::new(builder.gpu.compute()?)?;
        let rated_mode = [
            vk::VideoEncodeRateControlModeFlagsKHR::CBR,
            vk::VideoEncodeRateControlModeFlagsKHR::VBR,
        ]
        .into_iter()
        .find(|mode| capabilities.rate_modes.contains(*mode))
        .unwrap_or(vk::VideoEncodeRateControlModeFlagsKHR::DEFAULT);
        let name = format!("{} (Vulkan Video {})", device.name, builder.codec);
        let mut encoder = Encoder {
            codec: builder.codec,
            format: builder.format,
            picture,
            coded,
            frame_rate: builder.frame_rate,
            ring: Ring::new(references),
            rate: builder.rate,
            rated_mode,
            applied: None,
            quality,
            references_ready: false,
            converter,
            timeline: vk::Semaphore::null(),
            timeline_value: 0,
            commands: vk::CommandPool::null(),
            queries: vk::QueryPool::null(),
            slots: Vec::new(),
            submitted: 0,
            finished: VecDeque::new(),
            dpb,
            session,
            profile,
            capabilities,
            syntax,
            name,
            device,
        };
        encoder.create_objects(u32::from(builder.in_flight))?;
        tracing::info!(
            encoder = encoder.name,
            format = %builder.format,
            width = picture.width,
            height = picture.height,
            frame_rate = builder.frame_rate,
            references,
            in_flight = builder.in_flight,
            quality,
            "opened a Vulkan Video encoder"
        );
        Ok(encoder)
    }

    fn create_objects(&mut self, in_flight: u32) -> Result<()> {
        let device = &self.device.device;
        let mut timeline_type = vk::SemaphoreTypeCreateInfo::default()
            .semaphore_type(vk::SemaphoreType::TIMELINE)
            .initial_value(0);
        let semaphore = vk::SemaphoreCreateInfo::default().push_next(&mut timeline_type);
        self.timeline = unsafe { device.create_semaphore(&semaphore, None) }?;
        let pool = vk::CommandPoolCreateInfo::default()
            .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER)
            .queue_family_index(self.device.encode_family);
        self.commands = unsafe { device.create_command_pool(&pool, None) }?;
        let allocate = vk::CommandBufferAllocateInfo::default()
            .command_pool(self.commands)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(in_flight);
        let commands = unsafe { device.allocate_command_buffers(&allocate) }?;
        let mut feedback = vk::QueryPoolVideoEncodeFeedbackCreateInfoKHR::default()
            .encode_feedback_flags(
                vk::VideoEncodeFeedbackFlagsKHR::BITSTREAM_BUFFER_OFFSET
                    | vk::VideoEncodeFeedbackFlagsKHR::BITSTREAM_BYTES_WRITTEN,
            );
        feedback.p_next = ptr::from_ref(self.profile.info()).cast();
        let mut queries = vk::QueryPoolCreateInfo::default()
            .query_type(vk::QueryType::VIDEO_ENCODE_FEEDBACK_KHR)
            .query_count(in_flight);
        queries.p_next = ptr::from_ref(&feedback).cast();
        self.queries = unsafe { device.create_query_pool(&queries, None) }?;
        for (query, command) in (0..in_flight).zip(commands) {
            let slot = Slot::new(
                &self.device,
                &SlotRequest {
                    profile: &self.profile,
                    capabilities: &self.capabilities,
                    format: self.format,
                    coded: self.coded,
                    command,
                    query,
                },
            )?;
            self.slots.push(slot);
        }
        Ok(())
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn codec(&self) -> Codec {
        self.codec
    }

    #[must_use]
    pub fn format(&self) -> VideoFormat {
        self.format
    }

    #[must_use]
    pub fn size(&self) -> (u32, u32) {
        (self.picture.width, self.picture.height)
    }

    #[must_use]
    pub fn frame_rate(&self) -> u32 {
        self.frame_rate
    }

    #[must_use]
    pub fn next_frame(&self) -> u32 {
        self.ring.next_frame()
    }

    #[must_use]
    pub fn parameter_sets(&self) -> &[u8] {
        &self.session.header
    }

    #[must_use]
    pub fn holds(&self, frame: u32) -> bool {
        self.ring.holds(frame)
    }

    #[must_use]
    pub fn constant_quality(&self) -> bool {
        self.capabilities
            .rate_modes
            .contains(vk::VideoEncodeRateControlModeFlagsKHR::DISABLED)
    }

    pub fn import(&self, spec: &DmabufSpec<'_>) -> Result<Imported> {
        Ok(self.converter.import(spec)?)
    }

    pub fn set_frame_rate(&mut self, frame_rate: u32) {
        self.frame_rate = frame_rate.max(1);
    }

    pub fn set_rate(&mut self, rate: Rate) {
        self.rate = rate;
    }

    pub fn encode(&mut self, source: &Imported, request: Request) -> Result<Encoded> {
        let started = Instant::now();
        let (_, highest_qp) = self.capabilities.qp_range();
        let index = self.vacate();
        let mut constant = self.constant(request.quality);
        let mut plan = self.ring.plan(request.reference, constant.map(i32::from))?;
        self.convert(index, source)?;
        let mut attempt = 0;
        loop {
            self.launch(index, &plan, self.wanted(constant), attempt > 0)?;
            self.slots[index].wait()?;
            let written = self.slots[index].written(self.queries)?.len();
            let raised = match (request.limit, constant) {
                (Some(limit), Some(qp))
                    if written > limit && attempt < MOST_RETRIES && i32::from(qp) < highest_qp =>
                {
                    let octaves = (written as f64 / limit as f64).log2();
                    let raise = ((QP_PER_OCTAVE * octaves).ceil() as u8).max(SMALLEST_RAISE);
                    Some(self.clamped(qp.saturating_add(raise)))
                }
                _ => None,
            };
            let Some(raised) = raised else {
                break;
            };
            tracing::trace!(written, ?request.limit, raised, "re-encoding a picture above its budget");
            constant = Some(raised);
            plan.qp = Some(i32::from(raised));
            attempt += 1;
        }
        let flight = self.commit(&plan, constant, started);
        self.encoded(index, flight)
    }

    pub fn submit(&mut self, source: &Imported, request: Request) -> Result<Pending> {
        if request.limit.is_some() {
            return Err(Error::Unsupported(
                "byte limits on pipelined pictures".into(),
            ));
        }
        let started = Instant::now();
        let index = self.vacate();
        let constant = self.constant(request.quality);
        let plan = self.ring.plan(request.reference, constant.map(i32::from))?;
        self.convert(index, source)?;
        self.launch(index, &plan, self.wanted(constant), false)?;
        let flight = self.commit(&plan, constant, started);
        self.slots[index].flight = Some(flight);
        Ok(Pending {
            ticket: flight.ticket,
            frame: flight.frame,
        })
    }

    pub fn collect(&mut self, pending: Pending) -> Result<Encoded> {
        if let Some(at) = self
            .finished
            .iter()
            .position(|(ticket, _)| *ticket == pending.ticket)
            && let Some((_, encoded)) = self.finished.remove(at)
        {
            return encoded;
        }
        let index = self.slot_of(pending.ticket);
        match self.slots[index]
            .flight
            .take_if(|flight| flight.ticket == pending.ticket)
        {
            Some(flight) => self.finish(index, flight),
            None => Err(Error::Collected(pending.frame)),
        }
    }

    fn slot_of(&self, ticket: u64) -> usize {
        (ticket % self.slots.len() as u64) as usize
    }

    fn vacate(&mut self) -> usize {
        let index = self.slot_of(self.submitted);
        if let Some(flight) = self.slots[index].flight.take() {
            let encoded = self.finish(index, flight);
            self.finished.push_back((flight.ticket, encoded));
        }
        index
    }

    fn clamped(&self, qp: u8) -> u8 {
        let (lowest_qp, highest_qp) = self.capabilities.qp_range();
        i32::from(qp).clamp(lowest_qp, highest_qp) as u8
    }

    fn constant(&self, quality: Quality) -> Option<u8> {
        match quality {
            Quality::Constant(qp) if self.constant_quality() => Some(self.clamped(qp)),
            _ => None,
        }
    }

    fn wanted(&self, constant: Option<u8>) -> Applied {
        Applied {
            mode: match constant {
                Some(_) => vk::VideoEncodeRateControlModeFlagsKHR::DISABLED,
                None => self.rated_mode,
            },
            rate: self.rate,
            frame_rate: self.frame_rate,
        }
    }

    fn convert(&mut self, index: usize, source: &Imported) -> Result<()> {
        self.timeline_value += 1;
        let target = Target {
            image: self.slots[index].input.image,
            format: self.format,
            surface: (self.coded.width, self.coded.height),
            signal: (self.timeline, self.timeline_value),
        };
        self.converter.convert(
            source,
            target.written(),
            self.format,
            (self.picture.width, self.picture.height),
        )?;
        Ok(())
    }

    fn launch(&mut self, index: usize, plan: &Plan, wanted: Applied, again: bool) -> Result<()> {
        self.record(index, plan, wanted, again)?;
        let slot = &self.slots[index];
        let waits = [vk::SemaphoreSubmitInfo::default()
            .semaphore(self.timeline)
            .value(self.timeline_value)
            .stage_mask(vk::PipelineStageFlags2::VIDEO_ENCODE_KHR)];
        let commands = [vk::CommandBufferSubmitInfo::default().command_buffer(slot.command)];
        let submit = vk::SubmitInfo2::default()
            .wait_semaphore_infos(&waits)
            .command_buffer_infos(&commands);
        unsafe {
            self.device
                .device
                .queue_submit2(self.device.queue, &[submit], slot.fence)?;
        }
        self.applied = Some(wanted);
        self.references_ready = true;
        Ok(())
    }

    fn commit(&mut self, plan: &Plan, qp: Option<u8>, started: Instant) -> Flight {
        let frame = self.ring.commit(plan);
        let ticket = self.submitted;
        self.submitted += 1;
        Flight {
            ticket,
            frame,
            reference: match plan.reference {
                Some(reference) => frame - plan.order + reference.order,
                None => frame,
            },
            intra: plan.intra,
            qp,
            started,
        }
    }

    fn finish(&mut self, index: usize, flight: Flight) -> Result<Encoded> {
        self.slots[index].wait()?;
        self.encoded(index, flight)
    }

    fn encoded(&self, index: usize, flight: Flight) -> Result<Encoded> {
        let bytes = self.slots[index].written(self.queries)?;
        let mut data = Vec::with_capacity(bytes.len() + self.session.header.len());
        if flight.intra {
            data.extend_from_slice(&self.session.header);
        }
        rikka_annexb::append_without_filler(bytes, nal_syntax(self.codec), &mut data);
        Ok(Encoded {
            frame: flight.frame,
            reference: flight.reference,
            intra: flight.intra,
            qp: flight.qp,
            data,
            took: flight.started.elapsed(),
        })
    }

    fn rate_parts(&self, applied: Applied) -> RateParts {
        if applied.mode == vk::VideoEncodeRateControlModeFlagsKHR::DISABLED {
            let info = vk::VideoEncodeRateControlInfoKHR::default()
                .rate_control_mode(vk::VideoEncodeRateControlModeFlagsKHR::DISABLED);
            return RateParts {
                info: Box::new(info),
                _layer: Box::new(vk::VideoEncodeRateControlLayerInfoKHR::default()),
                _codec: None,
            };
        }
        if applied.mode == vk::VideoEncodeRateControlModeFlagsKHR::DEFAULT {
            return RateParts {
                info: Box::new(
                    vk::VideoEncodeRateControlInfoKHR::default()
                        .rate_control_mode(vk::VideoEncodeRateControlModeFlagsKHR::DEFAULT),
                ),
                _layer: Box::new(vk::VideoEncodeRateControlLayerInfoKHR::default()),
                _codec: None,
            };
        }
        let rate = applied.rate;
        let (lowest, highest) = self.capabilities.qp_range();
        let bytes_for = |span: Duration| {
            ((rate.bitrate as f64 * span.as_secs_f64() / 8.0) as u64).clamp(1, u64::from(u32::MAX))
                as u32
        };
        let settings = RateSettings {
            min_qp: i32::from(rate.min_qp).clamp(lowest, highest),
            max_qp: i32::from(rate.max_qp).clamp(lowest, highest),
            max_intra_bytes: bytes_for(rate.intra_burst),
            max_predicted_bytes: bytes_for(rate.predicted_burst),
        };
        let codec = self.syntax.rate(&settings);
        let mut layer = Box::new(
            vk::VideoEncodeRateControlLayerInfoKHR::default()
                .average_bitrate(rate.bitrate.max(1))
                .max_bitrate(rate.bitrate.max(1))
                .frame_rate_numerator(applied.frame_rate)
                .frame_rate_denominator(1),
        );
        layer.p_next = codec.layer();
        let buffer = (rate.buffer.as_millis() as u32).max(1);
        let mut info = Box::new(
            vk::VideoEncodeRateControlInfoKHR::default()
                .rate_control_mode(applied.mode)
                .virtual_buffer_size_in_ms(buffer)
                .initial_virtual_buffer_size_in_ms(buffer / 2),
        );
        info.layer_count = 1;
        info.p_layers = ptr::from_ref(layer.as_ref());
        info.p_next = codec.info();
        RateParts {
            info,
            _layer: layer,
            _codec: Some(codec),
        }
    }

    fn record(&self, index: usize, plan: &Plan, wanted: Applied, again: bool) -> Result<()> {
        let device = &self.device.device;
        let slot = &self.slots[index];
        let command = slot.command;
        unsafe {
            device.reset_command_buffer(command, vk::CommandBufferResetFlags::empty())?;
            device.begin_command_buffer(
                command,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )?;
            device.cmd_reset_query_pool(command, self.queries, slot.query, 1);
        }
        let mut barriers = vec![
            vk::ImageMemoryBarrier2::default()
                .src_stage_mask(vk::PipelineStageFlags2::ALL_COMMANDS)
                .dst_stage_mask(vk::PipelineStageFlags2::VIDEO_ENCODE_KHR)
                .dst_access_mask(vk::AccessFlags2::VIDEO_ENCODE_READ_KHR)
                .old_layout(match again {
                    true => vk::ImageLayout::VIDEO_ENCODE_SRC_KHR,
                    false => vk::ImageLayout::GENERAL,
                })
                .new_layout(vk::ImageLayout::VIDEO_ENCODE_SRC_KHR)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(slot.input.image)
                .subresource_range(color_range(1)),
        ];
        let layers = match self.capabilities.separate_references {
            true => 1,
            false => self.dpb.slots.len() as u32,
        };
        let (earlier_stage, earlier_access, earlier_layout) = match self.references_ready {
            true => (
                vk::PipelineStageFlags2::VIDEO_ENCODE_KHR,
                vk::AccessFlags2::VIDEO_ENCODE_WRITE_KHR,
                vk::ImageLayout::VIDEO_ENCODE_DPB_KHR,
            ),
            false => (
                vk::PipelineStageFlags2::NONE,
                vk::AccessFlags2::NONE,
                vk::ImageLayout::UNDEFINED,
            ),
        };
        barriers.extend(self.dpb.images().map(|image| {
            vk::ImageMemoryBarrier2::default()
                .src_stage_mask(earlier_stage)
                .src_access_mask(earlier_access)
                .dst_stage_mask(vk::PipelineStageFlags2::VIDEO_ENCODE_KHR)
                .dst_access_mask(
                    vk::AccessFlags2::VIDEO_ENCODE_READ_KHR
                        | vk::AccessFlags2::VIDEO_ENCODE_WRITE_KHR,
                )
                .old_layout(earlier_layout)
                .new_layout(vk::ImageLayout::VIDEO_ENCODE_DPB_KHR)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(image)
                .subresource_range(color_range(layers))
        }));
        unsafe {
            device.cmd_pipeline_barrier2(
                command,
                &vk::DependencyInfo::default().image_memory_barriers(&barriers),
            );
        }
        let picture = self.syntax.picture(plan);
        let resource = |view: vk::ImageView| {
            vk::VideoPictureResourceInfoKHR::default()
                .coded_extent(self.coded)
                .image_view_binding(view)
        };
        let setup_slot = &self.dpb.slots[usize::from(plan.setup_slot)];
        let setup_resource = resource(setup_slot.view);
        let reference_resource = plan
            .reference
            .map(|reference| resource(self.dpb.slots[usize::from(reference.slot)].view));
        let mut bound = vec![vk::VideoReferenceSlotInfoKHR {
            slot_index: -1,
            p_picture_resource: &setup_resource,
            ..Default::default()
        }];
        if let (Some(reference), Some(resource)) = (plan.reference, &reference_resource) {
            bound.push(vk::VideoReferenceSlotInfoKHR {
                slot_index: i32::from(reference.slot),
                p_picture_resource: resource,
                ..Default::default()
            });
        }
        let current = self.applied.map(|applied| self.rate_parts(applied));
        let mut begin = vk::VideoBeginCodingInfoKHR::default()
            .video_session(self.session.session)
            .video_session_parameters(self.session.parameters)
            .reference_slots(&bound);
        if let Some(current) = &current {
            begin.p_next = ptr::from_ref(current.info.as_ref()).cast();
        }
        let fns = &self.device.queue_fns;
        unsafe { (fns.cmd_begin_video_coding_khr)(command, &begin) };
        let first = self.applied.is_none();
        if first || self.applied != Some(wanted) {
            let next = self.rate_parts(wanted);
            let mut quality =
                vk::VideoEncodeQualityLevelInfoKHR::default().quality_level(self.quality);
            quality.p_next = ptr::from_ref(next.info.as_ref()).cast();
            let (flags, chain): (_, *const std::ffi::c_void) = match first {
                true => (
                    vk::VideoCodingControlFlagsKHR::RESET
                        | vk::VideoCodingControlFlagsKHR::ENCODE_RATE_CONTROL
                        | vk::VideoCodingControlFlagsKHR::ENCODE_QUALITY_LEVEL,
                    ptr::from_ref(&quality).cast(),
                ),
                false => (
                    vk::VideoCodingControlFlagsKHR::ENCODE_RATE_CONTROL,
                    ptr::from_ref(next.info.as_ref()).cast(),
                ),
            };
            let control = vk::VideoCodingControlInfoKHR {
                p_next: chain,
                flags,
                ..Default::default()
            };
            unsafe { (fns.cmd_control_video_coding_khr)(command, &control) };
            drop(next);
        }
        let setup = vk::VideoReferenceSlotInfoKHR {
            p_next: picture.setup(),
            slot_index: i32::from(plan.setup_slot),
            p_picture_resource: &setup_resource,
            ..Default::default()
        };
        let references: Vec<vk::VideoReferenceSlotInfoKHR<'_>> =
            match (plan.reference, &reference_resource) {
                (Some(reference), Some(resource)) => vec![vk::VideoReferenceSlotInfoKHR {
                    p_next: picture.reference(),
                    slot_index: i32::from(reference.slot),
                    p_picture_resource: resource,
                    ..Default::default()
                }],
                _ => Vec::new(),
            };
        let mut encode = vk::VideoEncodeInfoKHR::default()
            .dst_buffer(slot.bitstream)
            .dst_buffer_offset(0)
            .dst_buffer_range(slot.bitstream_size)
            .src_picture_resource(resource(slot.input.views[0]))
            .setup_reference_slot(&setup)
            .reference_slots(&references);
        encode.p_next = picture.info();
        unsafe {
            device.cmd_begin_query(
                command,
                self.queries,
                slot.query,
                vk::QueryControlFlags::empty(),
            );
            (self.device.encode_fns.cmd_encode_video_khr)(command, &encode);
            device.cmd_end_query(command, self.queries, slot.query);
            (fns.cmd_end_video_coding_khr)(command, &vk::VideoEndCodingInfoKHR::default());
            device.end_command_buffer(command)?;
        }
        drop(current);
        drop(picture);
        Ok(())
    }
}

struct RateParts {
    info: Box<vk::VideoEncodeRateControlInfoKHR<'static>>,
    _layer: Box<vk::VideoEncodeRateControlLayerInfoKHR<'static>>,
    _codec: Option<Box<dyn RateChain>>,
}

fn nal_syntax(codec: Codec) -> NalSyntax {
    match codec {
        Codec::H264 => NalSyntax::H264,
        Codec::H265 => NalSyntax::H265,
    }
}

fn color_range(layers: u32) -> vk::ImageSubresourceRange {
    vk::ImageSubresourceRange {
        aspect_mask: vk::ImageAspectFlags::COLOR,
        base_mip_level: 0,
        level_count: 1,
        base_array_layer: 0,
        layer_count: layers,
    }
}

impl std::fmt::Debug for Encoder {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Encoder")
            .field("name", &self.name)
            .field("picture", &self.picture)
            .field("coded", &self.coded)
            .finish_non_exhaustive()
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        let device = &self.device.device;
        unsafe {
            if let Err(error) = device.queue_wait_idle(self.device.queue) {
                tracing::warn!("the encode queue did not settle: {error}");
            }
            device.destroy_query_pool(self.queries, None);
            device.destroy_command_pool(self.commands, None);
            device.destroy_semaphore(self.timeline, None);
        }
    }
}
