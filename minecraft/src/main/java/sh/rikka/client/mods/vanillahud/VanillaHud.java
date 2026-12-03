package sh.rikka.client.mods.vanillahud;

import java.util.EnumMap;
import java.util.List;
import java.util.Map;
import sh.rikka.client.RikkaClient;
import sh.rikka.client.core.config.ProfileSection;
import sh.rikka.client.core.setting.Settings;

public final class VanillaHud {
	static final String TRANSLATION_PREFIX = RikkaClient.MOD_ID + ".vanilla_hud.";

	private static final String PROFILE_KEY = "vanilla_hud";
	private static final double MIN_SCALE = 0.5;
	private static final double MAX_SCALE = 3.0;
	private static final double SCALE_STEP = 0.05;

	private final Settings settings = new Settings(TRANSLATION_PREFIX + "setting");
	private final Map<VanillaElementKind, VanillaElement> elements = new EnumMap<>(VanillaElementKind.class);
	private final List<VanillaElement> list;

	public VanillaHud() {
		for (VanillaElementKind part : VanillaElementKind.values()) {
			this.elements.put(part, new VanillaElement(
				part,
				this.settings.bool(part.id() + "_visible", true),
				this.settings.position(part.id() + "_position", part.defaultPosition()),
				this.settings.number(part.id() + "_scale", 1.0, MIN_SCALE, MAX_SCALE).step(SCALE_STEP)
			));
		}
		this.settings.lock();
		this.list = List.copyOf(this.elements.values());
	}

	public ProfileSection profileSection() {
		return new ProfileSection(PROFILE_KEY, this.settings);
	}

	public List<VanillaElement> elements() {
		return this.list;
	}

	VanillaElement element(VanillaElementKind part) {
		return this.elements.get(part);
	}
}
