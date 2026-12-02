package sh.rikka.client.mixin.fidelity.movement;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.entity.vehicle.ContainerEntity;
import net.minecraft.world.entity.vehicle.boat.AbstractChestBoat;
import net.minecraft.world.phys.Vec3;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(AbstractChestBoat.class)
abstract class AbstractChestBoatMixin implements ContainerEntity {
	@Inject(method = "interact", at = @At("HEAD"), cancellable = true)
	private void rikka$legacySneakOpensChest(Player player, InteractionHand hand, Vec3 location, CallbackInfoReturnable<InteractionResult> callback) {
		if (player.isSecondaryUseActive() && ServerVersion.atMost(ProtocolVersion.v1_21_5)) {
			callback.setReturnValue(this.interactWithContainerVehicle(player));
		}
	}
}
