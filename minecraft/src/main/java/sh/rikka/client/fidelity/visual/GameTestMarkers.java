package sh.rikka.client.fidelity.visual;

import com.viaversion.viaversion.api.protocol.remapper.PacketHandler;
import com.viaversion.viaversion.api.type.Types;
import io.netty.buffer.Unpooled;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.core.BlockPos;
import net.minecraft.gizmos.GizmoStyle;
import net.minecraft.gizmos.Gizmos;
import net.minecraft.gizmos.TextGizmo;
import net.minecraft.network.FriendlyByteBuf;
import net.minecraft.util.Util;
import net.minecraft.world.phys.Vec3;

public final class GameTestMarkers {
	private static final String ADD_CHANNEL = "minecraft:debug/game_test_add_marker";
	private static final String CLEAR_CHANNEL = "minecraft:debug/game_test_clear";
	private static final float PADDING = 0.02F;
	private static final double LABEL_OFFSET_X = 0.5;
	private static final double LABEL_OFFSET_Y = 1.2;
	private static final double LABEL_OFFSET_Z = 0.5;
	private static final float LABEL_SCALE = 0.16F;

	private static final List<Marker> MARKERS = new ArrayList<>();

	private GameTestMarkers() {
	}

	public static PacketHandler intercept() {
		return wrapper -> {
			String channel = wrapper.passthrough(Types.STRING);
			if (ADD_CHANNEL.equals(channel)) {
				FriendlyByteBuf buffer = new FriendlyByteBuf(Unpooled.wrappedBuffer(wrapper.read(Types.REMAINING_BYTES)));
				BlockPos position = buffer.readBlockPos();
				int color = buffer.readInt();
				String text = buffer.readUtf();
				int duration = buffer.readInt();
				wrapper.cancel();
				Minecraft.getInstance().execute(() -> add(position, color, text, duration));
			} else if (CLEAR_CHANNEL.equals(channel)) {
				wrapper.cancel();
				Minecraft.getInstance().execute(GameTestMarkers::clear);
			}
		};
	}

	public static void clear() {
		MARKERS.clear();
	}

	public static void emit() {
		long now = Util.getMillis();
		MARKERS.removeIf(marker -> now > marker.removeAt);
		for (Marker marker : MARKERS) {
			Gizmos.cuboid(marker.position, PADDING, GizmoStyle.fill(marker.color));
			if (!marker.text.isEmpty()) {
				Gizmos.billboardText(
						marker.text,
						Vec3.atLowerCornerWithOffset(marker.position, LABEL_OFFSET_X, LABEL_OFFSET_Y, LABEL_OFFSET_Z),
						TextGizmo.Style.whiteAndCentered().withScale(LABEL_SCALE)
					)
					.setAlwaysOnTop();
			}
		}
	}

	private static void add(BlockPos position, int color, String text, int duration) {
		MARKERS.add(new Marker(position, color, text, Util.getMillis() + duration));
	}

	private record Marker(BlockPos position, int color, String text, long removeAt) {
	}
}
