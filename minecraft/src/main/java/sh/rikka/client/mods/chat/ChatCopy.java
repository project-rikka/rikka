package sh.rikka.client.mods.chat;

import com.mojang.blaze3d.platform.InputConstants;
import net.minecraft.client.Minecraft;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.client.multiplayer.chat.GuiMessage;
import net.minecraft.client.resources.sounds.SimpleSoundInstance;
import net.minecraft.network.chat.Component;
import net.minecraft.sounds.SoundEvents;

final class ChatCopy {
	private static final float CLICK_PITCH = 1.2F;

	private final ChatMod mod;

	ChatCopy(ChatMod mod) {
		this.mod = mod;
	}

	boolean click(MouseButtonEvent event) {
		if (!this.mod.copy.get() || event.button() != InputConstants.MOUSE_BUTTON_LEFT || !event.hasControlDown()) {
			return false;
		}
		GuiMessage message = this.mod.renderer.hovered();
		if (message == null) {
			return false;
		}
		MessageDetails details = this.mod.log.of(message);
		Component content = details == null ? message.content() : details.source();
		Minecraft minecraft = Minecraft.getInstance();
		minecraft.keyboardHandler.setClipboard(event.hasShiftDown() ? LegacyText.of(content) : content.getString());
		minecraft.getSoundManager().play(SimpleSoundInstance.forUI(SoundEvents.UI_BUTTON_CLICK, CLICK_PITCH));
		this.mod.renderer.flash(message);
		return true;
	}
}
