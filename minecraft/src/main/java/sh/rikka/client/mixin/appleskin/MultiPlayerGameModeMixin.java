package sh.rikka.client.mixin.appleskin;

import net.minecraft.client.multiplayer.MultiPlayerGameMode;
import net.minecraft.core.BlockPos;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.mods.appleskin.AppleSkinHooks;

@Mixin(MultiPlayerGameMode.class)
abstract class MultiPlayerGameModeMixin {
	@Inject(method = "destroyBlock", at = @At("RETURN"))
	private void rikka$blockBroken(BlockPos pos, CallbackInfoReturnable<Boolean> callback) {
		if (callback.getReturnValueZ()) {
			AppleSkinHooks.blockBroken();
		}
	}
}
