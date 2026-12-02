package sh.rikka.client.mods.potion;

import java.util.Comparator;
import net.minecraft.client.resources.language.I18n;
import net.minecraft.core.Holder;
import net.minecraft.world.effect.MobEffect;
import net.minecraft.world.effect.MobEffectInstance;
import net.minecraft.world.effect.MobEffectUtil;
import sh.rikka.client.ui.Smoothed;

final class EffectState {
	static final Comparator<EffectState> ORDER = Comparator.comparingInt(EffectState::categoryRank).thenComparing(EffectState::name);

	private static final float PULSE_MILLIS = 140.0F;
	private static final float PULSE_EPSILON = 0.004F;
	private static final float FILL_MILLIS = 120.0F;
	private static final float FILL_EPSILON = 0.001F;
	private static final int REAPPLIED_TICKS = 5;
	private static final int ENDING_TICKS = 200;
	private static final int MAX_NAMED_LEVEL = 10;

	private final Holder<MobEffect> effect;
	private final String key;
	private final Smoothed pulse = new Smoothed(PULSE_MILLIS, PULSE_EPSILON, 0.0F);
	private final Smoothed fill = new Smoothed(FILL_MILLIS, FILL_EPSILON, 1.0F);
	private int amplifier = -1;
	private int duration;
	private int fullDuration;
	private boolean infinite;
	private boolean ending;
	private String name = "";
	private String time = "";
	private float nameWidth;
	private float timeWidth;

	EffectState(Holder<MobEffect> effect) {
		this.effect = effect;
		this.key = "effect:" + effect.unwrapKey().map(id -> id.identifier().toString()).orElseGet(() -> effect.value().getDescriptionId());
	}

	void update(MobEffectInstance instance, float tickrate, TextWidths widths) {
		int level = instance.getAmplifier();
		int remaining = instance.getDuration();
		boolean fresh = this.amplifier < 0;
		boolean reapplied = !fresh && remaining > this.duration + REAPPLIED_TICKS;
		if (!fresh && (level > this.amplifier || reapplied)) {
			this.pulse.setValue(1.0F);
		}
		if (this.name.isEmpty() || level != this.amplifier) {
			this.name = nameOf(instance);
			this.nameWidth = widths.name(this.name);
		}
		String formatted = MobEffectUtil.formatDuration(instance, 1.0F, tickrate).getString();
		if (!formatted.equals(this.time)) {
			this.time = formatted;
			this.timeWidth = widths.time(formatted);
		}
		this.fullDuration = fresh || reapplied ? remaining : Math.max(this.fullDuration, remaining);
		this.amplifier = level;
		this.duration = remaining;
		this.infinite = instance.isInfiniteDuration();
		this.ending = !this.infinite && !instance.isAmbient() && instance.endsWithin(ENDING_TICKS);
		float target = fillTarget();
		if (fresh || target < this.fill.value()) {
			this.fill.snap(target);
		} else {
			this.fill.update(target);
		}
	}

	void relabel() {
		this.name = "";
		this.time = "";
	}

	Holder<MobEffect> effect() {
		return this.effect;
	}

	String key() {
		return this.key;
	}

	String name() {
		return this.name;
	}

	String time() {
		return this.time;
	}

	float nameWidth() {
		return this.nameWidth;
	}

	float timeWidth() {
		return this.timeWidth;
	}

	boolean infinite() {
		return this.infinite;
	}

	boolean ending() {
		return this.ending;
	}

	float pulse() {
		return this.pulse.update(0.0F);
	}

	float fill() {
		return this.fill.update(fillTarget());
	}

	boolean animating() {
		return this.ending || !this.pulse.isSettled() || !this.fill.isSettled();
	}

	private float fillTarget() {
		return this.infinite || this.fullDuration <= 0 ? 1.0F : Math.clamp((float) this.duration / this.fullDuration, 0.0F, 1.0F);
	}

	private int categoryRank() {
		return switch (this.effect.value().getCategory()) {
			case BENEFICIAL -> 0;
			case NEUTRAL -> 1;
			case HARMFUL -> 2;
		};
	}

	private static String nameOf(MobEffectInstance instance) {
		String base = instance.getEffect().value().getDisplayName().getString();
		int level = instance.getAmplifier() + 1;
		return level > 1 && level <= MAX_NAMED_LEVEL ? base + " " + I18n.get("enchantment.level." + level) : base;
	}
}
