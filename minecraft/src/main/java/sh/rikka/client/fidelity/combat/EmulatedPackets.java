package sh.rikka.client.fidelity.combat;

import com.viaversion.viaversion.api.connection.UserConnection;
import com.viaversion.viaversion.api.protocol.packet.PacketWrapper;
import com.viaversion.viaversion.api.type.Types;
import com.viaversion.viaversion.protocols.v1_11_1to1_12.Protocol1_11_1To1_12;
import com.viaversion.viaversion.protocols.v1_21_11to26_1.Protocol1_21_11To26_1;
import com.viaversion.viaversion.protocols.v1_21_11to26_1.packet.ServerboundPackets26_1;
import com.viaversion.viaversion.protocols.v1_21_11to26_1.storage.ProtocolStorables26_1;
import com.viaversion.viaversion.protocols.v1_21_2to1_21_4.Protocol1_21_2To1_21_4;
import com.viaversion.viaversion.protocols.v1_21_5to1_21_6.packet.ServerboundPackets1_21_6;
import com.viaversion.viaversion.protocols.v1_21to1_21_2.packet.ServerboundPackets1_21_2;
import com.viaversion.viaversion.protocols.v1_9_1to1_9_3.packet.ServerboundPackets1_9_3;
import com.viaversion.viaversion.protocols.v26_1to26_2.Protocol26_1To26_2;
import com.viaversion.viaversion.protocols.v26_1to26_2.storage.ProtocolStorables26_2;
import com.viaversion.viaversion.protocols.v26_2to26_3.Protocol26_2To26_3;
import java.util.function.Supplier;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.phys.Vec3;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.protocol.TranslatedConnection;

public final class EmulatedPackets {
	private static final ScopedValue<Boolean> SWING_WITHHELD = ScopedValue.newInstance();
	private static final int OPEN_INVENTORY_ACHIEVEMENT = 2;
	private static final int INTERACT = 0;
	private static final int INTERACT_AT = 2;
	private static final int FAKED_SERVER_ENTITY_ID = 0;

	private EmulatedPackets() {
	}

	public static <T> T withoutSwing(Supplier<T> action) {
		return ScopedValue.where(SWING_WITHHELD, true).call(action::get);
	}

	public static boolean isSwingWithheld() {
		return SWING_WITHHELD.orElse(false);
	}

	public static void swing(InteractionHand hand) {
		UserConnection user = user();
		if (user == null) {
			return;
		}
		PacketWrapper swing = PacketWrapper.create(ServerboundPackets26_1.SWING, user);
		swing.write(Types.VAR_INT, hand.ordinal());
		swing.scheduleSendToServer(Protocol26_2To26_3.class);
	}

	public static void interactAt(int entityId, InteractionHand hand, Vec3 location, boolean secondaryAction) {
		UserConnection user = user();
		if (user == null) {
			return;
		}
		PacketWrapper interact = PacketWrapper.create(ServerboundPackets1_21_6.INTERACT, user);
		interact.write(Types.VAR_INT, serverEntityId(user, entityId));
		interact.write(Types.VAR_INT, INTERACT_AT);
		interact.write(Types.FLOAT, (float) location.x);
		interact.write(Types.FLOAT, (float) location.y);
		interact.write(Types.FLOAT, (float) location.z);
		interact.write(Types.VAR_INT, hand.ordinal());
		interact.write(Types.BOOLEAN, secondaryAction);
		interact.scheduleSendToServer(Protocol1_21_11To26_1.class);
	}

	public static void interact(int entityId, InteractionHand hand, boolean secondaryAction) {
		UserConnection user = user();
		if (user == null) {
			return;
		}
		PacketWrapper interact = PacketWrapper.create(ServerboundPackets1_21_6.INTERACT, user);
		interact.write(Types.VAR_INT, serverEntityId(user, entityId));
		interact.write(Types.VAR_INT, INTERACT);
		interact.write(Types.VAR_INT, hand.ordinal());
		interact.write(Types.BOOLEAN, secondaryAction);
		interact.scheduleSendToServer(Protocol1_21_11To26_1.class);
	}

	public static void secondaryActionOfNextAttack(boolean secondaryAction) {
		UserConnection user = user();
		if (user == null) {
			return;
		}
		user.getChannel().eventLoop().execute(() -> {
			ProtocolStorables26_1 storables = user.storables(Protocol1_21_11To26_1.class);
			storables.setSneaking(secondaryAction);
		});
	}

	public static void openInventoryAchievement() {
		UserConnection user = user();
		if (user == null) {
			return;
		}
		PacketWrapper command = PacketWrapper.create(ServerboundPackets1_9_3.CLIENT_COMMAND, user);
		command.write(Types.VAR_INT, OPEN_INVENTORY_ACHIEVEMENT);
		command.scheduleSendToServer(Protocol1_11_1To1_12.class);
	}

	public static void pickFromInventory(int slot) {
		UserConnection user = user();
		if (user == null) {
			return;
		}
		PacketWrapper pick = PacketWrapper.create(ServerboundPackets1_21_2.PICK_ITEM, user);
		pick.write(Types.VAR_INT, slot);
		pick.scheduleSendToServer(Protocol1_21_2To1_21_4.class);
	}

	private static int serverEntityId(UserConnection user, int entityId) {
		ProtocolStorables26_2 storables = user.storables(Protocol26_1To26_2.class);
		return entityId == storables.fakeEntityId() ? FAKED_SERVER_ENTITY_ID : entityId;
	}

	private static @Nullable UserConnection user() {
		ClientPacketListener listener = Minecraft.getInstance().getConnection();
		return listener == null ? null : ((TranslatedConnection) listener.getConnection()).rikka$user();
	}
}
