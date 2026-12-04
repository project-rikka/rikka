package sh.rikka.client.mods.appleskin;

import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.renderer.RenderPipelines;
import net.minecraft.util.ARGB;
import net.minecraft.util.Mth;
import net.minecraft.world.effect.MobEffects;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.food.FoodConstants;
import net.minecraft.world.food.FoodData;

final class FoodOverlay {
	private static final float UNDERLAY_OPACITY = 0.35F;
	private static final int UNDERLAY = ARGB.white(UNDERLAY_OPACITY);

	private final AppleSkinMod mod;
	private final int[] iconX = new int[FoodSprites.BAR_ICONS];
	private final int[] iconY = new int[FoodSprites.BAR_ICONS];
	private int recorded;
	private int baseY;

	FoodOverlay(AppleSkinMod mod) {
		this.mod = mod;
	}

	void begin(GuiGraphicsExtractor graphics, int xRight, int yBase) {
		this.recorded = 0;
		this.baseY = yBase;
		if (!this.mod.exhaustionUnderlay()) {
			return;
		}
		float fraction = Mth.clamp(this.mod.exhaustion() / FoodConstants.EXHAUSTION_DROP, 0.0F, 1.0F);
		int width = Math.round(FoodSprites.BAR_WIDTH * fraction);
		if (width > 0) {
			graphics.fill(xRight - width, yBase, xRight, yBase + FoodSprites.SIZE, UNDERLAY);
		}
	}

	void icon(int x, int y) {
		if (this.recorded < FoodSprites.BAR_ICONS) {
			this.iconX[this.recorded] = x;
			this.iconY[this.recorded] = this.mod.followShake() ? y : this.baseY;
			this.recorded++;
		}
	}

	void end(GuiGraphicsExtractor graphics, Player player) {
		FoodData data = player.getFoodData();
		Held held = this.mod.held();
		float alpha = this.mod.previewAlpha();
		if (held != null && this.mod.heldHunger()) {
			hunger(graphics, data.getFoodLevel(), held, held.food().rotten() || player.hasEffect(MobEffects.HUNGER), alpha);
		}
		float saturation = data.getSaturationLevel();
		if (this.mod.saturationOverlay() && saturation > 0.0F) {
			saturation(graphics, saturation, -1.0F, 1.0F);
		}
		if (held != null && this.mod.heldSaturation() && held.saturationAfter() > saturation) {
			saturation(graphics, held.saturationAfter(), saturation, alpha);
		}
	}

	private void hunger(GuiGraphicsExtractor graphics, int food, Held held, boolean rotten, float alpha) {
		for (int index = 0; index < this.recorded; index++) {
			int mark = index * 2 + 1;
			if (mark < food) {
				continue;
			}
			if (mark < held.foodAfter()) {
				graphics.blitSprite(RenderPipelines.GUI_TEXTURED, FoodSprites.full(rotten), this.iconX[index], this.iconY[index], FoodSprites.SIZE, FoodSprites.SIZE, alpha);
			} else if (mark == held.foodAfter()) {
				graphics.blitSprite(RenderPipelines.GUI_TEXTURED, FoodSprites.half(rotten), this.iconX[index], this.iconY[index], FoodSprites.SIZE, FoodSprites.SIZE, alpha);
			}
		}
	}

	private void saturation(GuiGraphicsExtractor graphics, float level, float above, float alpha) {
		for (int index = 0; index < this.recorded; index++) {
			int tier = FoodSprites.saturationTier(level / 2.0F - index);
			if (tier == 0) {
				break;
			}
			if (above >= 0.0F && tier <= FoodSprites.saturationTier(above / 2.0F - index)) {
				continue;
			}
			graphics.blitSprite(RenderPipelines.GUI_TEXTURED, FoodSprites.saturation(tier), this.iconX[index], this.iconY[index], FoodSprites.SIZE, FoodSprites.SIZE, alpha);
		}
	}
}
