package sh.rikka.client.mixin.vanillahud;

import com.llamalad7.mixinextras.injector.wrapmethod.WrapMethod;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import net.minecraft.client.DeltaTracker;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.Hud;
import net.minecraft.world.scores.Objective;
import org.spongepowered.asm.mixin.Mixin;
import sh.rikka.client.mods.vanillahud.VanillaHudHooks;

@Mixin(Hud.class)
abstract class HudElementMixin {
	@WrapMethod(method = "extractBossOverlay")
	private void rikka$bossBar(GuiGraphicsExtractor graphics, DeltaTracker deltaTracker, Operation<Void> original) {
		VanillaHudHooks.bossBar((Hud) (Object) this, graphics, () -> original.call(graphics, deltaTracker));
	}

	@WrapMethod(method = "extractScoreboardSidebar")
	private void rikka$scoreboardSidebar(GuiGraphicsExtractor graphics, DeltaTracker deltaTracker, Operation<Void> original) {
		VanillaHudHooks.scoreboardSidebar((Hud) (Object) this, graphics, () -> original.call(graphics, deltaTracker));
	}

	@WrapMethod(method = "displayScoreboardSidebar")
	private void rikka$scoreboard(GuiGraphicsExtractor graphics, Objective objective, Operation<Void> original) {
		VanillaHudHooks.scoreboard(graphics, objective, () -> original.call(graphics, objective));
	}

	@WrapMethod(method = "extractTabList")
	private void rikka$tabListFrame(GuiGraphicsExtractor graphics, DeltaTracker deltaTracker, Operation<Void> original) {
		VanillaHudHooks.tabListFrame((Hud) (Object) this, graphics, () -> original.call(graphics, deltaTracker));
	}

	@WrapMethod(method = "extractTitle")
	private void rikka$title(GuiGraphicsExtractor graphics, DeltaTracker deltaTracker, Operation<Void> original) {
		VanillaHudHooks.title((Hud) (Object) this, graphics, () -> original.call(graphics, deltaTracker));
	}

	@WrapMethod(method = "extractOverlayMessage")
	private void rikka$actionBar(GuiGraphicsExtractor graphics, DeltaTracker deltaTracker, Operation<Void> original) {
		VanillaHudHooks.actionBar((Hud) (Object) this, graphics, () -> original.call(graphics, deltaTracker));
	}

	@WrapMethod(method = "extractHotbarAndDecorations")
	private void rikka$hotbar(GuiGraphicsExtractor graphics, DeltaTracker deltaTracker, Operation<Void> original) {
		VanillaHudHooks.hotbar(graphics, () -> original.call(graphics, deltaTracker));
	}
}
