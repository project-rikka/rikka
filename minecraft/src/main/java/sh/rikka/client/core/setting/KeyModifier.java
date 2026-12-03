package sh.rikka.client.core.setting;

import com.mojang.blaze3d.platform.InputConstants;
import java.util.EnumSet;
import java.util.Set;
import net.minecraft.client.Minecraft;
import net.minecraft.network.chat.Component;

public enum KeyModifier {
	CONTROL(InputConstants.KEY_LCONTROL, InputConstants.KEY_RCONTROL),
	SHIFT(InputConstants.KEY_LSHIFT, InputConstants.KEY_RSHIFT),
	ALT(InputConstants.KEY_LALT, InputConstants.KEY_RALT);

	private final int left;
	private final int right;

	KeyModifier(int left, int right) {
		this.left = left;
		this.right = right;
	}

	public Component label() {
		return Component.translatable("rikka.menu.key.modifier." + EnumCodecs.name(this));
	}

	public boolean isHeld() {
		Minecraft minecraft = Minecraft.getInstance();
		return switch (this) {
			case CONTROL -> minecraft.hasControlDown();
			case SHIFT -> minecraft.hasShiftDown();
			case ALT -> minecraft.hasAltDown();
		};
	}

	public static Set<KeyModifier> held() {
		Set<KeyModifier> held = EnumSet.noneOf(KeyModifier.class);
		for (KeyModifier modifier : values()) {
			if (modifier.isHeld()) {
				held.add(modifier);
			}
		}
		return held;
	}

	public static boolean isModifierKey(InputConstants.Key key) {
		if (key.getType() != InputConstants.Type.KEYBOARD) {
			return false;
		}
		for (KeyModifier modifier : values()) {
			if (key.getValue() == modifier.left || key.getValue() == modifier.right) {
				return true;
			}
		}
		return false;
	}
}
