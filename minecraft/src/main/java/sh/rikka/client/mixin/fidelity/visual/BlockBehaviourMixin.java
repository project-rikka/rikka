package sh.rikka.client.mixin.fidelity.visual;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import com.llamalad7.mixinextras.sugar.Local;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.state.BlockBehaviour;
import net.minecraft.world.level.block.state.BlockState;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(BlockBehaviour.class)
abstract class BlockBehaviourMixin {
	private static final int TRANSLUCENT_LIGHT_DAMPENING = 3;

	@ModifyReturnValue(method = "getLightDampening", at = @At("RETURN"))
	private int rikka$legacyLightDampening(int dampening, @Local(argsOnly = true) BlockState state) {
		if (ServerVersion.atMost(ProtocolVersion.v1_12_2) && (state.is(Blocks.WATER) || state.is(Blocks.ICE) || state.is(Blocks.FROSTED_ICE))) {
			return TRANSLUCENT_LIGHT_DAMPENING;
		}

		return dampening;
	}
}
