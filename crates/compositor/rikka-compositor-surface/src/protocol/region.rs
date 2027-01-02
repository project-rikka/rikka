use std::rc::Rc;

use rikka_compositor_geometry::{Logical, Point, Rect, Region, Size};
use rikka_compositor_protocols::wl_region::{Request, WlRegion};
use rikka_compositor_server::units_of;
use slotmap::SlotMap;

use crate::host::SurfaceHost;
use crate::ids::RegionId;

pub(crate) fn request<S: SurfaceHost>(state: &mut S, region: WlRegion, request: Request) {
    let Some(id) = region.key::<RegionId>() else {
        return;
    };
    let units = units_of(&region);
    let Some(target) = state.surfaces().objects.regions.get_mut(id) else {
        return;
    };
    match request {
        Request::Destroy => {}
        Request::Add {
            x,
            y,
            width,
            height,
        } => {
            if let Some(rect) =
                client_rect(x, y, width, height).and_then(|rect| logical(rect, units))
            {
                Rc::make_mut(target).add(rect);
            }
        }
        Request::Subtract {
            x,
            y,
            width,
            height,
        } => {
            if let Some(rect) =
                client_rect(x, y, width, height).and_then(|rect| logical(rect, units))
            {
                Rc::make_mut(target).subtract(rect);
            }
        }
    }
}

pub(crate) fn destroyed<S: SurfaceHost>(state: &mut S, region: WlRegion) {
    if let Some(id) = region.key::<RegionId>() {
        state.surfaces().objects.regions.remove(id);
    }
}

pub(super) fn client_rect<S>(x: i32, y: i32, width: i32, height: i32) -> Option<Rect<i32, S>> {
    (width > 0 && height > 0).then(|| Rect::new(Point::new(x, y), Size::new(width, height)))
}

fn logical(rect: Rect<i32, Logical>, units: f64) -> Option<Rect<i32, Logical>> {
    if units == 1.0 {
        return Some(rect);
    }
    let edge = |at: Point<i32, Logical>| at.to_f64().downscale(units).nearest();
    let (start, end) = (edge(rect.loc), edge(rect.loc + rect.size));
    (end.x > start.x && end.y > start.y).then(|| Rect::from_extremities(start, end))
}

pub(crate) fn snapshot(
    regions: &SlotMap<RegionId, Rc<Region<Logical>>>,
    region: &WlRegion,
) -> Rc<Region<Logical>> {
    region
        .key::<RegionId>()
        .and_then(|id| regions.get(id))
        .cloned()
        .unwrap_or_default()
}
