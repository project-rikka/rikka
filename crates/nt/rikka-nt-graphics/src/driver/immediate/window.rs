use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::Arc;

use rikka_nt_video::{Conversion, Light, Placement, Space, Tuning, Turn};
use rikka_sync::{Condvar, Mutex};
use rikka_vulkan::vk;

use super::bound::Dirty;
use super::context::Context;
use super::hazards::{Phase, Use};
use super::recorder::{Recorder, Recording};
use super::resource::Resource;
use crate::composition::{Original, Shown, Update};
use crate::driver::area_of;
use crate::gpu::{Device, Error, HeapRoom, LateView, Timeline};
use crate::swapchain::{self, Pending, Place};
use crate::video::{Blend, Format, IMAGES_OF_SIDE, Layer, Processor, Side};

const MOST_AHEAD: usize = 2;

#[derive(Debug, Default)]
pub(in crate::driver) struct Lead {
    count: Mutex<usize>,
    changed: Condvar,
    drawn: Mutex<VecDeque<u64>>,
}

impl Lead {
    fn enter(&self) {
        let count = self.count.lock();
        *self.changed.wait_while(count, |count| *count >= MOST_AHEAD) += 1;
    }

    fn queue(&self, timeline: &Timeline, count: u64) {
        const MOST_QUEUED: usize = 2;
        let mut drawn = self.drawn.lock();
        drawn.push_back(count);
        if drawn.len() > MOST_QUEUED
            && let Some(count) = drawn.pop_front()
        {
            timeline.wait(count);
        }
    }

    fn leave(&self) {
        *self.count.lock() -= 1;
        self.changed.notify_one();
    }
}

#[derive(Clone, Copy)]
pub(in crate::driver) struct Picture {
    pub(in crate::driver) owner: &'static dyn Presents,
    pub(in crate::driver) resource: &'static Resource,
    pub(in crate::driver) layer: u32,
    pub(in crate::driver) film: Option<(&'static Side, Space)>,
}

pub(in crate::driver) trait Presents: Sync {
    fn show(&self, picture: Picture, shown: Shown);

    fn update(&self, _picture: Picture, updates: Vec<Update>) {
        tracing::warn!("visuals cannot show what this device draws");
        updates.iter().for_each(Update::finish);
    }
}

thread_local! {
    static PRESENTED: RefCell<Vec<Picture>> = const { RefCell::new(Vec::new()) };
}

pub(in crate::driver) fn present<T>(pictures: Vec<Picture>, call: impl FnOnce() -> T) -> T {
    PRESENTED.set(pictures);
    let answer = crate::pace::measured(call);
    PRESENTED.take();
    answer
}

pub(crate) fn update_presented(updates: Vec<(usize, Update)>) {
    let mut rest = updates;
    for (index, picture) in PRESENTED.take().into_iter().enumerate() {
        let own: Vec<_> = rest
            .extract_if(.., |(number, _)| *number == index)
            .collect();
        let own = own.into_iter().map(|(_, update)| update).collect();
        picture.owner.update(picture, own);
    }
    rest.iter().for_each(|(_, update)| update.finish());
}

pub(crate) fn show_presented(shown: Shown) {
    match PRESENTED.with_borrow(|pictures| pictures.first().copied()) {
        Some(picture) => picture.owner.show(picture, shown),
        None => tracing::debug!(?shown.to, "nothing to present"),
    }
}

pub(in crate::driver) fn show<R: Recording>(
    recorder: &Recorder<R>,
    lead: &Arc<Lead>,
    picture: Picture,
    shown: Shown,
) {
    lead.enter();
    let lead = lead.clone();
    recorder.post(move |recording| {
        let context = recording.context();
        let presented = copy_to_window(context, picture, &shown);
        lead.queue(&context.timeline, context.timeline.submitted());
        lead.leave();
        if let Some((fence, value)) = shown.freed()
            && let Err(status) = crate::fences::signal(&fence, value)
        {
            tracing::warn!(%status, "failed to free picture");
        }
        shown.finish();
        presented
    });
    recorder.hand_over();
}

pub(in crate::driver) fn update<R: Recording>(
    recorder: &Recorder<R>,
    picture: Picture,
    updates: Vec<Update>,
) {
    recorder.post(move |recording| {
        let copied = copy_updates(recording.context(), picture, &updates);
        updates.iter().for_each(Update::finish);
        copied
    });
    recorder.hand_over();
}

fn copy_updates(context: &mut Context, picture: Picture, updates: &[Update]) -> Result<(), Error> {
    let resource = picture.resource;
    let (Some(texture), Some(image)) = (resource.texture(), resource.image()) else {
        return Ok(());
    };
    let original = Original {
        image,
        layer: picture.layer,
        format: texture.format.raw,
        extent: vk::Extent2D {
            width: texture.extent.width,
            height: texture.extent.height,
        },
    };
    let device = context.device;
    let commands = context.transfer(&[(resource, false)])?;
    for update in updates {
        update.copy(device, commands, &original)?;
    }
    let count = context.submit(&[], &[])?;
    for update in updates {
        update.written_in(&context.timeline, count);
    }
    Ok(())
}

fn draw_film(
    device: &Device,
    commands: vk::CommandBuffer,
    room: &HeapRoom,
    (from, space): (&Side, Space),
    place: Place,
    shown: &Shown,
    pending: &Pending,
) -> Result<(), Error> {
    const BGRA: u32 = 87;
    const NOT_KNOWN: Error = Error::Call(vk::Result::ERROR_FORMAT_NOT_SUPPORTED);
    let processor = Processor::of(device)?;
    let vk::Extent2D { width, height } = pending.extent;
    let format = Format::from_number(BGRA).ok_or(NOT_KNOWN)?;
    let to = Side::of(format, [width, height], vec![LateView::of(pending.view)]);
    let conversion = Conversion::new(
        (space, from.format.depth),
        (Space::from_flags(0, false), format.depth),
        &Tuning::default(),
        Light::default(),
    );
    let layer = |place: &Place| Layer {
        from,
        conversion,
        placement: Placement {
            size: from.size.map(|side| side as f32),
            source: place.source.map(|edge| edge as f32),
            target: place.target.map(|edge| edge as f32),
            turn: Turn::None,
            mirrors: [false; 2],
        },
        clip: area_of(place.target),
        blend: Blend::ReplaceAll,
        opacity: 1.0,
        has_alpha: false,
        key: None,
        field: None,
        is_top_left: [false; 2],
    };
    let mut drawn = Ok(());
    swapchain::paint_into(
        &device.raw,
        commands,
        place,
        &shown.changes,
        pending,
        device.family,
        swapchain::DRAWING,
        |places| {
            let layers: Vec<_> = places.iter().map(layer).collect();
            drawn = processor.record(device, commands, &to, None, &layers, room);
        },
    );
    drawn
}

fn copy_to_window(
    context: &mut Context,
    Picture {
        resource,
        layer,
        film,
        ..
    }: Picture,
    shown: &Shown,
) -> Result<(), Error> {
    let (Some(texture), Some(source)) = (resource.texture(), resource.image()) else {
        return Ok(());
    };
    let [width, height] = texture.size(0);
    let extent = vk::Extent2D { width, height };
    let device = context.device;
    let (extent, place) = shown.placement.map_or_else(
        || (extent, Place::whole(extent)),
        |placement| placement.settle(extent),
    );
    let coloring = shown.coloring(texture.format.raw);
    let has_alpha = shown.has_alpha && texture.has_alpha;
    let pending = swapchain::begin_with(device, shown.to, extent, coloring, has_alpha)?;
    let Some(pending) = pending else {
        return context.submit(&[], &[]).map(drop);
    };
    let covered = shown.placement.and_then(|placement| placement.covered());
    swapchain::cover(shown.to, covered);
    {
        let phase = if film.is_some() {
            Phase::Pixels
        } else {
            Phase::Transfers
        };
        let commands = context.use_alone(&[Use::reading(resource, phase)])?;
        if let Some(film) = film {
            let room = context.heap_room(IMAGES_OF_SIDE)?;
            draw_film(device, commands, &room, film, place, shown, &pending)?;
            context.dirty = Dirty::ALL;
        } else {
            swapchain::copy_into(
                &device.raw,
                commands,
                (source, layer),
                place,
                &shown.changes,
                &pending,
                device.family,
            );
        }
        let signals = [vk::SemaphoreSubmitInfo::default()
            .semaphore(pending.finished)
            .stage_mask(vk::PipelineStageFlags2::ALL_COMMANDS)];
        let count = context.submit(&[], &signals)?;
        if let Some(frame) = shown.frame {
            frame.hand_over(context.timeline.clone(), count);
        }
    }
    swapchain::show(device, shown, &pending)
}
