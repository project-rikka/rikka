package sh.rikka.client.mixin.fidelity.combat;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.BlockPos;
import net.minecraft.world.level.LevelReader;
import net.minecraft.world.level.block.TripWireHookBlock;
import net.minecraft.world.level.block.state.BlockState;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.collision.LegacyBlockProperties;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(TripWireHookBlock.class)
abstract class TripWireHookBlockMixin {
	@ModifyReturnValue(method = "canSurvive", at = @At("RETURN"))
	private boolean rikka$hookRefusesLegacySupports(boolean survives, BlockState state, LevelReader level, BlockPos pos) {
		if (!survives || !ServerVersion.atMost(ProtocolVersion.v1_14)) {
			return survives;
		}
		BlockPos support = pos.relative(state.getValue(TripWireHookBlock.FACING).getOpposite());
		return !LegacyBlockProperties.refusesAttachment(level.getBlockState(support).getBlock());
	}
}
