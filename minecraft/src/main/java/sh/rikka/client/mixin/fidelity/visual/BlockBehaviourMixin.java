package sh.rikka.client.mixin.fidelity.visual;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import com.llamalad7.mixinextras.sugar.Local;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.level.block.state.BlockBehaviour;
import net.minecraft.world.level.block.state.BlockState;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(BlockBehaviour.class)
abstract class BlockBehaviourMixin {
	private static final int FLUID_LIGHT_DAMPENING = 3;

	@ModifyReturnValue(method = "getLightDampening", at = @At("RETURN"))
	private int rikka$fluidLightDampening(int dampening, @Local(argsOnly = true) BlockState state) {
		if (dampening == 1 && ServerVersion.atMost(ProtocolVersion.v1_12_2) && !state.getFluidState().isEmpty()) {
			return FLUID_LIGHT_DAMPENING;
		}

		return dampening;
	}
}
