package sh.rikka.client.mixin.appleskin;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.mojang.renderpearl.api.pipeline.RenderPipeline;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.Hud;
import net.minecraft.resources.Identifier;
import net.minecraft.world.entity.player.Player;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.ModifyArg;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.mods.appleskin.AppleSkinHooks;

@Mixin(Hud.class)
abstract class HudMixin {
	@Inject(method = "extractFood", at = @At("HEAD"))
	private void rikka$foodBegin(GuiGraphicsExtractor graphics, Player player, int yLineBase, int xRight, CallbackInfo callback) {
		AppleSkinHooks.foodBegin(graphics, yLineBase, xRight);
	}

	@WrapOperation(
		method = "extractFood",
		at = @At(
			value = "INVOKE",
			target = "Lnet/minecraft/client/gui/GuiGraphicsExtractor;blitSprite(Lcom/mojang/renderpearl/api/pipeline/RenderPipeline;Lnet/minecraft/resources/Identifier;IIII)V",
			ordinal = 0
		)
	)
	private void rikka$foodIcon(
		GuiGraphicsExtractor graphics, RenderPipeline pipeline, Identifier sprite, int x, int y, int width, int height, Operation<Void> original
	) {
		original.call(graphics, pipeline, sprite, x, y, width, height);
		AppleSkinHooks.foodIcon(x, y);
	}

	@Inject(method = "extractFood", at = @At("RETURN"))
	private void rikka$foodEnd(GuiGraphicsExtractor graphics, Player player, int yLineBase, int xRight, CallbackInfo callback) {
		AppleSkinHooks.foodEnd(graphics, player);
	}

	@Inject(method = "extractHearts", at = @At("HEAD"))
	private void rikka$heartsBegin(
		GuiGraphicsExtractor graphics,
		Player player,
		int xLeft,
		int yLineBase,
		int healthRowHeight,
		int heartOffsetIndex,
		float maxHealth,
		int currentHealth,
		int oldHealth,
		int absorption,
		boolean blink,
		CallbackInfo callback
	) {
		AppleSkinHooks.heartsBegin(maxHealth);
	}

	@ModifyArg(
		method = "extractHearts",
		at = @At(
			value = "INVOKE",
			target = "Lnet/minecraft/client/gui/Hud;extractHeart(Lnet/minecraft/client/gui/GuiGraphicsExtractor;Lnet/minecraft/client/gui/Hud$HeartType;IIZZZ)V",
			ordinal = 0
		),
		index = 2
	)
	private int rikka$heartX(int x) {
		AppleSkinHooks.heartX(x);
		return x;
	}

	@ModifyArg(
		method = "extractHearts",
		at = @At(
			value = "INVOKE",
			target = "Lnet/minecraft/client/gui/Hud;extractHeart(Lnet/minecraft/client/gui/GuiGraphicsExtractor;Lnet/minecraft/client/gui/Hud$HeartType;IIZZZ)V",
			ordinal = 0
		),
		index = 3
	)
	private int rikka$heartY(int y) {
		AppleSkinHooks.heartY(y);
		return y;
	}

	@Inject(method = "extractHearts", at = @At("RETURN"))
	private void rikka$heartsEnd(
		GuiGraphicsExtractor graphics,
		Player player,
		int xLeft,
		int yLineBase,
		int healthRowHeight,
		int heartOffsetIndex,
		float maxHealth,
		int currentHealth,
		int oldHealth,
		int absorption,
		boolean blink,
		CallbackInfo callback
	) {
		AppleSkinHooks.heartsEnd(graphics, player, currentHealth, maxHealth);
	}
}
