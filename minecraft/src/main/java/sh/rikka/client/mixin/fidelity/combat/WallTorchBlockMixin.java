package sh.rikka.client.mixin.fidelity.combat;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.world.level.LevelReader;
import net.minecraft.world.level.block.WallTorchBlock;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.collision.LegacyBlockProperties;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(WallTorchBlock.class)
abstract class WallTorchBlockMixin {
	@ModifyReturnValue(method = "canSurvive(Lnet/minecraft/world/level/LevelReader;Lnet/minecraft/core/BlockPos;Lnet/minecraft/core/Direction;)Z", at = @At("RETURN"))
	private static boolean rikka$torchRefusesLegacySupports(boolean survives, LevelReader level, BlockPos pos, Direction facing) {
		if (!survives || !ServerVersion.atMost(ProtocolVersion.v1_14)) {
			return survives;
		}
		return !LegacyBlockProperties.refusesAttachment(level.getBlockState(pos.relative(facing.getOpposite())).getBlock());
	}
}
