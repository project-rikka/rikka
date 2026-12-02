package sh.rikka.client.mixin.fidelity.movement;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.Pose;
import net.minecraft.world.entity.animal.golem.AbstractGolem;
import net.minecraft.world.entity.monster.Shulker;
import net.minecraft.world.level.Level;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(Shulker.class)
abstract class ShulkerMixin extends AbstractGolem {
	protected ShulkerMixin(EntityType<? extends AbstractGolem> type, Level level) {
		super(type, level);
	}

	@Inject(method = "getDefaultDimensions", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyFixedDimensions(Pose pose, CallbackInfoReturnable<EntityDimensions> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v26_1)) {
			callback.setReturnValue(super.getDefaultDimensions(pose));
		}
	}
}
