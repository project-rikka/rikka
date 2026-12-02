package sh.rikka.client.mixin.fidelity.combat;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.animal.feline.Cat;
import net.minecraft.world.entity.player.Player;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(Cat.class)
abstract class CatMixin {
	@Inject(method = "mobInteract", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyCatInteraction(Player player, InteractionHand hand, CallbackInfoReturnable<InteractionResult> callback) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_20_3)) {
			return;
		}
		Cat cat = (Cat) (Object) this;
		if (cat.isTame() && cat.isOwnedBy(player)) {
			callback.setReturnValue(InteractionResult.SUCCESS);
			return;
		}
		boolean feeds = cat.isFood(player.getItemInHand(hand)) && (cat.getHealth() < cat.getMaxHealth() || !cat.isTame());
		callback.setReturnValue(feeds ? InteractionResult.SUCCESS : InteractionResult.PASS);
	}
}
