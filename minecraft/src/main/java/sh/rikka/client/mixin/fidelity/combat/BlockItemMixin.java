package sh.rikka.client.mixin.fidelity.combat;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import com.llamalad7.mixinextras.injector.v2.WrapWithCondition;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.sounds.SoundEvent;
import net.minecraft.sounds.SoundSource;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.item.BlockItem;
import net.minecraft.world.item.context.BlockPlaceContext;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.ChestBlock;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.block.state.properties.ChestType;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.combat.PlacementStateProbe;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(BlockItem.class)
abstract class BlockItemMixin implements PlacementStateProbe {
	@Shadow
	protected abstract @Nullable BlockState getPlacementState(BlockPlaceContext context);

	@Override
	public @Nullable BlockState rikka$placementState(BlockPlaceContext context) {
		return this.getPlacementState(context);
	}

	@WrapWithCondition(method = "place", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/level/Level;playSound(Lnet/minecraft/world/entity/Entity;Lnet/minecraft/core/BlockPos;Lnet/minecraft/sounds/SoundEvent;Lnet/minecraft/sounds/SoundSource;FF)V"))
	private boolean rikka$placeSoundFromServer(Level level, @Nullable Entity except, BlockPos pos, SoundEvent sound, SoundSource source, float volume, float pitch) {
		return !ServerVersion.atMost(ProtocolVersion.v1_8);
	}

	@ModifyReturnValue(method = "canPlace", at = @At("RETURN"))
	private boolean rikka$noTripleChests(boolean placeable, BlockPlaceContext context, BlockState state) {
		if (!placeable || !ServerVersion.atMost(ProtocolVersion.v1_12_2)) {
			return placeable;
		}
		Block block = state.getBlock();
		if (block != Blocks.CHEST && block != Blocks.TRAPPED_CHEST) {
			return true;
		}
		boolean neighbourFound = false;
		for (Direction direction : Direction.Plane.HORIZONTAL) {
			BlockState neighbour = context.getLevel().getBlockState(context.getClickedPos().relative(direction));
			if (neighbour.getBlock() != block) {
				continue;
			}
			if (neighbourFound || neighbour.getValue(ChestBlock.TYPE) != ChestType.SINGLE) {
				return false;
			}
			neighbourFound = true;
		}
		return true;
	}
}
