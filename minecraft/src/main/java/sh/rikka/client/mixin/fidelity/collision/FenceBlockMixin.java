package sh.rikka.client.mixin.fidelity.collision;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import net.minecraft.core.Direction;
import net.minecraft.world.level.block.FenceBlock;
import net.minecraft.world.level.block.state.BlockState;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.collision.LegacyConnections;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(FenceBlock.class)
abstract class FenceBlockMixin {
	@ModifyReturnValue(method = "connectsTo", at = @At("RETURN"))
	private boolean rikka$legacyConnection(boolean connects, BlockState state, boolean faceSolid, Direction direction) {
		if (!ServerVersion.isTranslated()) {
			return connects;
		}
		return LegacyConnections.fence(ServerVersion.current(), ((FenceBlock) (Object) this).defaultBlockState(), state, faceSolid, direction, connects);
	}
}
