package sh.rikka.client.mixin.fidelity.combat;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.animal.Animal;
import net.minecraft.world.entity.animal.cow.AbstractCow;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.level.Level;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(AbstractCow.class)
abstract class AbstractCowMixin extends Animal {
	private AbstractCowMixin(EntityType<? extends Animal> type, Level level) {
		super(type, level);
	}

	@Inject(method = "mobInteract", at = @At("HEAD"), cancellable = true)
	private void rikka$noMilkingInCreative(Player player, InteractionHand hand, CallbackInfoReturnable<InteractionResult> callback) {
		if (player.getAbilities().instabuild && ServerVersion.atMost(ProtocolVersion.v1_15_2)) {
			callback.setReturnValue(super.mobInteract(player, hand));
		}
	}
}
