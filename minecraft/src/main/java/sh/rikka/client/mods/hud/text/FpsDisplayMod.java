package sh.rikka.client.mods.hud.text;

import net.minecraft.client.Minecraft;
import sh.rikka.client.core.mod.SimpleHudMod;
import sh.rikka.client.core.setting.ScreenPosition;

public final class FpsDisplayMod extends SimpleHudMod {
	public FpsDisplayMod(ScreenPosition defaultPosition) {
		super("fps_display", defaultPosition, "monitor");
	}

	@Override
	protected String label() {
		return translate("format", Minecraft.getInstance().getFps());
	}
}
