package sh.rikka.client.mixin.fidelity.combat;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.EnderpearlItem;
import net.minecraft.world.level.Level;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(EnderpearlItem.class)
abstract class EnderpearlItemMixin {
	@Inject(method = "use", at = @At("HEAD"), cancellable = true)
	private void rikka$noPearlsInCreative(Level level, Player player, InteractionHand hand, CallbackInfoReturnable<InteractionResult> callback) {
		if (player.getAbilities().instabuild && ServerVersion.atMost(ProtocolVersion.v1_8)) {
			callback.setReturnValue(InteractionResult.PASS);
		}
	}
}
