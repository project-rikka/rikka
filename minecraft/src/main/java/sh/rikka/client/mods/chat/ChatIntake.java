package sh.rikka.client.mods.chat;

import java.util.ArrayList;
import java.util.Iterator;
import java.util.List;
import java.util.regex.Pattern;
import java.util.regex.PatternSyntaxException;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.components.ChatComponent;
import net.minecraft.client.multiplayer.PlayerInfo;
import net.minecraft.client.multiplayer.chat.GuiMessage;
import net.minecraft.client.multiplayer.chat.GuiMessageSource;
import net.minecraft.client.multiplayer.chat.GuiMessageTag;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.MessageSignature;
import org.jspecify.annotations.Nullable;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;
import sh.rikka.client.mixin.chat.ChatComponentAccessor;

final class ChatIntake {
	private static final Logger LOGGER = LoggerFactory.getLogger(ChatIntake.class);

	private final ChatMod mod;
	private @Nullable List<String> compiledFrom;
	private List<Pattern> filters = List.of();
	private @Nullable MessageDetails pending;
	private @Nullable GuiMessage fresh;

	ChatIntake(ChatMod mod) {
		this.mod = mod;
	}

	boolean adding(
		ChatComponent chat, Component content, @Nullable MessageSignature signature, GuiMessageSource source, @Nullable GuiMessageTag tag
	) {
		this.pending = null;
		String plain = content.getString();
		if (hidden(plain)) {
			ChatComponentAccessor view = (ChatComponentAccessor) chat;
			view.rikka$logChatMessage(new GuiMessage(Minecraft.getInstance().gui.hud.getGuiTicks(), content, signature, source, tag));
			return true;
		}
		PlayerInfo sender = this.mod.senders.of(content);
		int count = 1;
		if (this.mod.stacking.get()) {
			count = unstack(chat, content, source) + 1;
		}
		boolean mentioned = this.mod.mentions.get() && !isLocal(sender) && this.mod.mentionMatcher.matches(plain);
		if (mentioned && count == 1) {
			this.mod.mentionSound.get().play();
		}
		this.pending = new MessageDetails(content, System.currentTimeMillis(), count, sender, mentioned);
		return false;
	}

	void queued(GuiMessage message) {
		MessageDetails details = this.pending;
		if (details != null && this.mod.log.of(message) == null) {
			this.mod.log.put(message, details);
			this.pending = null;
			this.fresh = message;
		}
	}

	void queuedDone(ChatComponent chat, GuiMessage message) {
		if (this.fresh != message) {
			return;
		}
		this.fresh = null;
		ChatComponentAccessor view = (ChatComponentAccessor) chat;
		List<GuiMessage.Line> lines = view.rikka$trimmedMessages();
		int added = 0;
		while (added < lines.size() && lines.get(added).parent() == message) {
			added++;
		}
		MessageDetails details = this.mod.log.of(message);
		boolean repeated = details != null && details.count() > 1;
		this.mod.motion.added(message, added, view.rikka$chatScrollbarPos(), !repeated);
	}

	void finished() {
		this.pending = null;
		this.fresh = null;
	}

	private boolean hidden(String plain) {
		if (this.mod.hideBlank.get() && plain.isBlank()) {
			return true;
		}
		for (Pattern filter : filters()) {
			if (filter.matcher(plain).find()) {
				return true;
			}
		}
		return false;
	}

	private List<Pattern> filters() {
		List<String> expressions = this.mod.filters.get();
		if (expressions != this.compiledFrom) {
			List<Pattern> compiled = new ArrayList<>();
			for (String expression : expressions) {
				try {
					compiled.add(Pattern.compile(expression));
				} catch (PatternSyntaxException failure) {
					LOGGER.warn("ignoring invalid chat filter {}: {}", expression, failure.getDescription());
				}
			}
			this.filters = List.copyOf(compiled);
			this.compiledFrom = expressions;
		}
		return this.filters;
	}

	private int unstack(ChatComponent chat, Component content, GuiMessageSource source) {
		ChatComponentAccessor view = (ChatComponentAccessor) chat;
		List<GuiMessage> messages = view.rikka$allMessages();
		int limit = Math.min(this.mod.stackRange.get(), messages.size());
		for (int index = 0; index < limit; index++) {
			GuiMessage candidate = messages.get(index);
			MessageDetails details = this.mod.log.of(candidate);
			if (details == null || candidate.source() != source || !details.source().equals(content)) {
				continue;
			}
			messages.remove(index);
			this.mod.log.forget(candidate);
			int removed = 0;
			Iterator<GuiMessage.Line> lines = view.rikka$trimmedMessages().iterator();
			while (lines.hasNext()) {
				if (lines.next().parent() == candidate) {
					lines.remove();
					removed++;
				}
			}
			this.mod.motion.removed(removed);
			chat.scrollChat(0);
			return details.count();
		}
		return 0;
	}

	private static boolean isLocal(@Nullable PlayerInfo sender) {
		Minecraft minecraft = Minecraft.getInstance();
		return sender != null && minecraft.player != null && sender.getProfile().id().equals(minecraft.player.getGameProfile().id());
	}
}
