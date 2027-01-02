mod driver;
pub(crate) mod objects;

use std::collections::HashMap;
use std::sync::Arc;

use rikka_nt_abi::NtStatus;
use rikka_nt_kernel::subsystem::{User, Width, set_last_error};
use rikka_nt_measures::device::{INFO_WORDS, capability, micrometres, strips};
use rikka_sync::Mutex;

use self::driver::{Arguments, Device, DriverInfo, Function, Order, Shared, ask, place};
use self::objects::{SurfaceObject, format};
use super::dc::Target;
use super::gdi;
use super::surface::{Format, Paint, RasterOperation, Surface};
use super::table::GdiObject;
use crate::geometry::{Point, Rect};

const ERROR_INVALID_HANDLE: u32 = 6;
const ERROR_PRINT_CANCELLED: u32 = 63;
const ERROR_CAN_NOT_COMPLETE: u32 = 1003;
const WHITE: u32 = 0xffff_ffff;

#[derive(Debug)]
struct Printer {
    device: Device,
    number: u64,
    handle: u64,
    surface: u64,
    info: [i32; INFO_WORDS],
    is_in_document: bool,
}

#[derive(Debug, Default)]
struct Printers {
    by_dc: HashMap<u32, Arc<Printer>>,
    last: u64,
    addresses: HashMap<u64, u64>,
}

static PRINTERS: Mutex<Option<Printers>> = Mutex::new(None);

fn with_printers<T>(use_them: impl FnOnce(&mut Printers) -> T) -> T {
    use_them(PRINTERS.lock().get_or_insert_default())
}

fn printer(dc: u32) -> Option<Arc<Printer>> {
    with_printers(|printers| printers.by_dc.get(&dc).cloned())
}

fn printer_or_error(dc: u32) -> Option<Arc<Printer>> {
    let known = printer(dc);
    if known.is_none() {
        set_last_error(ERROR_INVALID_HANDLE);
    }
    known
}

fn device_address(number: u64) -> Option<u64> {
    with_printers(|printers| printers.addresses.get(&number).copied())
}

pub(crate) fn own_device(number: u64) -> u64 {
    device_address(number).unwrap_or_default()
}

impl Printer {
    fn open(driver: User<DriverInfo>, mode: u64, handle: u64) -> Option<Self> {
        const FIRST: u64 = 0x5_0000;
        let number = with_printers(|printers| {
            printers.last += 1;
            FIRST + printers.last
        });
        let order = Order {
            driver,
            mode,
            printer: handle,
            number,
        };
        let device = Device::open(order)?;
        let info = device.shared.at::<[i32; INFO_WORDS]>(place::INFO).read();
        let address = device.address;
        with_printers(|printers| printers.addresses.insert(number, address));
        let (Ok(info), Some(surface)) = (info, device.enable_surface()) else {
            device.close();
            with_printers(|printers| printers.addresses.remove(&number));
            return None;
        };
        Some(Self {
            device,
            number,
            handle,
            surface,
            info,
            is_in_document: false,
        })
    }

    fn close(&self) {
        self.device.disable_surface();
        self.device.close();
        with_printers(|printers| printers.addresses.remove(&self.number));
    }

    fn size(&self) -> Point {
        Point {
            x: capability(&self.info, 8),
            y: capability(&self.info, 10),
        }
    }

    fn object(&self) -> Option<User<SurfaceObject>> {
        objects::locked(self.surface)
    }

    fn ask(&self, function: Function, more: impl FnOnce(Arguments) -> Arguments) -> Option<u32> {
        let object = objects::addressed(self.surface, self.device.address)?;
        let arguments = more(Arguments::default().long(object.address()));
        self.device.ask_if_there(function, arguments)
    }

    fn tell(&self, function: Function, more: impl FnOnce(Arguments) -> Arguments) -> bool {
        self.ask(function, more).is_some_and(|answer| answer != 0)
    }

    fn is_red_first(&self) -> bool {
        const PALETTE_AT: usize = 0x128;
        let palette = self.device.shared.at::<u64>(place::DEVICE + PALETTE_AT);
        palette.read().is_ok_and(objects::is_red_first)
    }

    fn give_page(&self, page: &Surface) -> bool {
        let Some(object) = self.object().and_then(|object| object.read().ok()) else {
            return false;
        };
        if !object.is_bitmap() {
            return self.give_strips(page, &object);
        }
        if !objects::is_banded(self.surface) {
            return self.fill_band(page, &object, Point::default())
                && self.tell(Function::SendPage, |arguments| arguments);
        }
        const DONE: i32 = -1;
        let start = self.device.shared.at::<Point>(place::START);
        let with_start = |arguments: Arguments| arguments.long(start.address());
        let mut goes_on = self.tell(Function::StartBanding, with_start);
        while goes_on {
            match start.read() {
                Ok(Point { x: DONE, .. }) => return true,
                Ok(band) if self.fill_band(page, &object, band) => {}
                _ => return false,
            }
            goes_on = self.tell(Function::NextBand, with_start);
        }
        false
    }

    fn fill_band(&self, page: &Surface, object: &SurfaceObject, band: Point) -> bool {
        let Some(mut surface) = object.surface() else {
            return false;
        };
        let is_red_first = self.is_red_first();
        let area = surface.bounds();
        copy_part(page, &mut surface, area, band, is_red_first);
        true
    }

    fn give_strips(&self, page: &Surface, object: &SurfaceObject) -> bool {
        const MOST_ROWS: i32 = 256;
        const SOURCE_COPY: usize = 0;
        if !self.device.has(Function::CopyBits) {
            return false;
        }
        let width = page.width;
        let is_blank = |y: i32| {
            let row = page.row32(y);
            row.is_some_and(|row| row.iter().all(|pixel| pixel & 0xff_ffff == 0xff_ffff))
        };
        let number = match object.format {
            0 => format::BITS_24,
            number => number,
        };
        let size = Point {
            x: width,
            y: MOST_ROWS,
        };
        let len = (width as usize * 4 + 4) * MOST_ROWS as usize;
        let Some(bits) = Shared::new(len) else {
            return false;
        };
        let Some(mut strip) = SurfaceObject::over(bits.address() as u64, size, number) else {
            return false;
        };
        let shared = &self.device.shared;
        let source = shared.at::<SurfaceObject>(place::SURFACE);
        let (target, start) = (shared.at::<Rect>(place::TARGET), shared.at(place::START));
        let is_red_first = self.is_red_first();
        let given = strips(page.height, MOST_ROWS, is_blank)
            .into_iter()
            .all(|(top, bottom)| {
                strip.size.y = bottom - top;
                strip.unique = 0;
                let Some(mut surface) = strip.surface() else {
                    return false;
                };
                let area = surface.bounds();
                copy_part(
                    page,
                    &mut surface,
                    area,
                    Point { x: 0, y: top },
                    is_red_first,
                );
                let is_told = source.write(strip).is_ok()
                    && target.write(Rect::new(0, top, width, bottom)).is_ok()
                    && start.write(Point::default()).is_ok();
                is_told
                    && self.tell(Function::CopyBits, |arguments| {
                        arguments
                            .long(source.address())
                            .long(SOURCE_COPY as u64)
                            .long(0)
                            .long(target.address())
                            .long(start.address())
                    })
            });
        given && self.tell(Function::SendPage, |arguments| arguments)
    }
}

fn copy_part(page: &Surface, to: &mut Surface, area: Rect, from: Point, is_red_first: bool) {
    let is_wide = to.format.bits() >= Format::Rgb24.bits();
    let whole = page.bounds();
    let mut row = vec![0; area.width().max(0) as usize];
    for y in area.top..area.bottom {
        for (x, pixel) in (area.left..area.right).zip(&mut row) {
            let at = Point {
                x: from.x + x - area.left,
                y: from.y + y - area.top,
            };
            let color = if whole.contains(at) {
                page.read(at.x, at.y)
            } else {
                WHITE
            };
            *pixel = if is_red_first && is_wide {
                let [blue, green, red, alpha] = color.to_le_bytes();
                u32::from_le_bytes([red, green, blue, alpha])
            } else {
                color
            };
        }
        to.write_row(area.left, y, &row);
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn open(
    _device: u64,
    mode: u64,
    _output: u64,
    _kind: u32,
    is_display: bool,
    _flags: u32,
    handle: u64,
    driver: User<DriverInfo>,
    to: User<u64>,
) -> u32 {
    if is_display || driver.is_null() {
        return super::contexts::open_dc();
    }
    if Width::of_process() == Width::Narrow {
        return 0;
    }
    let Some(gdi) = gdi() else {
        return 0;
    };
    let Some(printer) = Printer::open(driver, mode, handle) else {
        return 0;
    };
    let size = printer.size();
    let target = Target::Page {
        width: size.x,
        height: size.y,
    };
    let Ok(dc) = gdi.create_attended_dc(target) else {
        printer.close();
        return 0;
    };
    clear_page(dc);
    let address = printer.device.address;
    with_printers(|printers| printers.by_dc.insert(dc, Arc::new(printer)));
    if to.given().is_some_and(|to| to.write(address).is_err()) {
        close(dc);
        return 0;
    }
    dc
}

pub(crate) fn close(dc: u32) {
    let known = with_printers(|printers| printers.by_dc.remove(&dc));
    if let Some(printer) = known {
        if printer.is_in_document {
            tell_end(&printer, true);
        }
        clear_page(dc);
        printer.close();
    }
}

fn tell_end(printer: &Printer, is_aborted: bool) -> bool {
    printer.tell(Function::EndDocument, |arguments| {
        arguments.word(is_aborted.into())
    })
}

fn clear_page(dc: u32) -> Option<Arc<rikka_nt_shared::Mutex<Surface>>> {
    let gdi = gdi()?;
    let context = gdi.dc(dc)?;
    let bitmap = std::mem::take(&mut context.lock().bitmap);
    let surface = match gdi.get(bitmap) {
        Some(GdiObject::Bitmap(bitmap)) => Some(bitmap.surface),
        _ => None,
    };
    gdi.remove(bitmap);
    surface
}

fn set_in_document(dc: u32, is_in_document: bool) {
    with_printers(|printers| {
        let known = printers.by_dc.get_mut(&dc).and_then(Arc::get_mut);
        if let Some(printer) = known {
            printer.is_in_document = is_in_document;
        }
    });
}

pub(crate) fn start_document(
    dc: u32,
    document: User<[u64; 5]>,
    is_banded: User<u32>,
    job: i32,
) -> i32 {
    const FAILED: i32 = 0;
    let Some(printer) = printer_or_error(dc) else {
        return FAILED;
    };
    if job <= 0 {
        return FAILED;
    }
    let name = document.read().map_or(0, |document| document[1]);
    let is_told = printer.tell(Function::StartDocument, |arguments| {
        arguments.long(name).word(job as u32)
    });
    let has_bands = is_banded.is_null() || is_banded.write(0).is_ok();
    drop(printer);
    if !is_told || !has_bands {
        set_last_error(ERROR_PRINT_CANCELLED);
        return FAILED;
    }
    set_in_document(dc, true);
    job
}

pub(crate) fn start_page(dc: u32) -> i32 {
    const FAILED: i32 = -1;
    const DONE: i32 = 1;
    let Some((gdi, printer)) = gdi().zip(printer_or_error(dc)) else {
        return FAILED;
    };
    if !printer.is_in_document || !printer.tell(Function::StartPage, |arguments| arguments) {
        set_last_error(ERROR_CAN_NOT_COMPLETE);
        return FAILED;
    }
    let size = printer.size();
    let mut page = Surface::new(size.x, size.y, Format::Rgb32, false);
    let whole = page.bounds();
    page.fill(
        &whole,
        &whole.into(),
        &Paint::Solid(WHITE),
        RasterOperation::PATTERN_COPY,
    );
    let bitmap = super::insert_surface(page, false);
    let Some(context) = gdi.dc(dc) else {
        return FAILED;
    };
    let before = std::mem::replace(&mut context.lock().bitmap, bitmap);
    if before != 0 {
        gdi.remove(before);
    }
    DONE
}

pub(crate) fn end_page(dc: u32) -> i32 {
    const FAILED: i32 = -1;
    const DONE: i32 = 1;
    let (Some(printer), Some(page)) = (printer_or_error(dc), clear_page(dc)) else {
        return FAILED;
    };
    if printer.give_page(&page.lock()) {
        DONE
    } else {
        set_last_error(ERROR_PRINT_CANCELLED);
        FAILED
    }
}

fn end(dc: u32, is_aborted: bool) -> bool {
    let Some(printer) = printer_or_error(dc) else {
        return false;
    };
    if !printer.is_in_document {
        set_last_error(ERROR_CAN_NOT_COMPLETE);
        return false;
    }
    clear_page(dc);
    let is_told = tell_end(&printer, is_aborted);
    drop(printer);
    set_in_document(dc, false);
    is_told
}

pub(crate) fn end_document(dc: u32) -> bool {
    end(dc, false)
}

pub(crate) fn abort_document(dc: u32) -> bool {
    end(dc, true)
}

pub(crate) fn reset(
    dc: u32,
    mode: u64,
    is_banded: User<u32>,
    driver: User<DriverInfo>,
    to: User<u64>,
) -> bool {
    let (Some(gdi), Some(before)) = (gdi(), printer_or_error(dc)) else {
        return false;
    };
    let Some(mut after) = Printer::open(driver, mode, before.handle) else {
        return false;
    };
    let both = Arguments::default()
        .long(before.device.address)
        .long(after.device.address);
    if before.device.has(Function::ResetDevice) {
        ask(Function::ResetDevice, both);
    }
    after.is_in_document = before.is_in_document;
    let (size, address) = (after.size(), after.device.address);
    if let Some(context) = gdi.dc(dc) {
        context.lock().target = Target::Page {
            width: size.x,
            height: size.y,
        };
    }
    clear_page(dc);
    with_printers(|printers| printers.by_dc.insert(dc, Arc::new(after)));
    before.close();
    let has_bands = is_banded.is_null() || is_banded.write(0).is_ok();
    has_bands && to.given().is_none_or(|to| to.write(address).is_ok())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn escape(
    dc: u32,
    _name: u64,
    _name_len: i32,
    number: i32,
    len: i32,
    given: u64,
    room: i32,
    to: u64,
) -> i32 {
    let printer = printer(dc).filter(|printer| printer.device.has(Function::Escape));
    let answer = printer.and_then(|printer| {
        printer.ask(Function::Escape, |arguments| {
            arguments
                .word(number as u32)
                .word(len.max(0) as u32)
                .long(given)
                .word(room.max(0) as u32)
                .long(to)
        })
    });
    answer.map_or(0, u32::cast_signed)
}

pub(crate) fn is_aborted(_object: u64) -> bool {
    false
}

pub(crate) fn device_capability(dc: u32, index: u32) -> Option<i32> {
    Some(capability(&printer(dc)?.info, index))
}

pub(crate) fn paper(dc: u32) -> Option<[i32; 2]> {
    Some(micrometres(&printer(dc)?.info))
}

pub(crate) fn enter(
    _object: u64,
    _is_set: bool,
    before: User<u64>,
    has_changed: User<u32>,
) -> bool {
    let told = |done: Result<(), NtStatus>| done.is_ok();
    (before.is_null() || told(before.write(0)))
        && (has_changed.is_null() || told(has_changed.write(0)))
}
