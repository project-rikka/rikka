package sh.rikka.client.fidelity.items;

import com.viaversion.viaversion.api.connection.UserConnection;
import com.viaversion.viaversion.api.protocol.packet.PacketWrapper;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import com.viaversion.viaversion.api.type.Types;
import com.viaversion.viaversion.protocols.v1_8to1_9.Protocol1_8To1_9;
import com.viaversion.viaversion.protocols.v1_8to1_9.data.ArmorTypes1_8;
import com.viaversion.viaversion.protocols.v1_8to1_9.packet.ClientboundPackets1_9;
import java.util.UUID;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.resources.Identifier;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.item.ItemStack;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.RikkaClient;
import sh.rikka.client.protocol.ServerConnection;
import sh.rikka.client.protocol.ServerVersion;

public final class ArmorHud1_8 {
	private static final UUID ARMOR_POINTS_ID = UUID.fromString("2AD3F246-FEE1-4E67-B886-69FD380BB150");
	private static final String GOLDEN_PREFIX = "golden_";
	private static final String LEGACY_GOLD_PREFIX = "gold_";
	private static final String ARMOR_ATTRIBUTE = "generic.armor";
	private static final EquipmentSlot[] ARMOR_SLOTS = {EquipmentSlot.HEAD, EquipmentSlot.CHEST, EquipmentSlot.LEGS, EquipmentSlot.FEET};

	private static int announcedEntity = -1;
	private static int announcedPoints;

	private ArmorHud1_8() {
	}

	public static void tick(@Nullable LocalPlayer player) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_8)) {
			return;
		}
		if (player == null) {
			announcedEntity = -1;
			return;
		}
		int armor = 0;
		for (EquipmentSlot slot : ARMOR_SLOTS) {
			ItemStack stack = player.getItemBySlot(slot);
			if (!stack.isEmpty()) {
				armor += ArmorTypes1_8.findByType(legacyType(stack)).getArmorPoints();
			}
		}
		if (armor == announcedPoints && player.getId() == announcedEntity) {
			return;
		}
		if (armor == 0 && player.getId() != announcedEntity) {
			announcedEntity = player.getId();
			announcedPoints = 0;
			return;
		}
		announcedEntity = player.getId();
		announcedPoints = armor;
		try {
			announce(ServerConnection.requireUser(), player.getId(), armor);
		} catch (RuntimeException failure) {
			RikkaClient.LOGGER.error("failed to send armor points", failure);
		}
	}

	private static String legacyType(ItemStack stack) {
		String path = BuiltInRegistries.ITEM.getKey(stack.getItem()).getPath();
		return Identifier.DEFAULT_NAMESPACE + ":" + path.replace(GOLDEN_PREFIX, LEGACY_GOLD_PREFIX);
	}

	private static void announce(UserConnection user, int entityId, int armor) {
		PacketWrapper attributes = PacketWrapper.create(ClientboundPackets1_9.UPDATE_ATTRIBUTES, user);
		attributes.write(Types.VAR_INT, entityId);
		attributes.write(Types.INT, 1);
		attributes.write(Types.STRING, ARMOR_ATTRIBUTE);
		attributes.write(Types.DOUBLE, 0.0);
		attributes.write(Types.VAR_INT, 1);
		attributes.write(Types.UUID, ARMOR_POINTS_ID);
		attributes.write(Types.DOUBLE, (double) armor);
		attributes.write(Types.BYTE, (byte) 0);
		attributes.scheduleSend(Protocol1_8To1_9.class);
	}
}
