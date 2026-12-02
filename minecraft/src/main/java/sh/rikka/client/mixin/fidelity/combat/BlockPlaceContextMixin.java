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
import sh.rikka.client.protocol.ServerVersion;

@Mixin(BlockPlaceContext.class)
abstract class BlockPlaceContextMixin {
	@Unique
	private static final double CENTERED = 0.5;

	@Unique
	private static final double CORNERED = 0.0;

	@Unique
	private static final double VERTICAL_FACING_REACH = 2.0;

	@Inject(method = "getNearestLookingDirection", at = @At("HEAD"), cancellable = true)
	private void rikka$facingFromPlayer(CallbackInfoReturnable<Direction> callback) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_12_2)) {
			return;
		}
		BlockPlaceContext context = (BlockPlaceContext) (Object) this;
		Player player = context.getPlayer();
		BlockPos pos = context.getClickedPos();
		double center = ServerVersion.newerThan(ProtocolVersion.v1_10) ? CENTERED : CORNERED;
		if (Math.abs(player.getX() - (pos.getX() + center)) < VERTICAL_FACING_REACH && Math.abs(player.getZ() - (pos.getZ() + center)) < VERTICAL_FACING_REACH) {
			double eyeY = player.getY() + player.getEyeHeight(player.getPose());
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
