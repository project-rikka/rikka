use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender as Orders, channel};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use modeler_paint::{Brush, Easel, Mode, Patch, Sheet, Spot, Surface, surface};
use modeler_view::{Backdrop, Piece, Workpiece};
use rikka_app::Sender;
use rikka_app::prelude::*;
use rikka_picture::SharedGpu;
use rikka_rk3d::{Document, ElementRef, Key, TextureSlot};

use crate::modeler::Modeler;
use crate::tool::Tool;

const GPU_WAIT: Duration = Duration::from_secs(10);

/// What is painted on.
#[derive(Clone, Debug)]
pub(crate) struct Commission {
    pub(crate) document: Arc<Document>,
    pub(crate) material: ElementRef,
    pub(crate) uv: Option<Key>,
    pub(crate) slot: TextureSlot,
    /// The layer to draw on. Without one the painting is only looked at.
    pub(crate) layer: Option<Key>,
    /// Tells this commission's answers from those of others.
    pub(crate) mark: Arc<()>,
}

/// Everything the window shows of a painting.
pub(crate) struct Hung {
    pub(crate) surface: Arc<Surface>,
    pub(crate) body: Workpiece,
    pub(crate) map: Workpiece,
    pub(crate) picture: Option<Arc<Backdrop>>,
}

pub(crate) enum Order {
    PutUp(Commission),
    TakeDown,
    Begin(Brush),
    Dab(Vec<(Spot, f32)>),
    Finish,
    Cancel,
    Fill(Brush, Option<Spot>),
    Pick(Spot),
}

impl Order {
    /// Whether the painter answers with a [`Stroke`], or with none when nothing changed.
    pub(crate) fn makes_stroke(&self) -> bool {
        matches!(self, Order::Finish | Order::Fill(..))
    }
}

/// A finished stroke.
pub(crate) struct Stroke {
    pub(crate) tool: Tool,
    pub(crate) sheet: Sheet,
}

/// A thread that paints, so that no stroke holds the window up. Dropping it waits until the
/// thread has given the GPU back.
pub(crate) struct Atelier {
    orders: Option<Orders<Order>>,
    thread: Option<JoinHandle<()>>,
}

struct Painter {
    sender: Sender<Modeler>,
    easel: Option<Easel>,
    mark: Arc<()>,
    /// What the stroke under way does.
    tool: Tool,
}

impl Atelier {
    pub(crate) fn open(sender: Sender<Modeler>) -> std::io::Result<Atelier> {
        let (orders, received) = channel();
        let thread = thread::Builder::new()
            .name("modeler-painter".to_owned())
            .spawn(move || {
                let painter = Painter {
                    sender,
                    easel: None,
                    mark: Arc::new(()),
                    tool: Tool::Brush,
                };
                painter.work(&received);
            })?;
        Ok(Atelier {
            orders: Some(orders),
            thread: Some(thread),
        })
    }

    pub(crate) fn order(&self, order: Order) {
        let orders = self.orders.as_ref();
        if orders.is_none_or(|orders| orders.send(order).is_err()) {
            tracing::error!("the painter's thread has ended");
        }
    }
}

impl Drop for Atelier {
    fn drop(&mut self) {
        self.orders = None;
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            tracing::error!("the painter's thread panicked");
        }
    }
}

/// The next order, together with those that directly follow and only add to it or replace it.
fn gathered(mut order: Order, orders: &Receiver<Order>) -> (Order, Option<Order>) {
    if !matches!(order, Order::Dab(_) | Order::PutUp(_)) {
        return (order, None);
    }
    while let Ok(next) = orders.try_recv() {
        match (&mut order, next) {
            (Order::Dab(dabs), Order::Dab(more)) => dabs.extend(more),
            (Order::PutUp(commission), Order::PutUp(newer)) => *commission = newer,
            (_, next) => return (order, Some(next)),
        }
    }
    (order, None)
}

impl Painter {
    fn work(mut self, orders: &Receiver<Order>) {
        let mut waiting = None;
        while let Some(order) = waiting.take().or_else(|| orders.recv().ok()) {
            let (order, next) = gathered(order, orders);
            waiting = next;
            let makes_stroke = order.makes_stroke();
            let done = catch_unwind(AssertUnwindSafe(|| self.carry_out(order)));
            let done = done.unwrap_or_else(|_| {
                self.easel = None;
                Err("painting failed inside Modeler".to_owned())
            });
            let mark = Arc::clone(&self.mark);
            match done {
                Ok(stroke) if makes_stroke => {
                    self.tell(move |modeler| modeler.take_stroke(&mark, stroke));
                }
                Ok(_) => {}
                Err(reason) => self.tell(move |modeler| {
                    modeler.tell(tr!("modeler.refused", reason = reason.as_str()));
                    if makes_stroke {
                        modeler.take_stroke(&mark, None);
                    }
                }),
            }
        }
    }

    fn tell(&self, told: impl FnOnce(&mut Modeler) + Send + 'static) {
        let _ = self.sender.send(told);
    }

    /// Tells the window something about the painting it still shows.
    fn report(&self, told: impl FnOnce(&mut Modeler) + Send + 'static) {
        let mark = Arc::clone(&self.mark);
        self.tell(move |modeler| match modeler.is_painting_of(&mark) {
            true => told(modeler),
            false => skip_view(),
        });
    }

    fn show(&self, patches: Vec<Patch>) {
        if patches.is_empty() {
            return;
        }
        let pieces = patches.into_iter().map(|patch| {
            Arc::new(Piece {
                origin: patch.area.origin,
                extent: patch.area.extent,
                rgba: patch.rgba,
            })
        });
        let pieces: Vec<Arc<Piece>> = pieces.collect();
        self.report(move |modeler| modeler.touch_up(&pieces));
    }

    fn put_up(&mut self, commission: &Commission) -> Result<(), String> {
        let Commission {
            document,
            material,
            uv,
            slot,
            layer,
            ..
        } = commission;
        if let Some(layer) = layer {
            let compute = SharedGpu::compute(GPU_WAIT).ok_or("there is no GPU to paint with")?;
            self.easel = Some(Easel::new(&compute, document, material, layer, *slot)?);
        }
        let (surface, picture) = match &self.easel {
            Some(easel) => {
                let picture = Backdrop::square(easel.size(), easel.picture());
                (easel.surface(), Some(picture))
            }
            None => (
                surface(document, material, uv.clone())?,
                Backdrop::image(document, material, *slot)?,
            ),
        };
        let hung = Hung {
            surface: Arc::new(surface),
            body: Workpiece::painted(document, material, uv.as_ref()),
            map: Workpiece::map(document, material, uv.as_ref()),
            picture: picture.map(Arc::new),
        };
        self.report(move |modeler| modeler.hang_painting(hung));
        Ok(())
    }

    fn on_easel(
        &mut self,
        work: impl FnOnce(&mut Easel) -> Result<Vec<Patch>, String>,
    ) -> Result<(), String> {
        if let Some(easel) = &mut self.easel {
            let patches = work(easel)?;
            self.show(patches);
        }
        Ok(())
    }

    fn finished(&mut self, tool: Tool) -> Option<Stroke> {
        let sheet = self.easel.as_mut()?.finish()?;
        Some(Stroke { tool, sheet })
    }

    fn carry_out(&mut self, order: Order) -> Result<Option<Stroke>, String> {
        match order {
            Order::PutUp(commission) => {
                self.easel = None;
                self.mark = Arc::clone(&commission.mark);
                if let Err(reason) = self.put_up(&commission) {
                    self.easel = None;
                    self.report(Modeler::leave_painting);
                    return Err(reason);
                }
            }
            Order::TakeDown => self.easel = None,
            Order::Begin(brush) => {
                self.tool = match brush.mode {
                    Mode::Paint => Tool::Brush,
                    Mode::Erase => Tool::Eraser,
                };
                if let Some(easel) = &mut self.easel {
                    easel.begin(brush);
                }
            }
            Order::Dab(dabs) => self.on_easel(|easel| easel.dab(&dabs))?,
            Order::Cancel => self.on_easel(Easel::cancel)?,
            Order::Finish => return Ok(self.finished(self.tool)),
            Order::Fill(brush, spot) => {
                self.on_easel(|easel| easel.fill(brush, spot.as_ref()))?;
                return Ok(self.finished(Tool::Fill));
            }
            Order::Pick(spot) => {
                let easel = self.easel.as_ref();
                if let Some(color) = easel.and_then(|easel| easel.color_at(&spot)) {
                    self.report(move |modeler| modeler.take_color(color));
                }
            }
        }
        Ok(None)
    }
}
