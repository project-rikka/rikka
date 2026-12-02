package sh.rikka.client.mixin.fidelity.combat;

import com.llamalad7.mixinextras.injector.v2.WrapWithCondition;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.EnderEyeItem;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(EnderEyeItem.class)
abstract class EnderEyeItemMixin {
	@WrapWithCondition(method = "use", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/player/Player;startUsingItem(Lnet/minecraft/world/InteractionHand;)V"))
	private boolean rikka$throwWithoutUsing(Player player, InteractionHand hand) {
		return ServerVersion.atLeast(ProtocolVersion.v1_11);
	}
}
