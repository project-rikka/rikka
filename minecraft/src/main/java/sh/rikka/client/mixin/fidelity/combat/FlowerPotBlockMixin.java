package sh.rikka.client.mixin.fidelity.combat;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.util.Map;
import net.minecraft.core.BlockPos;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.BlockItem;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.FlowerPotBlock;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.phys.BlockHitResult;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(FlowerPotBlock.class)
abstract class FlowerPotBlockMixin {
	@Shadow
	@Final
	private static Map<Block, Block> POTTED_BY_CONTENT;

	@Shadow
	private boolean isEmpty() {
		throw new AssertionError();
	}

	@Shadow
	protected abstract InteractionResult useWithoutItem(BlockState state, Level level, BlockPos pos, Player player, BlockHitResult hit);

	@Inject(method = "useItemOn", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyPotting(ItemStack stack, BlockState state, Level level, BlockPos pos, Player player, InteractionHand hand, BlockHitResult hit, CallbackInfoReturnable<InteractionResult> callback) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_20_3)) {
			return;
		}
		boolean empty = this.isEmpty();
		boolean pottable = stack.getItem() instanceof BlockItem item && POTTED_BY_CONTENT.containsKey(item.getBlock());
		if (empty && pottable) {
			return;
		}
		if (ServerVersion.atMost(ProtocolVersion.v1_10)) {
			callback.setReturnValue(InteractionResult.PASS);
		} else if (ServerVersion.atMost(ProtocolVersion.v1_12_2)) {
			callback.setReturnValue(empty ? InteractionResult.PASS : this.useWithoutItem(state, level, pos, player, hit));
		} else if (!empty && !pottable) {
			callback.setReturnValue(this.useWithoutItem(state, level, pos, player, hit));
		} else {
			callback.setReturnValue(ServerVersion.atMost(ProtocolVersion.v1_15_2) ? InteractionResult.SUCCESS : InteractionResult.CONSUME);
		}
	}
}
