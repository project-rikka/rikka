use futures_util::StreamExt;
use futures_util::stream::{self, BoxStream};
use rikka_ui::{Axis, Element};

use crate::indicators::{Kind, Shelf};

pub(crate) trait Indicator {
    fn kind(&self) -> Kind;

    fn changes(&self) -> BoxStream<'static, ()> {
        stream::empty().boxed()
    }

    fn mark(&self, axis: Axis) -> Option<Element>;

    fn panel(&self, shelf: &Shelf) -> Element;

    fn samples_vitals(&self) -> bool {
        false
    }

    fn on_open(&self) {}

    fn tick(&self) {}
}
