package sh.rikka.client.core.mod;

import net.minecraft.client.Minecraft;

public interface HudEditing {
	HudKind editedKind();

	static boolean isEditing(HudKind kind) {
		return Minecraft.getInstance().gui.screen() instanceof HudEditing editing && editing.editedKind() == kind;
	}
}
