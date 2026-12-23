use rikka_types::Color;

use crate::ansi::{Ansi, Ink};
use crate::builtin::{self, builtin_theme};
use crate::colors::Role;
use crate::editor::EditorColors;
use crate::frost::{self, Inks};
use crate::hues::{Hue, Hues};
use crate::palette::Palette;
use crate::shadows::Shadows;
use crate::spec::ThemeSpec;
use crate::surfaces::Surfaces;
use crate::syntax::Syntax;
use crate::tone;
use crate::translucency::Translucency;
use crate::typography::Typography;
use crate::variant::Variant;

const HOVER_ALPHA: f32 = 0.08;
const PRESS_ALPHA: f32 = 0.14;
const BRIGHT_TONE: f32 = 80.0;

#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct Theme {
    opaque_palette: Palette,
    palette: Palette,
    translucency: Translucency,
    hues: Hues,
    ansi: Ansi,
    syntax: Syntax,
    editor: EditorColors,
    variant: Variant,
    typography: Typography,
    shadows: Option<Shadows>,
}

impl Theme {
    pub const LIGHT_SLUG: &'static str = builtin::LIGHT_SLUG;

    pub const DARK_SLUG: &'static str = builtin::DARK_SLUG;

    pub fn from_spec(spec: &ThemeSpec) -> Self {
        let variant = spec.variant;
        let resolved = spec.colors.resolve(variant);
        let c = |role: Role| resolved.get(role);
        let surfaces = Surfaces::derive(c(Role::Base), c(Role::Surface), c(Role::Overlay), variant);
        let selection = surfaces.selection(c(Role::Accent));
        let translucency = Translucency::new(spec.opacity)
            .with_lens(spec.lens)
            .with_frost(spec.frost.then(|| {
                let inks = Inks {
                    text: c(Role::Text),
                    muted: c(Role::Muted),
                };
                frost::material(variant, surfaces.background, &inks)
            }));
        let hues = Hues::from_fn(|hue| c(hue.into()));
        let ink = Ink {
            background: surfaces.background,
            text: c(Role::Text),
            subtext: c(Role::Subtext),
            muted: c(Role::Muted),
            cursor: c(Role::Cursor),
            selection,
        };
        let on = |fill: Color| contrasting_text(fill, c(Role::Base), c(Role::Text));
        let opaque_palette = Palette {
            background: surfaces.background,
            surface: surfaces.surface,
            surface_variant: surfaces.surface_variant,
            text: c(Role::Text),
            text_muted: c(Role::Muted),
            accent: c(Role::Accent),
            on_accent: on(c(Role::Accent)),
            selection,
            on_selection: on(selection),
            danger: c(Role::Error),
            on_danger: on(c(Role::Error)),
            warning: c(Role::Warning),
            on_warning: on(c(Role::Warning)),
            success: c(Role::Success),
            on_success: on(c(Role::Success)),
            outline: c(Role::Border),
            overlay: overlay(variant),
        };
        let mut theme = Self::assemble(opaque_palette, translucency, &hues, &ink, variant);
        theme.ansi.apply(&spec.terminal);
        theme.syntax.apply(&spec.syntax);
        theme.editor.apply(&spec.editor);
        theme
    }

    pub(crate) fn assemble(
        opaque_palette: Palette,
        translucency: Translucency,
        hues: &Hues,
        ink: &Ink,
        variant: Variant,
    ) -> Self {
        Self {
            opaque_palette,
            palette: translucency.derive(opaque_palette),
            translucency,
            hues: *hues,
            ansi: Ansi::derive(hues, ink, variant),
            syntax: Syntax::derive(hues, ink, variant),
            editor: EditorColors::derive(&opaque_palette),
            variant,
            typography: Typography::default(),
            shadows: None,
        }
    }

    pub fn light() -> Self {
        Self::from_spec(builtin_theme(Self::LIGHT_SLUG))
    }

    pub fn dark() -> Self {
        Self::from_spec(builtin_theme(Self::DARK_SLUG))
    }

    #[must_use]
    pub fn is_dark(&self) -> bool {
        self.variant.is_dark()
    }

    pub(crate) fn variant(&self) -> Variant {
        self.variant
    }

    #[inline]
    #[must_use]
    pub fn palette(&self) -> Palette {
        self.palette
    }

    pub fn ansi(&self) -> Ansi {
        self.ansi
    }

    pub fn syntax(&self) -> Syntax {
        self.syntax
    }

    pub fn editor(&self) -> EditorColors {
        self.editor.worn_over(self.palette.surface)
    }

    #[must_use]
    pub fn hue(&self, hue: Hue) -> Color {
        self.hues.get(hue)
    }

    #[must_use]
    pub fn bright_hue(&self, hue: Hue) -> Color {
        let ink = self.hues.get(hue);
        match tone::measure(ink) >= BRIGHT_TONE {
            true => ink,
            false => tone::with_tone(ink, BRIGHT_TONE),
        }
    }

    pub fn translucency(&self) -> Translucency {
        self.translucency
    }

    pub fn opaque_palette(&self) -> Palette {
        self.opaque_palette
    }

    pub fn typography(&self) -> &Typography {
        &self.typography
    }

    pub fn with_accent(mut self, accent: Color) -> Self {
        self.opaque_palette.on_accent = self.foreground_on(accent);
        self.opaque_palette.accent = accent;
        let was = self.opaque_palette.selection;
        self.opaque_palette.selection = Surfaces::derive(
            self.opaque_palette.background,
            self.opaque_palette.surface,
            self.opaque_palette.surface_variant,
            self.variant,
        )
        .selection(accent);
        let now = self.opaque_palette.selection;
        self.opaque_palette.on_selection = self.foreground_on(now);
        self.editor.follow_selection(was, now);
        self.ansi.follow_selection(was, now);
        self.update_palette()
    }

    pub fn with_shadows(mut self, shadows: Option<Shadows>) -> Self {
        self.shadows = shadows;
        self
    }

    #[must_use]
    pub fn shadows(&self) -> Option<Shadows> {
        self.shadows
    }

    pub fn with_translucency(mut self, session: Translucency) -> Self {
        self.translucency = self.translucency.combine(session);
        self.update_palette()
    }

    pub(crate) fn glazed(mut self, translucency: Translucency, outline: Color) -> Self {
        self.opaque_palette.outline = outline;
        self.translucency = translucency;
        self.update_palette()
    }

    fn update_palette(mut self) -> Self {
        self.palette = self.translucency.derive(self.opaque_palette);
        self
    }

    pub fn foreground_on(&self, fill: Color) -> Color {
        contrasting_text(
            fill,
            self.opaque_palette.background,
            self.opaque_palette.text,
        )
    }

    pub fn hovered(&self, base: Color) -> Color {
        self.layered(base, HOVER_ALPHA)
    }

    pub fn pressed(&self, base: Color) -> Color {
        self.layered(base, PRESS_ALPHA)
    }

    pub fn hover_layer(&self) -> Color {
        self.opaque_palette.overlay.with_alpha(HOVER_ALPHA)
    }

    pub fn press_layer(&self) -> Color {
        self.opaque_palette.overlay.with_alpha(PRESS_ALPHA)
    }

    pub fn dim(&self, base: Color, disabled: bool) -> Color {
        if disabled { self.disabled(base) } else { base }
    }

    fn layered(&self, base: Color, alpha: f32) -> Color {
        if base.is_transparent() {
            self.opaque_palette.overlay.with_alpha(alpha)
        } else {
            base.mix(self.opaque_palette.overlay, alpha)
        }
    }

    pub fn disabled(&self, base: Color) -> Color {
        base.with_alpha(base.a * 0.45)
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::light()
    }
}

pub(crate) fn overlay(variant: Variant) -> Color {
    match variant {
        Variant::Dark => Color::WHITE,
        Variant::Light => Color::BLACK,
    }
}

const AA: f32 = 4.5;

pub(crate) fn preferred_text(fill: Color, preferred: Color, alternative: Color) -> Color {
    if fill.contrast_ratio(preferred) >= AA {
        preferred
    } else {
        contrasting_text(fill, preferred, alternative)
    }
}

pub(crate) fn contrasting_text(fill: Color, a: Color, b: Color) -> Color {
    let ratio_a = fill.contrast_ratio(a);
    let ratio_b = fill.contrast_ratio(b);
    let (best, best_ratio) = if ratio_a >= ratio_b {
        (a, ratio_a)
    } else {
        (b, ratio_b)
    };
    if best_ratio >= AA {
        best
    } else if fill.contrast_ratio(Color::BLACK) >= fill.contrast_ratio(Color::WHITE) {
        Color::BLACK
    } else {
        Color::WHITE
    }
}
