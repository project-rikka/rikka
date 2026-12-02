package sh.rikka.client.ui.serverlist;

import java.util.function.Supplier;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.components.Tooltip;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.network.chat.Component;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.protocol.ServerVersionPin;
import sh.rikka.client.protocol.VersionChoice;
import sh.rikka.client.protocol.VersionResolver;

public final class VersionButtons {
	private static final int MARGIN = 6;
	private static final int TITLE_GAP = 8;
	private static final int LABEL_PADDING = 14;
	private static final int MIN_WIDTH = 64;

	private VersionButtons() {
	}

	public static Button forDefault(Screen screen) {
		String name = Labels.choice(VersionResolver.defaultChoice());
		return button(screen, name, Labels.component("button.tooltip.default"), () -> VersionPickerScreen.forDefault(screen));
	}

	public static Button forServer(Screen screen, ServerData server, Runnable beforeOpen) {
		@Nullable VersionChoice pinned = ((ServerVersionPin) server).rikka$choice();
		String name = pinned == null ? Labels.of("choice.default") : Labels.choice(pinned);
		return button(screen, name, Labels.component("button.tooltip.server"), () -> {
			beforeOpen.run();
			return VersionPickerScreen.forServer(screen, server);
		});
	}

	private static Button button(Screen screen, String name, Component tooltip, Supplier<Screen> picker) {
		Minecraft minecraft = Minecraft.getInstance();
		Component message = Labels.component("button", name);
		int room = (screen.width - minecraft.font.width(screen.getTitle())) / 2 - MARGIN - TITLE_GAP;
		int width = Math.max(MIN_WIDTH, Math.min(minecraft.font.width(message) + LABEL_PADDING, room));
		return Button.builder(message, pressed -> minecraft.gui.setScreen(picker.get()))
			.bounds(screen.width - width - MARGIN, MARGIN, width, Button.DEFAULT_HEIGHT)
			.tooltip(Tooltip.create(tooltip))
			.build();
	}
}
