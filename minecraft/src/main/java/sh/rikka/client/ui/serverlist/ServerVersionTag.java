package sh.rikka.client.ui.serverlist;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.ChatFormatting;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.network.chat.Component;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.protocol.ProtocolTranslator;
import sh.rikka.client.protocol.ServerVersionPin;
import sh.rikka.client.protocol.VersionChoice;
import sh.rikka.client.protocol.VersionResolver;

public final class ServerVersionTag {
	private static final int COLOR = 0xFF7A8FA6;
	private static final int NAME_GAP = 6;
	private static final int STATUS_ICON_WIDTH = 10;
	private static final int STATUS_SPACING = 5;

	private ServerVersionTag() {
	}

	public static @Nullable ProtocolVersion connectsAs(ServerData server) {
		ProtocolVersion version = VersionResolver.choiceFor(server) instanceof VersionChoice.Fixed(ProtocolVersion fixed)
			? fixed
			: ((ServerVersionPin) server).rikka$advertised();
		return version == null || version == ProtocolTranslator.NATIVE ? null : version;
	}

	public static void draw(GuiGraphicsExtractor graphics, Font font, ServerData server, int nameRight, int y, int contentRight) {
		ProtocolVersion version = connectsAs(server);
		if (version == null) {
			return;
		}
		Component status = server.state() == ServerData.State.INCOMPATIBLE ? server.version : server.status;
		int statusLeft = contentRight - STATUS_ICON_WIDTH - STATUS_SPACING - font.width(status) - STATUS_SPACING;
		int x = nameRight + NAME_GAP;
		if (x + font.width(version.getName()) + NAME_GAP <= statusLeft) {
			graphics.text(font, version.getName(), x, y, COLOR);
		}
	}

	public static @Nullable List<Component> tooltip(ServerData server, Component status) {
		ProtocolVersion version = connectsAs(server);
		if (version == null) {
			return null;
		}
		List<Component> lines = new ArrayList<>();
		lines.add(status);
		lines.add(Labels.component("connects_as", version.getName()).withStyle(ChatFormatting.GRAY));
		ProtocolVersion advertised = ((ServerVersionPin) server).rikka$advertised();
		if (advertised != null && advertised != version && advertised != ProtocolTranslator.NATIVE) {
			lines.add(Labels.component("advertises", advertised.getName()).withStyle(ChatFormatting.DARK_GRAY));
		}
		return lines;
	}

	public static void show(GuiGraphicsExtractor graphics, List<Component> lines, int x, int y) {
		graphics.setComponentTooltipForNextFrame(Minecraft.getInstance().font, lines, x, y);
	}
}
