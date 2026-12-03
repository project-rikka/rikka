package sh.rikka.client.mixin.vanillahud;

import com.llamalad7.mixinextras.injector.wrapmethod.WrapMethod;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.PlayerTabOverlay;
import net.minecraft.world.scores.Objective;
import net.minecraft.world.scores.Scoreboard;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Mixin;
import sh.rikka.client.mods.vanillahud.VanillaHudHooks;

@Mixin(PlayerTabOverlay.class)
abstract class PlayerTabOverlayMixin {
	@WrapMethod(method = "extractRenderState")
	private void rikka$place(
		GuiGraphicsExtractor graphics, int screenWidth, Scoreboard scoreboard, @Nullable Objective displayObjective, Operation<Void> original
	) {
		VanillaHudHooks.tabList(
			(PlayerTabOverlay) (Object) this,
			graphics,
			scoreboard,
			displayObjective,
			() -> original.call(graphics, screenWidth, scoreboard, displayObjective)
		);
	}
}
