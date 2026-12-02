package sh.rikka.client.mods.hud.text;

import net.minecraft.client.Minecraft;
import net.minecraft.client.player.LocalPlayer;
import sh.rikka.client.core.mod.SimpleHudMod;
import sh.rikka.client.mods.privacy.PrivacyHooks;
import sh.rikka.client.core.setting.ScreenPosition;

public final class NameDisplayMod extends SimpleHudMod {
	public NameDisplayMod(ScreenPosition defaultPosition) {
		super("name_display", defaultPosition, "person");
	}

	@Override
	protected String label() {
		LocalPlayer player = Minecraft.getInstance().player;
		return player == null ? UNAVAILABLE : PrivacyHooks.text(player.getName().getString());
	}
}
