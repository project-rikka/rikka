package sh.rikka.client.fidelity.combat;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.util.Iterator;
import java.util.LinkedHashMap;
import java.util.Map;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.core.BlockPos;
import net.minecraft.network.protocol.game.ServerboundPlayerActionPacket;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.phys.Vec3;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.protocol.ServerVersion;

public final class BlockBreakAcknowledgements {
	private static final int MAX_PENDING = 50;
	private static final Map<Pending, PlayerState> PENDING = new LinkedHashMap<>();

	private BlockBreakAcknowledgements() {
	}

	public static boolean isTracked() {
		return ServerVersion.between(ProtocolVersion.v1_14_4, ProtocolVersion.v1_18_2);
	}

	public static void track(ServerboundPlayerActionPacket packet) {
		ServerboundPlayerActionPacket.Action action = packet.getAction();
		LocalPlayer player = Minecraft.getInstance().player;
		if (player == null || !isDigging(action)) {
			return;
		}
		boolean keepsRotation = ServerVersion.newerThan(ProtocolVersion.v1_16_1);
		PENDING.put(new Pending(packet.getPos().immutable(), action), new PlayerState(player.position(), keepsRotation, player.getYRot(), player.getXRot()));
		trim();
	}

	public static void acknowledge(BlockPos pos, BlockState expected, ServerboundPlayerActionPacket.Action action, boolean accepted) {
		Minecraft minecraft = Minecraft.getInstance();
		LocalPlayer player = minecraft.player;
		ClientLevel level = minecraft.level;
		if (player == null || level == null) {
			return;
		}
		@Nullable PlayerState before = PENDING.remove(new Pending(pos, action));
		BlockState actual = level.getBlockState(pos);
		boolean mismatch = before == null || !accepted || action != ServerboundPlayerActionPacket.Action.START_DESTROY_BLOCK && actual != expected;
		if (mismatch && (actual != expected || ServerVersion.atMost(ProtocolVersion.v1_15_2))) {
			level.setBlock(pos, expected, Block.UPDATE_ALL | Block.UPDATE_KNOWN_SHAPE);
			if (before != null && (ServerVersion.atMost(ProtocolVersion.v1_16_1) || player.level() == level && player.isColliding(pos, expected))) {
				before.restore(player);
			}
		}
		trim();
	}

	private static boolean isDigging(ServerboundPlayerActionPacket.Action action) {
		return switch (action) {
			case START_DESTROY_BLOCK, ABORT_DESTROY_BLOCK, STOP_DESTROY_BLOCK -> true;
			default -> false;
		};
	}

	private static void trim() {
		Iterator<Pending> oldest = PENDING.keySet().iterator();
		while (PENDING.size() >= MAX_PENDING && oldest.hasNext()) {
			oldest.next();
			oldest.remove();
		}
	}

	private record Pending(BlockPos pos, ServerboundPlayerActionPacket.Action action) {
	}

	private record PlayerState(Vec3 position, boolean keepsRotation, float yRot, float xRot) {
		void restore(LocalPlayer player) {
			if (this.keepsRotation) {
				player.absSnapTo(this.position.x, this.position.y, this.position.z, this.yRot, this.xRot);
			} else {
				player.absSnapTo(this.position.x, this.position.y, this.position.z);
			}
		}
	}
}
