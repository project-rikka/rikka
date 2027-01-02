use rikka_compositor_xwm::{XSetting, Xwm};

use super::{X11, XUnits};
use crate::context::{input_ctx, windows_ctx};
use crate::state::Compositor;

const USUAL_DPI: f64 = 96.0;
const XSETTINGS_DPI: f64 = 1024.0;

impl X11 {
    pub(crate) fn announce_scale(&mut self, cursor: (&str, u32)) {
        let units = self.units.factor();
        let result = self.command(|xwm| announce(xwm, units, cursor));
        if let Some(Err(error)) = result {
            tracing::warn!("cannot announce the scale to X11 programs: {error}");
        }
    }
}

fn announce(
    xwm: &mut Xwm,
    units: f64,
    (theme, size): (&str, u32),
) -> rikka_compositor_xwm::Result<()> {
    let whole = units.floor().max(1.0);
    let dpi = USUAL_DPI * units;
    let integer = |value: f64| XSetting::Integer(value.round() as i32);
    let cursor = f64::from(size) * units;
    xwm.set_xsettings([
        ("Xft/DPI", integer(dpi * XSETTINGS_DPI)),
        ("Gdk/WindowScalingFactor", integer(whole)),
        ("Gdk/UnscaledDPI", integer(dpi / whole * XSETTINGS_DPI)),
        ("Gtk/CursorThemeName", XSetting::String(theme.to_owned())),
        ("Gtk/CursorThemeSize", integer(cursor / whole)),
    ])?;
    xwm.set_resources(&format!(
        "Xft.dpi:\t{}\nXcursor.theme:\t{theme}\nXcursor.size:\t{}\n",
        dpi.round(),
        cursor.round(),
    ))
}

impl Compositor {
    pub(crate) fn measure_x11(&mut self) -> bool {
        let scales = self.outputs.enabled().map(|output| output.scale().factor());
        let Some(units) = XUnits::covering(scales) else {
            return false;
        };
        if std::mem::replace(&mut self.x11.units, units) == units {
            return false;
        }
        if let Some(server) = &self.x11.server {
            self.surfaces.set_units(server.client(), units.factor());
        }
        true
    }

    pub(crate) fn rescale_x11(&mut self) {
        let Some(server) = &self.x11.server else {
            return;
        };
        self.outputs.wayland().retell(server.client().id());
        self.x11.announce_scale(self.cursor.theme_and_size());
        for window in self.windows.x11_windows() {
            windows_ctx!(self).x11_rescaled(window);
        }
        input_ctx!(self).announce_caret();
    }
}
