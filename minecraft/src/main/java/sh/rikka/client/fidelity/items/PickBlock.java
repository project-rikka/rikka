package sh.rikka.client.fidelity.items;

import com.viaversion.viaversion.api.protocol.packet.PacketWrapper;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import com.viaversion.viaversion.api.type.Types;
import com.viaversion.viaversion.protocols.v1_21_2to1_21_4.Protocol1_21_2To1_21_4;
import com.viaversion.viaversion.protocols.v1_21to1_21_2.packet.ServerboundPackets1_21_2;
import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.core.BlockPos;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.component.DataComponents;
import net.minecraft.network.chat.Component;
import net.minecraft.util.ProblemReporter;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.boss.enderdragon.EndCrystal;
import net.minecraft.world.entity.decoration.ArmorStand;
import net.minecraft.world.entity.decoration.ItemFrame;
import net.minecraft.world.entity.decoration.LeashFenceKnotEntity;
import net.minecraft.world.entity.decoration.painting.Painting;
import net.minecraft.world.entity.vehicle.boat.AbstractBoat;
import net.minecraft.world.entity.vehicle.minecart.AbstractMinecart;
import net.minecraft.world.entity.player.Inventory;
import net.minecraft.world.item.BlockItem;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.SpawnEggItem;
import net.minecraft.world.item.component.ItemLore;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.storage.TagValueOutput;
import sh.rikka.client.RikkaClient;
import sh.rikka.client.protocol.ServerConnection;
import sh.rikka.client.protocol.ServerVersion;

public final class PickBlock {
	private static final int HOTBAR_MENU_START = 36;
	private static final String DATA_MARKER = "(+NBT)";

	private PickBlock() {
	}

	public static boolean applies() {
		return ServerVersion.atMost(ProtocolVersion.v1_21_2);
	}

	public static void block(BlockPos pos, boolean includeData) {
		Minecraft minecraft = Minecraft.getInstance();
		ClientLevel level = minecraft.level;
		LocalPlayer player = minecraft.player;
		if (level == null || player == null) {
			return;
		}
		BlockState state = level.getBlockState(pos);
		if (state.isAir()) {
			return;
		}
		ItemStack stack = state.getCloneItemStack(level, pos, false);
		if (stack.isEmpty() || !ItemAvailability.exists(stack.getItem())) {
			return;
		}
		boolean creative = player.getAbilities().instabuild;
		boolean withData = creative && includeData && state.hasBlockEntity();
		BlockEntity entity = withData ? level.getBlockEntity(pos) : null;
		if (entity != null) {
			addBlockEntityData(stack, entity, level.registryAccess());
		}
		pick(player, stack, creative, entity != null);
	}

	public static void entity(Entity entity) {
		LocalPlayer player = Minecraft.getInstance().player;
		if (player == null || !player.getAbilities().instabuild) {
			return;
		}
		ItemStack stack = entity.getPickResult();
		if (stack == null || stack.isEmpty() || !pickable(entity, stack) || !ItemAvailability.exists(stack.getItem())) {
			return;
		}
		if (entity instanceof ItemFrame && ServerVersion.atMost(ProtocolVersion.v1_8)) {
			stack = new ItemStack(stack.getItem());
		}
		pick(player, stack, true, false);
	}

	private static boolean pickable(Entity entity, ItemStack stack) {
		return entity instanceof Painting
			|| entity instanceof LeashFenceKnotEntity
			|| entity instanceof ItemFrame
			|| entity instanceof AbstractMinecart
			|| entity instanceof AbstractBoat
			|| entity instanceof ArmorStand
			|| entity instanceof EndCrystal && ServerVersion.atLeast(ProtocolVersion.v1_9)
			|| stack.getItem() instanceof SpawnEggItem;
	}

	private static void pick(LocalPlayer player, ItemStack stack, boolean creative, boolean withData) {
		if (ServerVersion.atMost(ProtocolVersion.v1_8)) {
			pickLegacy(player, stack, creative, withData);
		} else {
			pickCurrent(player, stack, creative);
		}
	}

	private static void pickLegacy(LocalPlayer player, ItemStack stack, boolean creative, boolean withData) {
		Inventory inventory = player.getInventory();
		Item item = stack.getItem();
		int found = firstSlotWith(inventory, item);
		if (Inventory.isHotbarSlot(found)) {
			inventory.setSelectedSlot(found);
		} else if (creative) {
			ItemStack previous = inventory.getItem(inventory.getSelectedSlot());
			int empty = inventory.getFreeSlot();
			if (Inventory.isHotbarSlot(empty)) {
				inventory.setSelectedSlot(empty);
			}
			int selected = inventory.getSelectedSlot();
			if (withData) {
				inventory.setItem(selected, stack);
			} else if (previous.isEmpty() || !previous.isEnchantable() || firstSlotWith(inventory, previous.getItem()) != selected) {
				int count = 1;
				if (found >= 0) {
					count = inventory.getItem(found).getCount();
					inventory.setItem(found, inventory.getItem(selected));
				}
				inventory.setItem(selected, new ItemStack(item, count));
			}
		}
		if (creative) {
			sendSelectedSlot(player);
		}
	}

	private static void pickCurrent(LocalPlayer player, ItemStack stack, boolean creative) {
		Inventory inventory = player.getInventory();
		int index = inventory.findSlotMatchingItem(stack);
		if (creative) {
			if (Inventory.isHotbarSlot(index)) {
				inventory.setSelectedSlot(index);
			} else if (index != -1) {
				inventory.pickSlot(index);
			} else {
				inventory.addAndPickItem(stack);
			}
			sendSelectedSlot(player);
		} else if (index != -1) {
			if (Inventory.isHotbarSlot(index)) {
				inventory.setSelectedSlot(index);
			} else if (ServerVersion.atLeast(ProtocolVersion.v1_9)) {
				PacketWrapper pick = PacketWrapper.create(ServerboundPackets1_21_2.PICK_ITEM, ServerConnection.requireUser());
				pick.write(Types.VAR_INT, index);
				pick.scheduleSendToServer(Protocol1_21_2To1_21_4.class);
			}
		}
	}

	private static void sendSelectedSlot(LocalPlayer player) {
		int selected = player.getInventory().getSelectedSlot();
		Minecraft.getInstance().gameMode.handleCreativeModeItemAdd(player.getItemInHand(InteractionHand.MAIN_HAND), HOTBAR_MENU_START + selected);
	}

	private static int firstSlotWith(Inventory inventory, Item item) {
		for (int slot = 0; slot < inventory.getNonEquipmentItems().size(); slot++) {
			ItemStack candidate = inventory.getItem(slot);
			if (!candidate.isEmpty() && candidate.is(item)) {
				return slot;
			}
		}
		return -1;
	}

	private static void addBlockEntityData(ItemStack stack, BlockEntity entity, RegistryAccess registries) {
		try (ProblemReporter.ScopedCollector reporter = new ProblemReporter.ScopedCollector(entity.problemPath(), RikkaClient.LOGGER)) {
			TagValueOutput output = TagValueOutput.createWithContext(reporter, registries);
			entity.saveCustomOnly(output);
			BlockItem.setBlockEntityData(stack, entity.getType(), output);
			stack.applyComponents(entity.collectComponents());
		}
		stack.set(DataComponents.LORE, new ItemLore(List.of(Component.literal(DATA_MARKER))));
	}
}
