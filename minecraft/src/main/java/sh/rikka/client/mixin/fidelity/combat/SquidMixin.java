package sh.rikka.client.mixin.fidelity.combat;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.entity.animal.squid.Squid;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(Squid.class)
abstract class SquidMixin {
	@ModifyReturnValue(method = "canBeLeashed", at = @At("RETURN"))
	private boolean rikka$noLeashedSquids(boolean leashable) {
		return leashable && !ServerVersion.atMost(ProtocolVersion.v1_16_4);
	}
}
