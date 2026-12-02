package sh.rikka.client.fidelity.movement;

import com.viaversion.viaversion.api.connection.UserConnection;
import com.viaversion.viaversion.api.protocol.packet.PacketWrapper;
import com.viaversion.viaversion.api.type.Types;
import com.viaversion.viaversion.protocols.v1_21_11to26_1.Protocol1_21_11To26_1;
import com.viaversion.viaversion.protocols.v1_21_11to26_1.storage.ProtocolStorables26_1;
import com.viaversion.viaversion.protocols.v1_21_4to1_21_5.packet.ServerboundPackets1_21_5;
import com.viaversion.viaversion.protocols.v1_21_5to1_21_6.Protocol1_21_5To1_21_6;
import com.viaversion.viaversion.protocols.v1_21_11to26_1.packet.ServerboundPackets26_1;
import com.viaversion.viaversion.protocols.v26_2to26_3.Protocol26_2To26_3;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.world.entity.player.Input;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.protocol.TranslatedConnection;

public final class LegacyInputPackets {
	private static final int FORWARD = 1;
	private static final int BACKWARD = 1 << 1;
	private static final int LEFT = 1 << 2;
	private static final int RIGHT = 1 << 3;
	private static final int JUMP = 1 << 4;
	private static final int SHIFT = 1 << 5;
	private static final int SPRINT = 1 << 6;
	private static final int PRESS_SHIFT_KEY = 0;
	private static final int RELEASE_SHIFT_KEY = 1;
	private static final int NO_JUMP_BOOST = 0;

	private LegacyInputPackets() {
	}

	public static void sendInput(Input input) {
		UserConnection user = user();
		if (user == null) {
			return;
		}
		int flags = (input.forward() ? FORWARD : 0)
			| (input.backward() ? BACKWARD : 0)
			| (input.left() ? LEFT : 0)
			| (input.right() ? RIGHT : 0)
			| (input.jump() ? JUMP : 0)
			| (input.shift() ? SHIFT : 0)
			| (input.sprint() ? SPRINT : 0);
		PacketWrapper packet = PacketWrapper.create(ServerboundPackets1_21_5.PLAYER_INPUT, user);
		packet.write(Types.BYTE, (byte) flags);
		rememberSneaking(user, input.shift());
		packet.scheduleSendToServer(Protocol1_21_5To1_21_6.class);
	}

	public static void sendShiftKey(int entityId, boolean pressed) {
		UserConnection user = user();
		if (user == null) {
			return;
		}
		PacketWrapper packet = PacketWrapper.create(ServerboundPackets1_21_5.PLAYER_COMMAND, user);
		packet.write(Types.VAR_INT, entityId);
		packet.write(Types.VAR_INT, pressed ? PRESS_SHIFT_KEY : RELEASE_SHIFT_KEY);
		packet.write(Types.VAR_INT, NO_JUMP_BOOST);
		packet.scheduleSendToServer(Protocol1_21_5To1_21_6.class);
	}

	public static void sendTeleportConfirmation(int teleportId) {
		UserConnection user = user();
		if (user == null) {
			return;
		}
		PacketWrapper packet = PacketWrapper.create(ServerboundPackets26_1.ACCEPT_TELEPORTATION, user);
		packet.write(Types.VAR_INT, teleportId);
		packet.scheduleSendToServer(Protocol26_2To26_3.class);
	}

	private static void rememberSneaking(UserConnection user, boolean sneaking) {
		user.getChannel().eventLoop().execute(() -> {
			ProtocolStorables26_1 storables = user.storables(Protocol1_21_11To26_1.class);
			storables.setSneaking(sneaking);
		});
	}

	private static @Nullable UserConnection user() {
		ClientPacketListener listener = Minecraft.getInstance().getConnection();
		return listener == null ? null : ((TranslatedConnection) listener.getConnection()).rikka$user();
	}
}
