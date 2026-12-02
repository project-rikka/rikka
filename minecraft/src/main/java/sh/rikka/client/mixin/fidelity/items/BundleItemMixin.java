package sh.rikka.client.mixin.fidelity.items;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.component.DataComponents;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.BundleItem;
import net.minecraft.world.item.component.BundleContents;
import net.minecraft.world.level.Level;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(BundleItem.class)
abstract class BundleItemMixin {
	@Inject(method = "use", at = @At("HEAD"), cancellable = true)
	private void rikka$dropContentsAtOnce(Level level, Player player, InteractionHand hand, CallbackInfoReturnable<InteractionResult> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_21)) {
			BundleContents contents = player.getItemInHand(hand).get(DataComponents.BUNDLE_CONTENTS);
			callback.setReturnValue(contents == null || contents.isEmpty() ? InteractionResult.FAIL : InteractionResult.SUCCESS);
		}
	}

	@ModifyReturnValue(method = "use", at = @At("RETURN"))
	private InteractionResult rikka$consumeWhileHolding(InteractionResult result) {
		return ServerVersion.atMost(ProtocolVersion.v1_21_2) ? InteractionResult.CONSUME : result;
	}
}
