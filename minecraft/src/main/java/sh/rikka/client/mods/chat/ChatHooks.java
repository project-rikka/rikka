package sh.rikka.client.mods.chat;

import java.util.List;
import java.util.Optional;
import java.util.UUID;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.ChatComponent;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.client.multiplayer.chat.GuiMessage;
import net.minecraft.client.multiplayer.chat.GuiMessageSource;
import net.minecraft.client.multiplayer.chat.GuiMessageTag;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.MessageSignature;
import net.minecraft.util.FormattedCharSequence;
import org.jspecify.annotations.Nullable;

public final class ChatHooks {
	private static final float INPUT_SLIDE = 10.0F;

	private ChatHooks() {
	}

	public static boolean adding(
		ChatComponent chat, Component content, @Nullable MessageSignature signature, GuiMessageSource source, @Nullable GuiMessageTag tag
	) {
		ChatMod mod = ChatMod.active();
		return mod != null && mod.intake.adding(chat, content, signature, source, tag);
	}

	public static void added() {
		ChatMod mod = ChatMod.active();
		if (mod != null) {
			mod.intake.finished();
		}
	}

	public static void queued(GuiMessage message) {
		ChatMod mod = ChatMod.active();
		if (mod != null) {
			mod.intake.queued(message);
		}
	}

	public static void queuedDone(ChatComponent chat, GuiMessage message) {
		ChatMod mod = ChatMod.active();
		if (mod != null) {
			mod.intake.queuedDone(chat, message);
		}
	}

	public static void sender(Component decorated, Optional<UUID> sender) {
		ChatMod mod = ChatMod.active();
		if (mod != null) {
			mod.senders.announce(decorated, sender);
		}
	}

	public static void replaced(GuiMessage original, GuiMessage replacement) {
		ChatMod mod = ChatMod.active();
		if (mod != null) {
			mod.log.replace(original, replacement);
		}
	}

	public static GuiMessage shown(GuiMessage message) {
		ChatMod mod = ChatMod.active();
		return mod == null ? message : mod.layout.shown(message);
	}

	public static int textWidth(GuiMessage message, int maxWidth) {
		ChatMod mod = ChatMod.active();
		return mod == null ? maxWidth : mod.layout.textWidth(message, maxWidth);
	}

	public static List<FormattedCharSequence> finish(List<FormattedCharSequence> lines) {
		ChatMod mod = ChatMod.active();
		return mod == null ? lines : mod.layout.finish(lines);
	}

	public static boolean render(
		ChatComponent chat, ChatComponent.ChatGraphicsAccess access, int screenHeight, int ticks, ChatComponent.DisplayMode mode
	) {
		ChatMod mod = ChatMod.active();
		if (mod == null) {
			return false;
		}
		mod.renderer.render(chat, access, screenHeight, ticks, mode);
		return true;
	}

	public static void frameBegin(GuiGraphicsExtractor graphics, int mouseX, int mouseY) {
		ChatMod mod = ChatMod.active();
		if (mod != null) {
			mod.renderer.begin(graphics, mouseX, mouseY);
		}
	}

	public static void frameEnd() {
		ChatMod mod = ChatMod.active();
		if (mod != null) {
			mod.renderer.end();
		}
	}

	public static boolean copy(MouseButtonEvent event) {
		ChatMod mod = ChatMod.active();
		return mod != null && mod.copying.click(event);
	}

	public static float inputFocus() {
		ChatMod mod = ChatMod.active();
		return mod == null ? 1.0F : mod.motion.focus(true);
	}

	public static float inputSlide(float focus) {
		return (1.0F - focus) * INPUT_SLIDE;
	}

	public static boolean keepsChatOpen() {
		ChatMod mod = ChatMod.active();
		return mod != null && mod.keepOpen.get();
	}

	public static boolean keepsHistory() {
		ChatMod mod = ChatMod.active();
		return mod != null && mod.keepHistory.get();
	}

	public static int lineLimit(int vanilla) {
		ChatMod mod = ChatMod.active();
		return mod == null ? vanilla : mod.history.get().lines();
	}

	public static int sentLimit(int vanilla) {
		ChatMod mod = ChatMod.active();
		return mod == null ? vanilla : mod.sentHistory.get();
	}

	public static void disconnected() {
		Minecraft.getInstance().gui.chatListener().flushQueue();
	}
}
