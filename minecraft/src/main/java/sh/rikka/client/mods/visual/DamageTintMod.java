package sh.rikka.client.mods.visual;

import net.minecraft.client.DeltaTracker;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.client.renderer.RenderPipelines;
import net.minecraft.resources.Identifier;
import net.minecraft.util.ARGB;
import net.minecraft.util.Mth;
import net.minecraft.util.Util;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.core.mod.Category;
import sh.rikka.client.core.mod.Mod;
import sh.rikka.client.core.setting.BoolSetting;
import sh.rikka.client.core.setting.ColorSetting;
import sh.rikka.client.core.setting.EnumSetting;
import sh.rikka.client.core.setting.IntSetting;

public final class DamageTintMod extends Mod {
	private static final Identifier VIGNETTE = Identifier.withDefaultNamespace("textures/misc/vignette.png");
	private static final float PULSE_SLOWEST_HERTZ = 0.8F;
	private static final float PULSE_FASTEST_HERTZ = 2.4F;
	private static final float PULSE_DEPTH = 0.3F;
	private static final float MILLIS_PER_SECOND = 1000.0F;
	private static final long PULSE_WRAP_MILLIS = 1_000_000L;
	private static final float VISIBLE = 1.0F / 255.0F;
	private static volatile @Nullable DamageTintMod active;

	private final EnumSetting<ColorSource> colorSource = choice("color_source", ColorSource.CUSTOM);
	private final ColorSetting color = color("color", 0xFFFF1A1A).opaque().visibleWhen(() -> this.colorSource.is(ColorSource.CUSTOM));
	private final IntSetting intensity = integer("intensity", 80, 5, 100).step(5);
	private final IntSetting threshold = integer("threshold", 50, 5, 100).step(5);
	private final BoolSetting pulse = bool("pulse", true);
	private final BoolSetting flash = bool("flash", true);

	public DamageTintMod() {
		super("damage_tint", Category.VISUAL, "vignette");
	}

	static @Nullable DamageTintMod active() {
		return active;
	}

	@Override
	protected void onEnable() {
		active = this;
	}

	@Override
	protected void onDisable() {
		active = null;
	}

	void draw(GuiGraphicsExtractor graphics, DeltaTracker deltaTracker) {
		LocalPlayer player = Minecraft.getInstance().player;
		if (player == null || player.isSpectator()) {
			return;
		}
		float level = level(player, deltaTracker.getGameTimeDeltaPartialTick(false)) * this.intensity.get() / 100.0F;
		if (level < VISIBLE) {
			return;
		}
		int width = graphics.guiWidth();
		int height = graphics.guiHeight();
		int shade = Math.round(level * 255.0F);
		int tint = ARGB.scaleRGB(ARGB.opaque(this.colorSource.get().argb(this.color, 1.0)), level);
		graphics.blit(RenderPipelines.VIGNETTE, VIGNETTE, 0, 0, 0.0F, 0.0F, width, height, width, height, ARGB.color(255, shade, shade, shade));
		graphics.blit(RenderPipelines.GUI_NAUSEA_OVERLAY, VIGNETTE, 0, 0, 0.0F, 0.0F, width, height, width, height, tint);
	}

	private float level(LocalPlayer player, float partialTick) {
		float health = Mth.clamp(player.getHealth() / player.getMaxHealth(), 0.0F, 1.0F);
		float limit = this.threshold.get() / 100.0F;
		float low = health < limit ? 1.0F - health / limit : 0.0F;
		float level = low;
		if (this.pulse.get() && low > 0.0F) {
			float hertz = Mth.lerp(low, PULSE_SLOWEST_HERTZ, PULSE_FASTEST_HERTZ);
			float seconds = Util.getMillis() % PULSE_WRAP_MILLIS / MILLIS_PER_SECOND;
			float beat = (1.0F + Mth.sin(seconds * hertz * Mth.TWO_PI)) * 0.5F;
			level *= 1.0F - PULSE_DEPTH * (1.0F - beat);
		}
		if (this.flash.get() && player.hurtTime > 0 && player.hurtDuration > 0) {
			float struck = Mth.clamp((player.hurtTime - partialTick) / player.hurtDuration, 0.0F, 1.0F);
			level += struck * (1.0F - level);
		}
		return level;
	}
}
