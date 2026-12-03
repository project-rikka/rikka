package sh.rikka.client.mods.vanillahud;

import net.minecraft.network.chat.Component;
import sh.rikka.client.core.mod.HudMod;
import sh.rikka.client.core.setting.Anchor;
import sh.rikka.client.core.setting.ScreenPosition;

public enum VanillaElementKind {
	BOSS_BAR("boss_bar", "skull", Anchor.TOP_CENTER, 0.0, 3.0, true),
	SCOREBOARD("scoreboard", "leaderboard", Anchor.CENTER_RIGHT, -1.0, 0.0, true),
	TAB_LIST("tab_list", "groups", Anchor.TOP_CENTER, 0.0, 9.0, true),
	TITLE("title", "title", Anchor.CENTER, 0.0, -22.0, true),
	ACTION_BAR("action_bar", "call_to_action", Anchor.BOTTOM_CENTER, 0.0, -61.0, true),
	CHAT("chat", "chat", Anchor.BOTTOM_LEFT, 0.0, -40.0, true),
	HOTBAR("hotbar", "inventory_2", Anchor.BOTTOM_CENTER, 0.0, 0.0, true),
	TOASTS("toasts", "notifications", Anchor.TOP_RIGHT, 0.0, 0.0, false);

	private final String id;
	private final String icon;
	private final ScreenPosition defaultPosition;
	private final boolean requiresWorld;

	VanillaElementKind(String id, String icon, Anchor anchor, double guiX, double guiY, boolean requiresWorld) {
		this.id = id;
		this.icon = icon;
		this.defaultPosition = new ScreenPosition(anchor, guiX * HudMod.UNITS_PER_GUI_PIXEL, guiY * HudMod.UNITS_PER_GUI_PIXEL);
		this.requiresWorld = requiresWorld;
	}

	public String id() {
		return this.id;
	}

	public String icon() {
		return this.icon;
	}

	public ScreenPosition defaultPosition() {
		return this.defaultPosition;
	}

	public boolean requiresWorld() {
		return this.requiresWorld;
	}

	public Component displayName() {
		return Component.translatable(VanillaHud.TRANSLATION_PREFIX + "element." + this.id);
	}
}
