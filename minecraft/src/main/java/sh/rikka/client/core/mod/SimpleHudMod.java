package sh.rikka.client.core.mod;

import net.minecraft.client.resources.language.I18n;
import org.jspecify.annotations.Nullable;
import os.rikka.Align;
import os.rikka.Element;
import os.rikka.Rikka;
import os.rikka.TransitionStyle;
import os.rikka.View;
import sh.rikka.client.ui.Smoothed;
import sh.rikka.client.ui.hud.style.HudLook;
import sh.rikka.client.core.setting.BoolSetting;
import sh.rikka.client.core.setting.ScreenPosition;

public abstract class SimpleHudMod extends HudMod {
	public static final String UNAVAILABLE = "—";
	public static final float HEIGHT = 25.0F;

	private static final float PADDING = 7.0F;
	private static final float GAP = 6.0F;
	private static final float ICON_SIZE = 15.0F;
	private static final float TEXT_SIZE = 13.0F;
	private static final float RESHAPE_MILLIS = 60.0F;
	private static final float RESHAPE_EPSILON = 0.1F;
	private static final String PILL_KEY = "pill";

	private final BoolSetting showIcon;
	private final BoolSetting showBackground;
	private final Smoothed shownWidth = new Smoothed(RESHAPE_MILLIS, RESHAPE_EPSILON, 0.0F);
	private boolean measured;
	private String measuredLabel = "";
	private float measuredTextWidth;

	protected SimpleHudMod(String id, ScreenPosition defaultPosition, String icon) {
		this(id, Category.HUD, defaultPosition, icon);
	}

	@SuppressWarnings("this-escape")
	protected SimpleHudMod(String id, Category category, ScreenPosition defaultPosition, String icon) {
		super(id, category, defaultPosition, icon);
		this.showIcon = bool("icon", true);
		this.showBackground = bool("background", true);
	}

	protected abstract String label();

	protected String shownIcon() {
		return icon();
	}

	protected boolean shows() {
		return true;
	}

	protected @Nullable String phase() {
		return null;
	}

	protected final String translate(String suffix, Object... arguments) {
		return I18n.get(translationKey() + "." + suffix, arguments);
	}

	@Override
	public final float width() {
		float target = contentWidth();
		if (!this.measured) {
			this.measured = true;
			this.shownWidth.snap(target);
			return target;
		}
		return this.shownWidth.update(target);
	}

	@Override
	public final float height() {
		return HEIGHT;
	}

	@Override
	public boolean animating() {
		return !this.shownWidth.isSettled();
	}

	@Override
	protected final void view(View view, HudLook look) {
		if (!shows()) {
			this.measured = false;
			return;
		}
		String text = label();
		@Nullable String icon = this.showIcon.get() ? shownIcon() : null;
		@Nullable String phase = phase();
		float width = this.shownWidth.value();
		view.row(() -> panel(view, look, text, icon, phase, width))
			.fillWidth()
			.fillHeight()
			.alignItems(Align.CENTER);
	}

	private float contentWidth() {
		float iconWidth = this.showIcon.get() ? ICON_SIZE + GAP : 0.0F;
		return PADDING * 2.0F + iconWidth + textWidth(label());
	}

	private float textWidth(String label) {
		if (!label.equals(this.measuredLabel)) {
			this.measuredLabel = label;
			this.measuredTextWidth = (float) Math.ceil(Rikka.textWidth(label, TEXT_SIZE));
		}
		return this.measuredTextWidth;
	}

	private void panel(View view, HudLook look, String text, @Nullable String icon, @Nullable String phase, float width) {
		Element panel = view.box(() -> view.row(() -> content(view, look, text, icon, phase))
				.fillHeight()
				.shrink(0.0F)
				.gap(GAP)
				.alignItems(Align.CENTER))
			.width(width)
			.height(HEIGHT)
			.shrink(0.0F)
			.paddingEdges(0.0F, PADDING, 0.0F, PADDING)
			.clipContent()
			.key(PILL_KEY)
			.transition(TransitionStyle.POP);
		if (this.showBackground.get()) {
			look.panel(panel);
		}
	}

	private static void content(View view, HudLook look, String text, @Nullable String icon, @Nullable String phase) {
		if (icon != null) {
			crossfade(look.text(view.icon(icon).iconSize(ICON_SIZE)), "icon", phase);
		}
		crossfade(look.text(view.text(text).textSize(TEXT_SIZE).textNoWrap()), "text", phase);
	}

	private static void crossfade(Element element, String part, @Nullable String phase) {
		if (phase != null) {
			element.key(part + ":" + phase).transition(TransitionStyle.FADE);
		}
	}
}
