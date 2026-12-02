package sh.rikka.client.mixin.fidelity.combat;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.monster.creaking.Creaking;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.NameTagItem;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(NameTagItem.class)
abstract class NameTagItemMixin {
	@Inject(method = "interactLivingEntity", at = @At("HEAD"), cancellable = true)
	private void rikka$noCreakingNames(ItemStack stack, Player player, LivingEntity target, InteractionHand hand, CallbackInfoReturnable<InteractionResult> callback) {
		if (target instanceof Creaking && ServerVersion.atMost(ProtocolVersion.v1_21_4)) {
			callback.setReturnValue(InteractionResult.PASS);
		}
	}
}
