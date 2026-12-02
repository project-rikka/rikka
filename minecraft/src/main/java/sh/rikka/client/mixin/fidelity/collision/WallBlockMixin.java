package sh.rikka.client.mixin.fidelity.collision;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.util.List;
import net.minecraft.core.Direction;
import net.minecraft.world.level.block.WallBlock;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.block.state.properties.EnumProperty;
import net.minecraft.world.level.block.state.properties.WallSide;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.collision.LegacyConnections;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(WallBlock.class)
abstract class WallBlockMixin {
	@Unique
	private static final List<EnumProperty<WallSide>> rikka$SIDES = List.of(WallBlock.NORTH, WallBlock.EAST, WallBlock.SOUTH, WallBlock.WEST);

	@ModifyReturnValue(method = "connectsTo", at = @At("RETURN"))
	private boolean rikka$legacyConnection(boolean connects, BlockState state, boolean faceSolid, Direction direction) {
		if (!ServerVersion.isTranslated()) {
			return connects;
		}
		return LegacyConnections.wall(ServerVersion.current(), state, faceSolid, direction, connects);
	}

	@ModifyReturnValue(method = "getStateForPlacement", at = @At("RETURN"))
	private @Nullable BlockState rikka$legacyPlacement(@Nullable BlockState state) {
		return state != null && ServerVersion.atMost(ProtocolVersion.v1_15_2) ? rikka$lowerTallSides(state) : state;
	}

	@ModifyReturnValue(
		method = "updateShape(Lnet/minecraft/world/level/block/state/BlockState;Lnet/minecraft/world/level/LevelReader;Lnet/minecraft/world/level/ScheduledTickAccess;Lnet/minecraft/core/BlockPos;Lnet/minecraft/core/Direction;Lnet/minecraft/core/BlockPos;Lnet/minecraft/world/level/block/state/BlockState;Lnet/minecraft/util/RandomSource;)Lnet/minecraft/world/level/block/state/BlockState;",
		at = @At("RETURN")
	)
	private BlockState rikka$legacyUpdate(BlockState state) {
		return ServerVersion.atMost(ProtocolVersion.v1_15_2) ? rikka$lowerTallSides(state) : state;
	}

	@Unique
	private static BlockState rikka$lowerTallSides(BlockState state) {
		BlockState result = state;
		boolean raised = false;
		for (EnumProperty<WallSide> side : rikka$SIDES) {
			if (result.getValue(side) == WallSide.TALL) {
				result = result.setValue(side, WallSide.LOW);
				raised = true;
			}
		}
		return raised ? result.setValue(WallBlock.UP, true) : result;
	}
}
