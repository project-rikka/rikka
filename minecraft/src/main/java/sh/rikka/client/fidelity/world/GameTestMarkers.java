package sh.rikka.client.fidelity.world;

import io.netty.buffer.Unpooled;
import java.lang.reflect.Constructor;
import java.util.Map;
import net.minecraft.client.Minecraft;
import net.minecraft.client.renderer.debug.GameTestBlockHighlightRenderer;
import net.minecraft.core.BlockPos;
import net.minecraft.network.FriendlyByteBuf;
import net.minecraft.util.Util;
import sh.rikka.client.RikkaClient;
import sh.rikka.client.mixin.fidelity.world.GameTestBlockHighlightRendererAccessor;

public final class GameTestMarkers {
	public static final String ADD_MARKER = "minecraft:debug/game_test_add_marker";
	public static final String CLEAR = "minecraft:debug/game_test_clear";

	private static final String MARKER_CLASS = "net.minecraft.client.renderer.debug.GameTestBlockHighlightRenderer$Marker";

	private GameTestMarkers() {
	}

	public static void add(byte[] payload) {
		FriendlyByteBuf buffer = new FriendlyByteBuf(Unpooled.wrappedBuffer(payload));
		BlockPos pos = buffer.readBlockPos();
		int color = buffer.readInt();
		String text = buffer.readUtf();
		int duration = buffer.readInt();
		Minecraft.getInstance().execute(() -> place(pos, color, text, duration));
	}

	public static void clear() {
		Minecraft.getInstance().execute(() -> renderer().clear());
	}

	private static void place(BlockPos pos, int color, String text, int duration) {
		try {
			Class<?> markerType = Class.forName(MARKER_CLASS);
			Constructor<?> constructor = markerType.getDeclaredConstructor(int.class, String.class, long.class);
			constructor.setAccessible(true);
			Map<BlockPos, Object> markers = ((GameTestBlockHighlightRendererAccessor) renderer()).rikka$markers();
			markers.put(pos, constructor.newInstance(color, text, Util.getMillis() + duration));
		} catch (ReflectiveOperationException failure) {
			RikkaClient.LOGGER.error("failed to show a game test marker", failure);
		}
	}

	private static GameTestBlockHighlightRenderer renderer() {
		return Minecraft.getInstance().levelExtractor.gameTestBlockHighlightRenderer;
	}

}
