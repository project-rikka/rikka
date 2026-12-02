package sh.rikka.client.fidelity.items;

import com.viaversion.viaversion.api.connection.UserConnection;
import com.viaversion.viaversion.api.minecraft.item.Item;
import com.viaversion.viaversion.api.minecraft.item.StructuredItem;
import com.viaversion.viaversion.api.protocol.packet.PacketWrapper;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import com.viaversion.viaversion.api.type.Types;
import com.viaversion.viaversion.api.type.types.version.VersionedTypes;
import com.viaversion.viaversion.protocols.v1_16_1to1_16_2.packet.ServerboundPackets1_16_2;
import com.viaversion.viaversion.protocols.v1_16_4to1_17.Protocol1_16_4To1_17;
import com.viaversion.viaversion.protocols.v1_21_2to1_21_4.packet.ServerboundPackets1_21_4;
import com.viaversion.viaversion.protocols.v1_21_4to1_21_5.Protocol1_21_4To1_21_5;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.inventory.AbstractContainerMenu;
import net.minecraft.world.inventory.ContainerInput;
import net.minecraft.world.inventory.Slot;
import net.minecraft.world.item.ItemStack;
import sh.rikka.client.RikkaClient;
import sh.rikka.client.protocol.ItemTranslator;
import sh.rikka.client.protocol.ServerConnection;
import sh.rikka.client.protocol.ServerVersion;

public final class LegacyContainerClicks {
	private static final int OUTSIDE_SLOT = -999;
	private static final int OFFHAND_SWAP_BUTTON = 40;

	private LegacyContainerClicks() {
	}

	public static boolean applies() {
		return ServerVersion.atMost(ProtocolVersion.v1_21_4);
	}

	public static void click(int containerId, int slotNum, int buttonNum, ContainerInput input, Player player) {
		AbstractContainerMenu menu = player.containerMenu;
		if (containerId != menu.containerId) {
			RikkaClient.LOGGER.warn("ignoring click in mismatching container {}, player has {}", containerId, menu.containerId);
			return;
		}
		if (input == ContainerInput.SWAP && buttonNum == OFFHAND_SWAP_BUTTON && ServerVersion.atMost(ProtocolVersion.v1_15_2)) {
			return;
		}
		List<ItemStack> before = new ArrayList<>(menu.slots.size());
		for (Slot slot : menu.slots) {
			before.add(slot.getItem().copy());
		}
		((ContainerActions) menu).rikka$beginQuickMove();
		menu.clicked(slotNum, buttonNum, input, player);
		ProtocolVersion version = ServerVersion.current();
		UserConnection user = ServerConnection.requireUser();
		if (version.olderThanOrEqualTo(ProtocolVersion.v1_16_4)) {
			send1_16(user, menu, slotNum, buttonNum, input, claimedStack(version, menu, slotNum, buttonNum, input, before));
		} else {
			send1_21_4(user, menu, slotNum, buttonNum, input, before);
		}
	}

	private static void send1_21_4(UserConnection user, AbstractContainerMenu menu, int slotNum, int buttonNum, ContainerInput input, List<ItemStack> before) {
		List<Integer> changed = new ArrayList<>();
		for (int index = 0; index < before.size(); index++) {
			if (!ItemStack.matches(before.get(index), menu.slots.get(index).getItem())) {
				changed.add(index);
			}
		}
		PacketWrapper click = PacketWrapper.create(ServerboundPackets1_21_4.CONTAINER_CLICK, user);
		click.write(Types.VAR_INT, menu.containerId);
		click.write(Types.VAR_INT, menu.getStateId());
		click.write(Types.SHORT, (short) slotNum);
		click.write(Types.BYTE, (byte) buttonNum);
		click.write(Types.VAR_INT, input.id());
		click.write(Types.VAR_INT, changed.size());
		for (int index : changed) {
			click.write(Types.SHORT, (short) index);
			click.write(VersionedTypes.V1_21_4.item, structured(menu.slots.get(index).getItem()));
		}
		click.write(VersionedTypes.V1_21_4.item, structured(menu.getCarried()));
		click.scheduleSendToServer(Protocol1_21_4To1_21_5.class);
	}

	private static Item structured(ItemStack stack) {
		Item item = ItemTranslator.toServer(stack, ProtocolVersion.v1_21_4);
		return item == null ? StructuredItem.empty() : item;
	}

	private static void send1_16(UserConnection user, AbstractContainerMenu menu, int slotNum, int buttonNum, ContainerInput input, ItemStack claimed) {
		PacketWrapper click = PacketWrapper.create(ServerboundPackets1_16_2.CONTAINER_CLICK, user);
		click.write(Types.BYTE, (byte) menu.containerId);
		click.write(Types.SHORT, (short) slotNum);
		click.write(Types.BYTE, (byte) buttonNum);
		click.write(Types.SHORT, ((ContainerActions) menu).rikka$nextActionId());
		click.write(Types.VAR_INT, input.id());
		click.write(Types.ITEM1_13_2, ItemTranslator.toServer(claimed, ProtocolVersion.v1_16_4));
		click.scheduleSendToServer(Protocol1_16_4To1_17.class);
	}

	private static ItemStack claimedStack(ProtocolVersion version, AbstractContainerMenu menu, int slotNum, int buttonNum, ContainerInput input, List<ItemStack> before) {
		boolean primaryClick = input == ContainerInput.PICKUP || input == ContainerInput.QUICK_MOVE;
		if (!primaryClick || buttonNum != 0 && buttonNum != 1 || slotNum == OUTSIDE_SLOT || slotNum < 0 || slotNum >= before.size()) {
			return ItemStack.EMPTY;
		}
		ItemStack clicked = before.get(slotNum);
		if (input == ContainerInput.PICKUP || clicked.isEmpty()) {
			return clicked;
		}
		if (version.newerThan(ProtocolVersion.v1_11_1)) {
			return ((ContainerActions) menu).rikka$quickMoveClaim();
		}
		boolean moved = false;
		for (int index = 0; index < before.size() && !moved; index++) {
			moved = !ItemStack.matches(before.get(index), menu.slots.get(index).getItem());
		}
		return moved ? clicked : ItemStack.EMPTY;
	}
}
