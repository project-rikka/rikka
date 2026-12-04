package sh.rikka.client.mods.appleskin;

import java.util.Arrays;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.renderer.RenderPipelines;
import net.minecraft.resources.Identifier;
import net.minecraft.util.Mth;
import net.minecraft.world.effect.MobEffects;
import net.minecraft.world.entity.player.Player;

final class HealthOverlay {
	private static final int INITIAL_CAPACITY = 32;
	private static final int HEART_SIZE = 9;
	private static final Identifier[][][] SPRITES = sprites();

	private final AppleSkinMod mod;
	private int[] heartX = new int[INITIAL_CAPACITY];
	private int[] heartY = new int[INITIAL_CAPACITY];
	private int xCount;
	private int yCount;
	private int healthContainers;

	HealthOverlay(AppleSkinMod mod) {
		this.mod = mod;
	}

	void begin(float maxHealth) {
		this.xCount = 0;
		this.yCount = 0;
		this.healthContainers = Mth.ceil(maxHealth / 2.0F);
	}

	void x(int x) {
		if (this.xCount == this.heartX.length) {
			this.heartX = Arrays.copyOf(this.heartX, this.xCount * 2);
		}
		this.heartX[this.xCount++] = x;
	}

	void y(int y) {
		if (this.yCount == this.heartY.length) {
			this.heartY = Arrays.copyOf(this.heartY, this.yCount * 2);
		}
		this.heartY[this.yCount++] = y;
	}

	void end(GuiGraphicsExtractor graphics, Player player, int currentHealth, float maxHealth) {
		Held held = this.mod.held();
		if (held == null || !this.mod.heldHealth() || held.healing() <= 0.0F) {
			return;
		}
		int after = Mth.ceil(Math.min(maxHealth, player.getHealth() + held.healing()));
		boolean hardcore = player.level().getLevelData().isHardcore();
		float alpha = this.mod.previewAlpha();
		int recorded = Math.min(this.xCount, this.yCount);
		for (int order = 0; order < recorded; order++) {
			int container = recorded - 1 - order;
			if (container >= this.healthContainers) {
				continue;
			}
			int low = container * 2;
			if (low + 2 <= currentHealth || low >= after) {
				continue;
			}
			Identifier sprite = sprite(player, hardcore, low + 2 > after);
			graphics.blitSprite(RenderPipelines.GUI_TEXTURED, sprite, this.heartX[order], this.heartY[order], HEART_SIZE, HEART_SIZE, alpha);
		}
	}

	private static Identifier sprite(Player player, boolean hardcore, boolean half) {
		int variant;
		if (player.hasEffect(MobEffects.POISON)) {
			variant = 1;
		} else if (player.hasEffect(MobEffects.WITHER)) {
			variant = 2;
		} else if (player.isFullyFrozen()) {
			variant = 3;
		} else {
			variant = 0;
		}
		return SPRITES[variant][hardcore ? 1 : 0][half ? 1 : 0];
	}

	private static Identifier[][][] sprites() {
		String[] variants = {"", "poisoned_", "withered_", "frozen_"};
		Identifier[][][] sprites = new Identifier[variants.length][2][2];
		for (int variant = 0; variant < variants.length; variant++) {
			for (int hardcore = 0; hardcore < 2; hardcore++) {
				for (int half = 0; half < 2; half++) {
					sprites[variant][hardcore][half] = Identifier.withDefaultNamespace(
						"hud/heart/" + variants[variant] + (hardcore == 1 ? "hardcore_" : "") + (half == 1 ? "half" : "full")
					);
				}
			}
		}
		return sprites;
	}
}
