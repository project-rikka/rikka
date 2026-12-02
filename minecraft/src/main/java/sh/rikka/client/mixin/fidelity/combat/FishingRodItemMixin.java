package sh.rikka.client.mixin.fidelity.combat;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.FishingRodItem;
import net.minecraft.world.level.Level;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(FishingRodItem.class)
abstract class FishingRodItemMixin {
	@Inject(method = "use", at = @At("RETURN"))
	private void rikka$swingOnCast(Level level, Player player, InteractionHand hand, CallbackInfoReturnable<InteractionResult> callback) {
		if (level.isClientSide() && ServerVersion.atMost(ProtocolVersion.v1_14_4)) {
			player.swing(hand, player.getItemInHand(hand).getInteractAnimation(), false);
		}
	}
}
