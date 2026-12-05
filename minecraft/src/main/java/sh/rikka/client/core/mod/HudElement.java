package sh.rikka.client.core.mod;

import java.util.Optional;
import net.minecraft.network.chat.Component;
import sh.rikka.client.core.setting.BoolSetting;
import sh.rikka.client.core.setting.DoubleSetting;
import sh.rikka.client.core.setting.PositionSetting;
import sh.rikka.client.core.setting.ScreenPosition;

public interface HudElement {
	String id();

	Component name();

	String icon();

	Optional<Mod> owner();

	HudKind kind();

	boolean isEnabled();

	PositionSetting position();

	DoubleSetting scale();

	float width();

	float height();

	default Optional<BoolSetting> visibility() {
		return Optional.empty();
	}

	default boolean isVisible() {
		return visibility().map(BoolSetting::get).orElse(true);
	}

	default HudBounds anchored(float screenWidth, float screenHeight) {
		float scale = scale().getFloat();
		float width = width() * scale;
		float height = height() * scale;
		ScreenPosition placement = position().get();
		return new HudBounds(placement.left(screenWidth, width), placement.top(screenHeight, height), width, height);
	}

	default HudBounds bounds(float screenWidth, float screenHeight) {
		return anchored(screenWidth, screenHeight);
	}

	default void reset() {
		position().reset();
		scale().reset();
	}
}
