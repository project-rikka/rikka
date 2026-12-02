package sh.rikka.client.mixin.fidelity.combat;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.BlockPos;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.attribute.EnvironmentAttributes;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.RespawnAnchorBlock;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.phys.BlockHitResult;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(RespawnAnchorBlock.class)
abstract class RespawnAnchorBlockMixin {
	@ModifyReturnValue(method = "useWithoutItem", at = @At("RETURN"))
	private InteractionResult rikka$swingWhenExploding(InteractionResult result, BlockState state, Level level, BlockPos pos, Player player, BlockHitResult hit) {
		if (result == InteractionResult.CONSUME && ServerVersion.atMost(ProtocolVersion.v1_21_9) && !level.environmentAttributes().getValue(EnvironmentAttributes.RESPAWN_ANCHOR_WORKS, pos)) {
			return InteractionResult.SUCCESS;
		}
		return result;
	}
}
