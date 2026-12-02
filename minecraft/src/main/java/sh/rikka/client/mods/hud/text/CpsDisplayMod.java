package sh.rikka.client.mods.hud.text;

import sh.rikka.client.core.event.EventHandler;
import sh.rikka.client.core.mod.SimpleHudMod;
import sh.rikka.client.core.setting.BoolSetting;
import sh.rikka.client.core.setting.ScreenPosition;
import sh.rikka.client.game.event.MouseInputEvent;
import sh.rikka.client.mods.hud.panel.ClickRates;

public final class CpsDisplayMod extends SimpleHudMod {
	private final BoolSetting rightButton = bool("right_button", true);
	private final ClickRates clicks = new ClickRates();

	public CpsDisplayMod(ScreenPosition defaultPosition) {
		super("cps_display", defaultPosition, "mouse");
	}

	@Override
	protected void onDisable() {
		this.clicks.clear();
	}

	@EventHandler(receiveCancelled = true)
	private void onMouseInput(MouseInputEvent event) {
		this.clicks.record(event);
	}

	@Override
	protected String label() {
		int left = this.clicks.left();
		if (!this.rightButton.get()) {
			return translate("format", left);
		}
		return translate("format_both", left, this.clicks.right());
	}
}
