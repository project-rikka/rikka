package sh.rikka.client.ui.serverlist;

import net.minecraft.client.resources.language.I18n;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.MutableComponent;
import sh.rikka.client.RikkaClient;
import sh.rikka.client.protocol.VersionChoice;

public final class Labels {
	private static final String PREFIX = RikkaClient.MOD_ID + ".serverlist.";

	private Labels() {
	}

	public static String of(String suffix, Object... arguments) {
		return I18n.get(PREFIX + suffix, arguments);
	}

	public static MutableComponent component(String suffix, Object... arguments) {
		return Component.translatable(PREFIX + suffix, arguments);
	}

	public static String choice(VersionChoice choice) {
		return switch (choice) {
			case VersionChoice.Auto _ -> of("choice.auto");
			case VersionChoice.Fixed fixed -> fixed.version().getName();
		};
	}
}
