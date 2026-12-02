package sh.rikka.client.fidelity.combat;

import com.mojang.logging.LogUtils;
import net.minecraft.client.Minecraft;
import net.minecraft.core.BlockPos;
import net.minecraft.core.RegistryAccess;
import net.minecraft.util.ProblemReporter;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.entity.player.Inventory;
import net.minecraft.world.item.BlockItem;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.storage.TagValueOutput;
import net.minecraft.world.phys.BlockHitResult;
import net.minecraft.world.phys.EntityHitResult;
import net.minecraft.world.phys.HitResult;
import org.jspecify.annotations.Nullable;
import org.slf4j.Logger;

public final class LegacyItemPick {
	private static final Logger LOGGER = LogUtils.getLogger();
	private static final int HOTBAR_CONTAINER_OFFSET = 36;

	private LegacyItemPick() {
	}

	public static void pick(Minecraft minecraft) {
		ItemStack picked = picked(minecraft);
		if (picked == null || picked.isEmpty()) {
			return;
		}
		Inventory inventory = minecraft.player.getInventory();
		int slot = inventory.findSlotMatchingItem(picked);
		if (minecraft.player.getAbilities().instabuild) {
			if (Inventory.isHotbarSlot(slot)) {
				inventory.setSelectedSlot(slot);
			} else if (slot != -1) {
				inventory.pickSlot(slot);
			} else {
				inventory.addAndPickItem(picked);
			}
			minecraft.gameMode.handleCreativeModeItemAdd(minecraft.player.getItemInHand(InteractionHand.MAIN_HAND), HOTBAR_CONTAINER_OFFSET + inventory.getSelectedSlot());
		} else if (Inventory.isHotbarSlot(slot)) {
			inventory.setSelectedSlot(slot);
		} else if (slot != -1) {
			EmulatedPackets.pickFromInventory(slot);
		}
	}

	private static @Nullable ItemStack picked(Minecraft minecraft) {
		boolean creative = minecraft.player.getAbilities().instabuild;
		HitResult target = minecraft.hitResult;
		if (target instanceof BlockHitResult hit && target.getType() == HitResult.Type.BLOCK) {
			BlockPos pos = hit.getBlockPos();
			BlockState state = minecraft.level.getBlockState(pos);
			if (state.isAir()) {
				return null;
			}
			ItemStack stack = state.getCloneItemStack(minecraft.level, pos, false);
			if (!stack.isEmpty() && creative && minecraft.hasControlDown() && state.hasBlockEntity()) {
				BlockEntity blockEntity = minecraft.level.getBlockEntity(pos);
				if (blockEntity != null) {
					copyBlockEntity(stack, blockEntity, minecraft.level.registryAccess());
				}
			}
			return stack;
		}
		if (target instanceof EntityHitResult hit && creative) {
			return hit.getEntity().getPickResult();
		}
		return null;
	}

	private static void copyBlockEntity(ItemStack stack, BlockEntity blockEntity, RegistryAccess registries) {
		try (ProblemReporter.ScopedCollector reporter = new ProblemReporter.ScopedCollector(blockEntity.problemPath(), LOGGER)) {
			TagValueOutput output = TagValueOutput.createWithContext(reporter, registries);
			blockEntity.saveCustomOnly(output);
			BlockItem.setBlockEntityData(stack, blockEntity.getType(), output);
			stack.applyComponents(blockEntity.collectComponents());
		}
	}
}
