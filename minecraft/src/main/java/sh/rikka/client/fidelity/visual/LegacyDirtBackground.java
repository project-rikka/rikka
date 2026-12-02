package sh.rikka.client.fidelity.visual;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.renderer.RenderPipelines;
import net.minecraft.resources.Identifier;
import sh.rikka.client.RikkaClient;
import sh.rikka.client.protocol.ServerVersion;

public final class LegacyDirtBackground {
	private static final Identifier DIRT_1_8 = Identifier.fromNamespaceAndPath(RikkaClient.MOD_ID, "textures/gui/legacy_dirt_1_8.png");
	private static final Identifier DIRT_1_9 = Identifier.fromNamespaceAndPath(RikkaClient.MOD_ID, "textures/gui/legacy_dirt_1_9.png");
	private static final int TILE = 32;
	private static final int TINT = 0xFF404040;

	private LegacyDirtBackground() {
	}

	public static boolean applies() {
		return ServerVersion.olderThan(ProtocolVersion.v1_20_5);
	}

	public static void extract(GuiGraphicsExtractor graphics, int width, int height) {
		Identifier texture = ServerVersion.atMost(ProtocolVersion.v1_8) ? DIRT_1_8 : DIRT_1_9;
		graphics.blit(RenderPipelines.GUI_TEXTURED, texture, 0, 0, 0.0F, 0.0F, width, height, TILE, TILE, TINT);
	}
}
