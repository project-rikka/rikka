package sh.rikka.client.fidelity.combat;

import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.core.Direction;
import net.minecraft.network.protocol.game.ServerboundUseItemOnPacket;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.item.BlockItem;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.context.BlockPlaceContext;
import net.minecraft.world.item.context.UseOnContext;
import net.minecraft.world.level.block.SnowLayerBlock;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.phys.BlockHitResult;

public final class LegacyItemUseOn {
	private static final int SINGLE_SNOW_LAYER = 1;

	private LegacyItemUseOn() {
	}

	public static InteractionResult perform(ClientPacketListener connection, LocalPlayer player, InteractionHand hand, BlockHitResult hit, int sequence, boolean creative) {
		ItemStack stack = player.getItemInHand(hand);
		BlockHitResult target = hit;
		if (stack.getItem() instanceof BlockItem blockItem) {
			target = onSnowLayer(player, hit);
			BlockPlaceContext placement = new BlockPlaceContext(new UseOnContext(player, hand, target));
			if (!placement.canPlace() || ((PlacementStateProbe) blockItem).rikka$placementState(placement) == null) {
				return InteractionResult.PASS;
			}
		}
		connection.send(new ServerboundUseItemOnPacket(hand, hit, sequence));
		if (stack.isEmpty() || player.getCooldowns().isOnCooldown(stack)) {
			return InteractionResult.PASS;
		}
		UseOnContext context = new UseOnContext(player, hand, target);
		InteractionResult result;
		if (creative) {
			int count = stack.getCount();
			result = stack.useOn(context);
			stack.setCount(count);
		} else {
			result = stack.useOn(context);
		}
		return result.consumesAction() ? result : InteractionResult.PASS;
	}

	private static BlockHitResult onSnowLayer(LocalPlayer player, BlockHitResult hit) {
		BlockState clicked = player.level().getBlockState(hit.getBlockPos());
		if (clicked.getBlock() instanceof SnowLayerBlock && clicked.getValue(SnowLayerBlock.LAYERS) == SINGLE_SNOW_LAYER) {
			return hit.withDirection(Direction.UP);
		}
		return hit;
	}
}
