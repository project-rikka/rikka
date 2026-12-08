use browser_devtools::Configuration;
use rikka_app::prelude::*;

use crate::toolbox::Toolbox;
use crate::widgets::{glyph, toggle};

const MIN_EXTENT: u32 = 50;
const MAX_EXTENT: u32 = 9999;
const IPHONE: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Mobile/15E148 Safari/604.1";
const ANDROID: &str = "Mozilla/5.0 (Linux; Android 14; Pixel 7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Mobile Safari/537.36";
const IPAD: &str = "Mozilla/5.0 (iPad; CPU OS 17_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Mobile/15E148 Safari/604.1";
const ANDROID_TABLET: &str = "Mozilla/5.0 (Linux; Android 13; SM-T870) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";

#[derive(Clone, Copy, Debug, PartialEq)]
struct Device {
    name: &'static str,
    width: u32,
    height: u32,
    dppx: f64,
    touch: bool,
    user_agent: Option<&'static str>,
}

const DEVICES: [Device; 12] = [
    Device {
        name: "iPhone SE",
        width: 375,
        height: 667,
        dppx: 2.0,
        touch: true,
        user_agent: Some(IPHONE),
    },
    Device {
        name: "iPhone 12/13 Pro",
        width: 390,
        height: 844,
        dppx: 3.0,
        touch: true,
        user_agent: Some(IPHONE),
    },
    Device {
        name: "iPhone 14 Pro Max",
        width: 430,
        height: 932,
        dppx: 3.0,
        touch: true,
        user_agent: Some(IPHONE),
    },
    Device {
        name: "Pixel 7",
        width: 412,
        height: 915,
        dppx: 2.625,
        touch: true,
        user_agent: Some(ANDROID),
    },
    Device {
        name: "Galaxy S20 Ultra",
        width: 412,
        height: 915,
        dppx: 3.5,
        touch: true,
        user_agent: Some(ANDROID),
    },
    Device {
        name: "Galaxy Fold",
        width: 280,
        height: 653,
        dppx: 3.0,
        touch: true,
        user_agent: Some(ANDROID),
    },
    Device {
        name: "iPad",
        width: 810,
        height: 1080,
        dppx: 2.0,
        touch: true,
        user_agent: Some(IPAD),
    },
    Device {
        name: "iPad Pro 12.9\"",
        width: 1024,
        height: 1366,
        dppx: 2.0,
        touch: true,
        user_agent: Some(IPAD),
    },
    Device {
        name: "Galaxy Tab S7",
        width: 800,
        height: 1280,
        dppx: 2.0,
        touch: true,
        user_agent: Some(ANDROID_TABLET),
    },
    Device {
        name: "Laptop",
        width: 1366,
        height: 768,
        dppx: 1.0,
        touch: false,
        user_agent: None,
    },
    Device {
        name: "Laptop HiDPI",
        width: 1440,
        height: 900,
        dppx: 2.0,
        touch: false,
        user_agent: None,
    },
    Device {
        name: "Desktop 1080p",
        width: 1920,
        height: 1080,
        dppx: 1.0,
        touch: false,
        user_agent: None,
    },
];

const RATIOS: [f64; 5] = [1.0, 1.5, 2.0, 3.0, 4.0];

#[derive(State, Debug)]
pub(crate) struct ResponsiveMode {
    #[untracked]
    width_field: TextDocument,
    #[untracked]
    height_field: TextDocument,
    on: Tracked<bool>,
    device: Tracked<Option<usize>>,
    width: Tracked<u32>,
    height: Tracked<u32>,
    dppx: Tracked<f64>,
    touch: Tracked<bool>,
    user_agent: Tracked<Option<String>>,
}

impl ResponsiveMode {
    pub(crate) fn new() -> ResponsiveMode {
        ResponsiveMode {
            width_field: TextDocument::new("390"),
            height_field: TextDocument::new("844"),
            on: Tracked::new(false),
            device: Tracked::new(None),
            width: Tracked::new(390),
            height: Tracked::new(844),
            dppx: Tracked::new(1.0),
            touch: Tracked::new(false),
            user_agent: Tracked::new(None),
        }
    }

    pub(crate) fn is_on(&self) -> bool {
        *self.on
    }

    pub(crate) fn viewport(&self) -> Option<Size> {
        self.is_on()
            .then(|| Size::new(*self.width as f32, *self.height as f32))
    }

    pub(crate) fn configuration(&self) -> Configuration {
        match *self.on {
            true => Configuration {
                custom_user_agent: Some((*self.user_agent).clone().unwrap_or_default()),
                override_dppx: Some(*self.dppx),
                touch_events: Some(*self.touch),
                orientation: Some((
                    match *self.width > *self.height {
                        true => "landscape-primary".to_owned(),
                        false => "portrait-primary".to_owned(),
                    },
                    match *self.width > *self.height {
                        true => 90,
                        false => 0,
                    },
                )),
                ..Configuration::default()
            },
            false => Configuration {
                custom_user_agent: Some(String::new()),
                override_dppx: Some(0.0),
                touch_events: Some(false),
                ..Configuration::default()
            },
        }
    }

    fn set_size(&mut self, width: u32, height: u32) {
        let width = width.clamp(MIN_EXTENT, MAX_EXTENT);
        let height = height.clamp(MIN_EXTENT, MAX_EXTENT);
        self.width.set(width);
        self.height.set(height);
        self.width_field.reset(width.to_string());
        self.height_field.reset(height.to_string());
    }

    fn choose(&mut self, index: Option<usize>) {
        self.device.set(index);
        if let Some(device) = index.and_then(|index| DEVICES.get(index)) {
            self.set_size(device.width, device.height);
            self.dppx.set(device.dppx);
            self.touch.set(device.touch);
            self.user_agent.set(device.user_agent.map(str::to_owned));
        }
    }

    fn rotate(&mut self) {
        let (width, height) = (*self.width, *self.height);
        self.set_size(height, width);
    }

    fn typed(&mut self) {
        let width = self
            .width_field
            .text()
            .trim()
            .parse()
            .unwrap_or(*self.width);
        let height = self
            .height_field
            .text()
            .trim()
            .parse()
            .unwrap_or(*self.height);
        self.device.set(None);
        self.set_size(width, height);
    }
}

impl Toolbox {
    pub(crate) fn toggle_responsive(&mut self) {
        let on = !*self.responsive.on;
        self.responsive.on.set(on);
        self.apply_configuration();
    }

    fn responsive_changed(&mut self) {
        self.apply_configuration();
    }
}

pub(crate) fn responsive_bar(toolbox: &Toolbox) -> Element {
    let mode = &toolbox.responsive;
    let device = *mode.device;
    let dppx = *mode.dppx;
    let mut names: Vec<Label> = vec![tr!("devtools.responsive.custom")];
    names.extend(DEVICES.iter().map(|device| Label::from(device.name)));
    let bar = row_of([
        combo(Some(device.map_or(0, |index| index + 1)))
            .options(names)
            .control_size(ControlSize::Small)
            .on_select(|toolbox: &mut Toolbox, index: usize| {
                toolbox.responsive.choose(index.checked_sub(1));
                toolbox.responsive_changed();
            })
            .width(180.0)
            .any(),
        text_field(&mode.width_field)
            .control_size(ControlSize::Small)
            .on_submit(|toolbox: &mut Toolbox| {
                toolbox.responsive.typed();
                toolbox.responsive_changed();
            })
            .on_blur(|toolbox: &mut Toolbox| toolbox.responsive.typed())
            .width(64.0)
            .any(),
        text("×").caption().muted().any(),
        text_field(&mode.height_field)
            .control_size(ControlSize::Small)
            .on_submit(|toolbox: &mut Toolbox| {
                toolbox.responsive.typed();
                toolbox.responsive_changed();
            })
            .on_blur(|toolbox: &mut Toolbox| toolbox.responsive.typed())
            .width(64.0)
            .any(),
        glyph(MaterialSymbol::SCREEN_ROTATION)
            .on_press(|toolbox: &mut Toolbox| {
                toolbox.responsive.rotate();
                toolbox.responsive_changed();
            })
            .tooltip(tr!("devtools.responsive.rotate")),
        combo(
            RATIOS
                .iter()
                .position(|ratio| (ratio - dppx).abs() < f64::EPSILON)
                .or(Some(0)),
        )
        .options(RATIOS.map(|ratio| Label::from(format!("DPR {ratio}"))))
        .control_size(ControlSize::Small)
        .on_select(|toolbox: &mut Toolbox, index: usize| {
            if let Some(ratio) = RATIOS.get(index) {
                toolbox.responsive.dppx.set(*ratio);
                toolbox.responsive_changed();
            }
        })
        .width(100.0)
        .any(),
        toggle(MaterialSymbol::TOUCH_APP, *mode.touch)
            .on_press(|toolbox: &mut Toolbox| {
                let touch = !*toolbox.responsive.touch;
                toolbox.responsive.touch.set(touch);
                toolbox.responsive_changed();
            })
            .tooltip(tr!("devtools.responsive.touch")),
        spacer().grow(1.0).any(),
        glyph(MaterialSymbol::PHOTO_CAMERA)
            .on_press(|toolbox: &mut Toolbox| toolbox.screenshot(false))
            .tooltip(tr!("devtools.toolbox.screenshot")),
        glyph(MaterialSymbol::CLOSE)
            .on_press(|toolbox: &mut Toolbox| toolbox.toggle_responsive())
            .tooltip(tr!("devtools.responsive.close")),
    ])
    .gap(Space::TIGHT)
    .align_items(Align::Center)
    .padding(Inset::xy(Space::SNUG, Space::TIGHT))
    .fill_width();
    container(bar)
        .background(palette().surface)
        .fill_width()
        .any()
}
