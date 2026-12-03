package sh.rikka.client.mods.visual;

import net.minecraft.util.ARGB;
import sh.rikka.client.RikkaClient;
import sh.rikka.client.core.setting.ColorSetting;

public enum ColorSource {
	CUSTOM,
	ACCENT;

	int argb(ColorSetting custom, double opacity) {
		int rgb = this == ACCENT ? RikkaClient.preferences().hud().accentArgb() : custom.argb();
		return ARGB.color(Math.round((float) (opacity * 255.0)), rgb);
	}
}
