package sh.rikka.client.ui.hud.editor;

import com.mojang.blaze3d.platform.InputConstants;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.Optional;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.network.chat.Component;
import org.jspecify.annotations.Nullable;
import os.rikka.Align;
import os.rikka.ButtonVariant;
import os.rikka.Color;
import os.rikka.ColorRole;
import os.rikka.FontWeight;
import os.rikka.Justification;
import os.rikka.Rikka;
import os.rikka.TextAlignment;
import os.rikka.TextRole;
import os.rikka.TextTone;
import os.rikka.TransitionStyle;
import os.rikka.View;
import sh.rikka.client.RikkaClient;
import sh.rikka.client.core.mod.HudEditing;
import sh.rikka.client.core.mod.HudElement;
import sh.rikka.client.core.mod.HudKind;
import sh.rikka.client.core.mod.HudMod;
import sh.rikka.client.core.mod.Mod;
import sh.rikka.client.core.setting.BoolSetting;
import sh.rikka.client.core.setting.DoubleSetting;
import sh.rikka.client.mods.vanillahud.VanillaElement;
import sh.rikka.client.ui.RikkaScreen;
import sh.rikka.client.ui.menu.Labels;
import sh.rikka.client.ui.menu.MenuState;
import sh.rikka.client.ui.menu.ModMenuScreen;
import sh.rikka.client.ui.menu.Page;
import sh.rikka.client.ui.style.Colors;

public final class HudEditorScreen extends RikkaScreen implements HudEditing {
	private static final float FRAME_BORDER = 1.0F;
	private static final float ACTIVE_BORDER = 1.5F;
	private static final float RESTING_FILL = 0.06F;
	private static final float HOVERED_FILL = 0.14F;
	private static final float SELECTED_FILL = 0.22F;
	private static final float RESTING_OUTLINE = 0.55F;
	private static final float HIDDEN_OUTLINE = 0.3F;
	private static final float GUIDE_WIDTH = 1.0F;
	private static final float TOOLBAR_MARGIN = Rikka.SPACE_LOOSE;
	private static final float SCALE_SLIDER_WIDTH = 140.0F;
	private static final float SCALE_VALUE_WIDTH = 44.0F;
	private static final float NAME_WIDTH = 140.0F;
	private static final float MODE_SEGMENT_WIDTH = 104.0F;
	private static final float NUDGE = 1.0F;
	private static final float SHIFTED_NUDGE = 10.0F;

	private final MenuState menu;
	private final boolean returnsToMenu;
	private Optional<HudElement> selected;
	private Optional<HudElement> hovered = Optional.empty();
	private @Nullable Grab grab;
	private Snapping.Snap guides = Snapping.Snap.free(0.0F, 0.0F);

	private HudEditorScreen(MenuState menu, boolean returnsToMenu) {
		super(Component.translatable(RikkaClient.MOD_ID + ".menu.hud.title"));
		this.menu = menu;
		this.selected = Optional.empty();
		this.returnsToMenu = returnsToMenu;
	}

	public static HudEditorScreen standalone(MenuState menu) {
		return new HudEditorScreen(menu, false);
	}

	public static HudEditorScreen fromMenu(MenuState menu) {
		return new HudEditorScreen(menu, true);
	}

	private record Grab(HudElement element, float offsetX, float offsetY) {
	}

	@Override
	public HudKind editedKind() {
		return this.menu.hudKind();
	}

	@Override
	protected void view(View view) {
		if (view.isLeaving()) {
			return;
		}
		float unit = hudUnit();
		float width = surfaceWidth();
		float height = surfaceHeight();
		Color accent = view.paletteColor(ColorRole.ACCENT);
		Color text = view.paletteColor(ColorRole.TEXT);
		for (HudBox box : boxes(hudWidth(), hudHeight())) {
			frame(view, box, unit, accent, text);
		}
		if (this.grab != null) {
			this.guides.guideX().ifPresent(x -> view.box(() -> {
				})
				.position(x * unit - GUIDE_WIDTH / 2.0F, 0.0F)
				.width(GUIDE_WIDTH)
				.height(height)
				.background(accent)
				.key("guide:x")
				.transition(TransitionStyle.FADE));
			this.guides.guideY().ifPresent(y -> view.box(() -> {
				})
				.position(0.0F, y * unit - GUIDE_WIDTH / 2.0F)
				.width(width)
				.height(GUIDE_WIDTH)
				.background(accent)
				.key("guide:y")
				.transition(TransitionStyle.FADE));
		}
		view.column(() -> toolbar(view))
			.position(0.0F, 0.0F)
			.width(width)
			.height(height)
			.justify(Justification.END)
			.alignItems(Align.CENTER)
			.paddingEdges(0.0F, 0.0F, TOOLBAR_MARGIN, 0.0F)
			.key("toolbar")
			.transition(TransitionStyle.SLIDE_FROM_BOTTOM);
	}

	private void frame(View view, HudBox box, float unit, Color accent, Color text) {
		HudElement element = box.element();
		boolean isSelected = this.selected.equals(Optional.of(element));
		boolean isHovered = this.hovered.equals(Optional.of(element));
		boolean active = isSelected || isHovered;
		boolean hidden = element.visibility().map(visible -> !visible.get()).orElse(false);
		float fill = isSelected ? SELECTED_FILL : isHovered ? HOVERED_FILL : RESTING_FILL;
		float outline = hidden ? HIDDEN_OUTLINE : RESTING_OUTLINE;
		view.box(() -> {
			})
			.position(box.left() * unit, box.top() * unit)
			.width(box.width() * unit)
			.height(box.height() * unit)
			.background(Colors.withAlpha(accent, fill))
			.border(active ? ACTIVE_BORDER : FRAME_BORDER, active ? accent : Colors.withAlpha(text, outline))
			.cornerRadius(Rikka.CORNER_DETAIL)
			.key("frame:" + element.id())
			.transition(TransitionStyle.FADE);
	}

	private void toolbar(View view) {
		view.box(() -> view.row(() -> {
					Optional<HudElement> chosen = this.selected.filter(this::editable);
					if (chosen.isPresent()) {
						inspector(view, chosen.get());
					} else {
						view.icon("dashboard_customize").tint(view.paletteColor(ColorRole.ACCENT));
						view.text(Labels.of("hud.title")).textWeight(FontWeight.SEMIBOLD).textNoWrap();
					}
					view.verticalDivider();
					modes(view);
					view.verticalDivider();
					if (this.returnsToMenu) {
						view.button(Labels.of("hud.mods"))
							.buttonStyle(ButtonVariant.SECONDARY)
							.onPress(context -> leaveTo(new ModMenuScreen(this.menu)));
					}
					view.button(Labels.of("hud.done"))
						.onPress(context -> onClose());
				})
				.gap(Rikka.SPACE_NORMAL)
				.alignItems(Align.CENTER))
			.surface()
			.border(1.0F, Colors.withAlpha(view.paletteColor(ColorRole.OUTLINE), RESTING_OUTLINE))
			.cornerRadius(Rikka.CORNER_PANEL)
			.paddingEdges(Rikka.SPACE_SNUG, Rikka.SPACE_SNUG, Rikka.SPACE_SNUG, Rikka.SPACE_ROOMY);
	}

	private void modes(View view) {
		HudKind[] kinds = HudKind.values();
		view.segmented(this.menu.hudKind().ordinal(), () -> {
				for (HudKind kind : kinds) {
					view.segment(Labels.of("hud.mode." + kind.name().toLowerCase(Locale.ROOT)));
				}
			})
			.width(MODE_SEGMENT_WIDTH * kinds.length)
			.onSelect((context, index) -> chooseKind(kinds[index]));
	}

	private void chooseKind(HudKind kind) {
		this.menu.setHudKind(kind);
		this.selected = Optional.empty();
		this.hovered = Optional.empty();
		this.grab = null;
		refresh();
	}

	private void inspector(View view, HudElement element) {
		DoubleSetting scale = element.scale();
		view.icon(element.icon()).tint(view.paletteColor(ColorRole.ACCENT));
		view.text(element.name().getString()).textWeight(FontWeight.SEMIBOLD).textNoWrap().width(NAME_WIDTH);
		view.text(Labels.of("hud.scale")).textStyle(TextRole.CAPTION).tone(TextTone.MUTED);
		view.slider(scale.get())
			.range(scale.min(), scale.max())
			.step(scale.step())
			.width(SCALE_SLIDER_WIDTH)
			.onValue((context, value) -> rescale(element, value));
		view.text(String.format(Locale.ROOT, "%.2f×", scale.get()))
			.textStyle(TextRole.LABEL)
			.tone(TextTone.MUTED)
			.textAlign(TextAlignment.RIGHT)
			.width(SCALE_VALUE_WIDTH);
		element.visibility().ifPresent(visible -> visibility(view, visible));
		view.iconButton("restart_alt")
			.tooltip(Labels.of("hud.reset"))
			.onPress(context -> element.reset());
		element.owner().ifPresent(owner -> view.iconButton("tune")
			.tooltip(Labels.of("hud.settings"))
			.onPress(context -> openSettings(owner)));
	}

	private static void visibility(View view, BoolSetting visible) {
		boolean shown = visible.get();
		view.iconButton(shown ? "visibility" : "visibility_off")
			.tooltip(Labels.of(shown ? "hud.hide" : "hud.show"))
			.key("visibility:" + shown)
			.transition(TransitionStyle.FADE)
			.onPress(context -> visible.set(!shown));
	}

	private boolean editable(HudElement element) {
		return element.kind() == this.menu.hudKind() && element.isEnabled();
	}

	private List<HudBox> boxes(float width, float height) {
		List<HudBox> boxes = new ArrayList<>();
		switch (this.menu.hudKind()) {
			case VANILLA -> {
				for (VanillaElement element : RikkaClient.vanillaHud().elements()) {
					add(boxes, element, width, height);
				}
			}
			case RIKKA -> {
				for (Mod mod : RikkaClient.mods().all()) {
					if (mod instanceof HudMod hud) {
						add(boxes, hud, width, height);
					}
				}
			}
		}
		return boxes;
	}

	private static void add(List<HudBox> boxes, HudElement element, float width, float height) {
		if (!element.isEnabled()) {
			return;
		}
		HudBox box = HudBox.of(element, width, height);
		if (box.width() > 0.0F && box.height() > 0.0F) {
			boxes.add(box);
		}
	}

	private Optional<HudBox> hit(float x, float y) {
		List<HudBox> boxes = boxes(hudWidth(), hudHeight());
		for (int index = boxes.size() - 1; index >= 0; index--) {
			HudBox box = boxes.get(index);
			if (box.contains(x, y)) {
				return Optional.of(box);
			}
		}
		return Optional.empty();
	}

	private void openSettings(Mod owner) {
		this.menu.open(new Page.ModSettings(owner));
		leaveTo(new ModMenuScreen(this.menu));
	}

	private void rescale(HudElement element, double value) {
		pin(element);
		element.scale().set(value);
	}

	private void pin(HudElement element) {
		if (element.kind() != HudKind.VANILLA || !element.position().isDefault()) {
			return;
		}
		float width = hudWidth();
		float height = hudHeight();
		HudBox box = HudBox.of(element, width, height);
		element.position().set(Snapping.position(box, box.left(), box.top(), width, height));
	}

	@Override
	protected boolean pressed(float x, float y, MouseButtonEvent event) {
		float hudX = x / hudUnit();
		float hudY = y / hudUnit();
		Optional<HudBox> target = hit(hudX, hudY);
		switch (event.button()) {
			case InputConstants.MOUSE_BUTTON_LEFT -> {
				this.selected = target.map(HudBox::element);
				this.grab = target.map(box -> new Grab(box.element(), hudX - box.left(), hudY - box.top())).orElse(null);
				this.guides = Snapping.Snap.free(0.0F, 0.0F);
			}
			case InputConstants.MOUSE_BUTTON_RIGHT -> target.flatMap(box -> box.element().owner()).ifPresent(this::openSettings);
			default -> {
				return false;
			}
		}
		refresh();
		return true;
	}

	@Override
	protected void moved(float x, float y, boolean used) {
		float hudX = x / hudUnit();
		float hudY = y / hudUnit();
		Grab held = this.grab;
		if (held == null) {
			Optional<HudElement> under = used ? Optional.empty() : hit(hudX, hudY).map(HudBox::element);
			if (!under.equals(this.hovered)) {
				this.hovered = under;
				refresh();
			}
			return;
		}
		float width = hudWidth();
		float height = hudHeight();
		HudBox box = HudBox.of(held.element(), width, height);
		float left = hudX - held.offsetX();
		float top = hudY - held.offsetY();
		this.guides = shiftHeld()
			? Snapping.clamp(box, left, top, width, height)
			: Snapping.snap(box, left, top, others(box.element(), width, height), width, height);
		box.element().position().set(Snapping.position(box, this.guides.left(), this.guides.top(), width, height));
		refresh();
	}

	@Override
	protected boolean released(float x, float y, MouseButtonEvent event) {
		if (this.grab == null || event.button() != InputConstants.MOUSE_BUTTON_LEFT) {
			return false;
		}
		this.grab = null;
		refresh();
		return true;
	}

	@Override
	protected boolean scrolled(float x, float y, double amount) {
		Optional<HudElement> target = hit(x / hudUnit(), y / hudUnit()).map(HudBox::element)
			.or(() -> this.selected.filter(this::editable));
		if (target.isEmpty()) {
			return false;
		}
		DoubleSetting scale = target.get().scale();
		rescale(target.get(), scale.get() + Math.signum(amount) * scale.step());
		refresh();
		return true;
	}

	@Override
	public boolean keyPressed(KeyEvent event) {
		Optional<HudElement> chosen = this.selected.filter(this::editable);
		if (chosen.isPresent() && !isLeaving()) {
			float step = event.hasShiftDown() ? SHIFTED_NUDGE : NUDGE;
			float dx = switch (event.key()) {
				case InputConstants.KEY_LEFT -> -step;
				case InputConstants.KEY_RIGHT -> step;
				default -> 0.0F;
			};
			float dy = switch (event.key()) {
				case InputConstants.KEY_UP -> -step;
				case InputConstants.KEY_DOWN -> step;
				default -> 0.0F;
			};
			if (dx != 0.0F || dy != 0.0F) {
				nudge(chosen.get(), dx, dy);
				return true;
			}
		}
		return super.keyPressed(event);
	}

	private void nudge(HudElement element, float dx, float dy) {
		float width = hudWidth();
		float height = hudHeight();
		HudBox box = HudBox.of(element, width, height);
		Snapping.Snap moved = Snapping.clamp(box, box.left() + dx, box.top() + dy, width, height);
		element.position().set(Snapping.position(box, moved.left(), moved.top(), width, height));
		refresh();
	}

	private List<HudBox> others(HudElement moving, float width, float height) {
		return boxes(width, height).stream().filter(box -> box.element() != moving).toList();
	}

	private float hudWidth() {
		return surfaceWidth() / hudUnit();
	}

	private float hudHeight() {
		return surfaceHeight() / hudUnit();
	}

	private static boolean shiftHeld() {
		return InputConstants.isKeyDown(InputConstants.KEY_LSHIFT) || InputConstants.isKeyDown(InputConstants.KEY_RSHIFT);
	}

	@Override
	public void tick() {
		refresh();
	}

	@Override
	public void onClose() {
		leaveTo(this.returnsToMenu ? new ModMenuScreen(this.menu) : null);
	}
}
