package sh.rikka.client.mixin.fidelity.combat;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.animal.Animal;
import net.minecraft.world.entity.animal.bee.Bee;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.level.Level;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(Bee.class)
abstract class BeeMixin extends Animal {
	private BeeMixin(EntityType<? extends Animal> type, Level level) {
		super(type, level);
	}

	@Inject(method = "mobInteract", at = @At("HEAD"), cancellable = true)
	private void rikka$noCuringWithFlowers(Player player, InteractionHand hand, CallbackInfoReturnable<InteractionResult> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_21_2)) {
			callback.setReturnValue(super.mobInteract(player, hand));
		}
	}
}
