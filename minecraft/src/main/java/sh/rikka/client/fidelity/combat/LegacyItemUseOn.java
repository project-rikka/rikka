package sh.rikka.client.fidelity.combat;

import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.network.protocol.game.ServerboundUseItemOnPacket;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.item.BlockItem;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.context.UseOnContext;
import net.minecraft.world.phys.BlockHitResult;

public final class LegacyItemUseOn {
	private LegacyItemUseOn() {
	}

	public static InteractionResult perform(ClientPacketListener connection, LocalPlayer player, InteractionHand hand, BlockHitResult hit, int sequence, boolean creative) {
		ItemStack stack = player.getItemInHand(hand);
		if (stack.getItem() instanceof BlockItem blockItem
			&& LegacyPlacement.appliesTo(blockItem.getBlock())
			&& !LegacyPlacement.canPlaceBlockOnSide(player.level(), hit.getBlockPos(), hit.getDirection(), blockItem.getBlock())) {
			return InteractionResult.PASS;
		}
		connection.send(new ServerboundUseItemOnPacket(hand, hit, sequence));
		if (stack.isEmpty() || player.getCooldowns().isOnCooldown(stack)) {
			return InteractionResult.PASS;
		}
		UseOnContext context = new UseOnContext(player, hand, hit);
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
}
