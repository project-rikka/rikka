package sh.rikka.client.mods.camera;

import org.jspecify.annotations.Nullable;
import sh.rikka.client.core.mod.Category;
import sh.rikka.client.core.mod.Mod;
import sh.rikka.client.core.setting.BoolSetting;
import sh.rikka.client.core.setting.IntSetting;

public final class HurtCamMod extends Mod {
	private static final float PERCENT = 100.0F;
	private static volatile @Nullable HurtCamMod active;

	private final IntSetting intensity = integer("intensity", 50, 0, 200).step(5);
	private final BoolSetting directional = bool("directional", true);
	private final BoolSetting deathTilt = bool("death_tilt", true);

	public HurtCamMod() {
		super("hurt_cam", Category.VISUAL, "vibration");
	}

	static @Nullable HurtCamMod active() {
		return active;
	}

	@Override
	protected void onEnable() {
		active = this;
	}

	@Override
	protected void onDisable() {
		active = null;
	}

	float tilt(float degrees) {
		return degrees * this.intensity.get() / PERCENT;
	}

	float direction(float degrees) {
		return this.directional.get() ? degrees : 0.0F;
	}

	float death(float degrees) {
		return this.deathTilt.get() ? degrees : 0.0F;
	}
}
