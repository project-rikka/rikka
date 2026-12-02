package sh.rikka.client.mods.potion;

import java.util.ArrayList;
import java.util.Collection;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.core.Holder;
import net.minecraft.util.Util;
import net.minecraft.world.effect.MobEffect;
import net.minecraft.world.effect.MobEffectInstance;
import net.minecraft.world.effect.MobEffects;
import org.jspecify.annotations.Nullable;
import os.rikka.Align;
import os.rikka.Element;
import os.rikka.FontWeight;
import os.rikka.Image;
import os.rikka.Justification;
import os.rikka.TextAlignment;
import os.rikka.TransitionStyle;
import os.rikka.View;
import sh.rikka.client.core.event.EventHandler;
import sh.rikka.client.core.mod.HudMod;
import sh.rikka.client.core.setting.BoolSetting;
import sh.rikka.client.core.setting.ScreenPosition;
import sh.rikka.client.game.event.ResourceReloadEvent;
import sh.rikka.client.game.event.TickEvent;
import sh.rikka.client.ui.hud.style.HudLook;

public final class PotionStatusMod extends HudMod {
	private static final float ROW_HEIGHT = 30.0F;
	private static final float ROW_GAP = 4.0F;
	private static final float PADDING = 8.0F;
	private static final float GAP = 7.0F;
	private static final float ICON = 18.0F;
	private static final float NAME_SIZE = 12.0F;
	private static final float TIME_SIZE = 11.0F;
	private static final float BAR_HEIGHT = 2.0F;
	private static final float BAR_GAP = 3.0F;
	private static final float TRACK_OPACITY = 0.3F;
	private static final float MIN_WIDTH = 130.0F;
	private static final float PULSE_GROWTH = 0.18F;
	private static final float BLINK_FLOOR = 0.35F;
	private static final double BLINK_PERIOD_MILLIS = 1000.0;
	private static final float DEFAULT_TICKRATE = 20.0F;
	private static volatile @Nullable PotionStatusMod active;

	private final BoolSetting icon = bool("icon", true);
	private final BoolSetting duration = bool("duration", true);
	private final BoolSetting progress = bool("progress", true);
	private final BoolSetting hideVanilla = bool("hide_vanilla", true);
	private final BoolSetting background = bool("background", true);
	private final EffectIcons icons = new EffectIcons();
	private final TextWidths widths = new TextWidths(NAME_SIZE, TIME_SIZE);
	private final Map<Holder<MobEffect>, EffectState> states = new HashMap<>();
	private List<EffectState> shown = List.of();
	private List<EffectState> samples = List.of();

	public PotionStatusMod(ScreenPosition defaultPosition) {
		super("potion_status", defaultPosition, "science");
	}

	static @Nullable PotionStatusMod active() {
		return active;
	}

	boolean hidesVanillaEffects() {
		return this.hideVanilla.get();
	}

	@Override
	protected void onEnable() {
		active = this;
	}

	@Override
	protected void onDisable() {
		active = null;
		this.states.clear();
		this.shown = List.of();
		this.samples = List.of();
		this.icons.clear();
	}

	@EventHandler
	private void onReload(ResourceReloadEvent event) {
		this.icons.clear();
		this.samples = List.of();
		this.states.values().forEach(EffectState::relabel);
	}

	@EventHandler
	private void onTick(TickEvent.Post event) {
		Minecraft minecraft = Minecraft.getInstance();
		LocalPlayer player = minecraft.player;
		ClientLevel level = minecraft.level;
		Collection<MobEffectInstance> effects = player == null ? List.of() : player.getActiveEffects();
		float tickrate = level == null ? DEFAULT_TICKRATE : level.tickRateManager().tickrate();
		Set<Holder<MobEffect>> present = new HashSet<>();
		for (MobEffectInstance instance : effects) {
			if (instance.showIcon()) {
				present.add(instance.getEffect());
				this.states.computeIfAbsent(instance.getEffect(), EffectState::new).update(instance, tickrate, this.widths);
			}
		}
		this.states.keySet().retainAll(present);
		List<EffectState> sorted = new ArrayList<>(this.states.values());
		sorted.sort(EffectState.ORDER);
		this.shown = sorted.isEmpty() && editing() ? samples(tickrate) : List.copyOf(sorted);
	}

	private List<EffectState> samples(float tickrate) {
		if (this.samples.isEmpty()) {
			this.samples = List.of(
				sample(MobEffects.SPEED, 1, 3600, 2400, tickrate),
				sample(MobEffects.REGENERATION, 0, 900, 600, tickrate),
				sample(MobEffects.POISON, 0, 600, 160, tickrate)
			);
		}
		return this.samples;
	}

	private EffectState sample(Holder<MobEffect> effect, int amplifier, int full, int remaining, float tickrate) {
		EffectState state = new EffectState(effect);
		state.update(new MobEffectInstance(effect, full, amplifier), tickrate, this.widths);
		state.update(new MobEffectInstance(effect, remaining, amplifier), tickrate, this.widths);
		return state;
	}

	@Override
	public float width() {
		float name = 0.0F;
		float time = 0.0F;
		for (EffectState state : this.shown) {
			name = Math.max(name, state.nameWidth());
			time = Math.max(time, state.timeWidth());
		}
		float width = PADDING * 2.0F + leading() + name + (this.duration.get() ? GAP + time : 0.0F);
		return Math.max(MIN_WIDTH, width);
	}

	@Override
	public float height() {
		int rows = Math.max(1, this.shown.size());
		return rows * ROW_HEIGHT + (rows - 1) * ROW_GAP;
	}

	@Override
	public boolean animating() {
		for (EffectState state : this.shown) {
			if (state.animating()) {
				return true;
			}
		}
		return false;
	}

	@Override
	protected void view(View view, HudLook look) {
		List<EffectState> rows = this.shown;
		if (rows.isEmpty()) {
			return;
		}
		float blink = blink();
		float textWidth = width() - PADDING * 2.0F - leading();
		boolean stackUp = position().get().anchor().vertical() >= 0.5F;
		view.column(() -> {
				for (EffectState state : rows) {
					row(view, look, state, state.ending() ? blink : 1.0F, textWidth);
				}
			})
			.fillWidth()
			.fillHeight()
			.gap(ROW_GAP)
			.justify(stackUp ? Justification.END : Justification.START);
	}

	private void row(View view, HudLook look, EffectState state, float blink, float textWidth) {
		Element pill = view.box(() -> view.row(() -> {
					if (this.icon.get()) {
						icon(view, look, state, blink);
					}
					details(view, look, state, blink, textWidth);
				})
				.fillHeight()
				.gap(GAP)
				.alignItems(Align.CENTER))
			.fillWidth()
			.height(ROW_HEIGHT)
			.shrink(0.0F)
			.paddingEdges(0.0F, PADDING, 0.0F, PADDING)
			.key(state.key())
			.transition(TransitionStyle.POP)
			.glide();
		if (this.background.get()) {
			look.panel(pill);
		}
	}

	private void icon(View view, HudLook look, EffectState state, float blink) {
		@Nullable Image image = this.icons.get(state.effect());
		view.box(() -> {
				if (image != null) {
					view.imageView(image).fillWidth().fillHeight();
				} else {
					look.text(view.icon(icon()).iconSize(ICON));
				}
			})
			.width(ICON)
			.height(ICON)
			.shrink(0.0F)
			.opacity(blink)
			.scale(1.0F + PULSE_GROWTH * state.pulse());
	}

	private void details(View view, HudLook look, EffectState state, float blink, float textWidth) {
		boolean bar = this.progress.get() && !state.infinite();
		view.column(() -> {
				view.row(() -> {
						look.text(view.text(state.name()).textSize(NAME_SIZE).textWeight(FontWeight.MEDIUM).textNoWrap())
							.grow(1.0F)
							.shrink(1.0F);
						if (this.duration.get()) {
							look.mutedText(view.text(state.time()).textSize(TIME_SIZE).textNoWrap().textAlign(TextAlignment.RIGHT))
								.width(state.timeWidth())
								.shrink(0.0F)
								.opacity(blink);
						}
					})
					.width(textWidth)
					.gap(GAP)
					.alignItems(Align.CENTER);
				if (bar) {
					bar(view, look, state.fill(), textWidth);
				}
			})
			.width(textWidth)
			.shrink(0.0F)
			.gap(BAR_GAP)
			.justify(Justification.CENTER);
	}

	private static void bar(View view, HudLook look, float fill, float width) {
		view.box(() -> {
				look.mutedMark(view.box(() -> {
					}))
					.position(0.0F, 0.0F)
					.width(width)
					.height(BAR_HEIGHT)
					.cornerRadius(BAR_HEIGHT / 2.0F)
					.opacity(TRACK_OPACITY);
				look.mark(view.box(() -> {
					}))
					.position(0.0F, 0.0F)
					.width(width * fill)
					.height(BAR_HEIGHT)
					.cornerRadius(BAR_HEIGHT / 2.0F);
			})
			.width(width)
			.height(BAR_HEIGHT)
			.shrink(0.0F);
	}

	private float leading() {
		return this.icon.get() ? ICON + GAP : 0.0F;
	}

	private static float blink() {
		double phase = Util.getMillis() % (long) BLINK_PERIOD_MILLIS / BLINK_PERIOD_MILLIS;
		float wave = (float) (0.5 + 0.5 * Math.cos(phase * Math.PI * 2.0));
		return BLINK_FLOOR + (1.0F - BLINK_FLOOR) * wave;
	}
}
