package sh.rikka.client.fidelity.visual;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.util.Map;
import net.minecraft.client.Minecraft;
import net.minecraft.client.resources.language.ClientLanguage;
import net.minecraft.locale.Language;
import sh.rikka.client.core.event.EventHandler;
import sh.rikka.client.mixin.fidelity.visual.ClientLanguageAccessor;
import sh.rikka.client.mixin.fidelity.visual.MinecraftInvoker;
import sh.rikka.client.protocol.ServerVersion;
import sh.rikka.client.protocol.ServerVersionEvent;

public final class LegacyUnicodeFont {
	private static final int NON_ASCII_FROM = 256;
	private static final float NON_ASCII_RATIO = 0.1F;

	private static Language checked;
	private static boolean unicodeLanguage;
	private static volatile boolean refreshedActive;

	public static boolean active() {
		return ServerVersion.atMost(ProtocolVersion.v1_12_2) && isUnicodeLanguage(Language.getInstance());
	}

	public static void refresh() {
		refreshedActive = active();
		Minecraft minecraft = Minecraft.getInstance();
		((MinecraftInvoker) minecraft).rikka$updateFontOptions();
		minecraft.resizeGui();
	}

	@EventHandler
	private void onServerVersion(ServerVersionEvent event) {
		if (active() != refreshedActive) {
			refresh();
		}
	}

	private static synchronized boolean isUnicodeLanguage(Language language) {
		if (language != checked) {
			checked = language;
			unicodeLanguage = language instanceof ClientLanguage client && nonAsciiShare(((ClientLanguageAccessor) client).rikka$storage()) > NON_ASCII_RATIO;
		}

		return unicodeLanguage;
	}

	private static float nonAsciiShare(Map<String, String> translations) {
		int nonAscii = 0;
		int total = 0;
		for (String value : translations.values()) {
			total += value.length();
			for (int i = 0; i < value.length(); i++) {
				if (value.charAt(i) >= NON_ASCII_FROM) {
					nonAscii++;
				}
			}
		}

		return total == 0 ? 0.0F : (float) nonAscii / total;
	}
}
