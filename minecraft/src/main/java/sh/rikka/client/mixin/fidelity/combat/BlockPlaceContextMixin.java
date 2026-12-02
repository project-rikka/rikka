package sh.rikka.client.mixin.fidelity.combat;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.context.BlockPlaceContext;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.fidelity.combat.LegacyBlockClasses;
import sh.rikka.client.fidelity.movement.LegacyEyeHeight;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(BlockPlaceContext.class)
abstract class BlockPlaceContextMixin {
	@Unique
	private static final float CENTERED = 0.5F;

	@Unique
	private static final double VERTICAL_FACING_REACH = 2.0;

	@Unique
	private static final float VERTICAL_FACING_REACH_1_10 = 2.0F;

	@Inject(method = "getNearestLookingDirection", at = @At("HEAD"), cancellable = true)
	private void rikka$facingFromPlayer(CallbackInfoReturnable<Direction> callback) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_12_2)) {
			return;
		}
		BlockPlaceContext context = (BlockPlaceContext) (Object) this;
		Player player = context.getPlayer();
		BlockPos pos = context.getClickedPos();
		if (rikka$nearColumn(player, pos)) {
			double eyeY = LegacyEyeHeight.placementEyeY(player);
			if (eyeY - pos.getY() > VERTICAL_FACING_REACH) {
				callback.setReturnValue(Direction.DOWN);
				return;
			}
			if (pos.getY() - eyeY > 0.0) {
				callback.setReturnValue(Direction.UP);
				return;
			}
		}
		callback.setReturnValue(player.getDirection());
	}

	@Unique
	private static boolean rikka$nearColumn(Player player, BlockPos pos) {
		if (ServerVersion.atMost(ProtocolVersion.v1_10)) {
			return Math.abs((float) player.getX() - pos.getX()) < VERTICAL_FACING_REACH_1_10 && Math.abs((float) player.getZ() - pos.getZ()) < VERTICAL_FACING_REACH_1_10;
		}
		return Math.abs(player.getX() - (pos.getX() + CENTERED)) < VERTICAL_FACING_REACH && Math.abs(player.getZ() - (pos.getZ() + CENTERED)) < VERTICAL_FACING_REACH;
	}

	@ModifyReturnValue(method = "canPlace", at = @At("RETURN"))
	private boolean rikka$anvilReplacesDecorations(boolean placeable) {
		if (placeable || !ServerVersion.atMost(ProtocolVersion.v1_12_2)) {
			return placeable;
		}
		BlockPlaceContext context = (BlockPlaceContext) (Object) this;
		return Block.byItem(context.getItemInHand().getItem()) == Blocks.ANVIL
			&& LegacyBlockClasses.isDecoration(context.getLevel().getBlockState(context.getClickedPos()).getBlock());
	}
}
