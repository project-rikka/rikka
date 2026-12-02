package sh.rikka.client.mixin.protocol;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.multiplayer.MultiPlayerGameMode;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.phys.BlockHitResult;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ServerVersion;
import sh.rikka.client.protocol.via.UsedItemProvider;

@Mixin(MultiPlayerGameMode.class)
abstract class MultiPlayerGameModeMixin {
	@Inject(method = "useItem", at = @At("HEAD"))
	private void rikka$recordUse(Player player, InteractionHand hand, CallbackInfoReturnable<InteractionResult> callback) {
		if (hand == InteractionHand.MAIN_HAND && ServerVersion.atMost(ProtocolVersion.v1_8)) {
			UsedItemProvider.used(player.getItemInHand(hand));
		}
	}

	@Inject(method = "useItemOn", at = @At("HEAD"))
	private void rikka$recordPlacement(LocalPlayer player, InteractionHand hand, BlockHitResult hit, CallbackInfoReturnable<InteractionResult> callback) {
		if (hand == InteractionHand.MAIN_HAND && ServerVersion.atMost(ProtocolVersion.v1_8)) {
			UsedItemProvider.used(player.getItemInHand(hand));
		}
	}
}
