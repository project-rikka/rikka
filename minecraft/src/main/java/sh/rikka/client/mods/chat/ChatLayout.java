package sh.rikka.client.mods.chat;

import java.time.Instant;
import java.time.ZoneId;
import java.time.format.DateTimeFormatter;
import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.chat.GuiMessage;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.Style;
import net.minecraft.network.chat.TextColor;
import net.minecraft.util.FormattedCharSequence;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.core.setting.LanguageSetting;

final class ChatLayout {
	static final int HEAD_SIZE = 8;
	private static final int HEAD_GAP = 3;
	private static final int STAMP_GAP = 4;
	private static final int MIN_TEXT_WIDTH = 24;
	private static final Slots NO_SLOTS = new Slots(null, 0, 0, false);

	private final ChatMod mod;
	private int version;
	private @Nullable DateTimeFormatter formatter;

	ChatLayout(ChatMod mod) {
		this.mod = mod;
	}

	record Slots(@Nullable FormattedCharSequence stamp, int headX, int textX, boolean head) {
	}

	void invalidate() {
		this.version++;
		this.formatter = null;
	}

	Style shaded(Style style) {
		return this.mod.textShadow.get() ? style : style.withShadowColor(0);
	}

	Slots slots(@Nullable MessageDetails details) {
		if (details == null) {
			return NO_SLOTS;
		}
		Slots cached = details.slots(this.version);
		if (cached != null) {
			return cached;
		}
		Minecraft minecraft = Minecraft.getInstance();
		int x = 0;
		FormattedCharSequence stamp = null;
		if (this.mod.timestamps.get()) {
			Style style = shaded(Style.EMPTY.withColor(TextColor.fromRgb(this.mod.timestampColor.argb() & 0xFFFFFF)));
			stamp = FormattedCharSequence.forward(timestamp(details.epochMillis()), style);
			x += minecraft.font.width(stamp) + STAMP_GAP;
		}
		int headX = x;
		boolean head = this.mod.heads.get() && details.sender() != null;
		if (head) {
			x += HEAD_SIZE + HEAD_GAP;
		}
		Slots slots = new Slots(stamp, headX, x, head);
		details.cache(slots, this.version);
		return slots;
	}

	GuiMessage shown(GuiMessage message) {
		MessageDetails details = this.mod.log.of(message);
		if (details == null) {
			return message;
		}
		Component content = message.content();
		Component shown = content;
		if (details.mentioned() && this.mod.mentions.get()) {
			shown = this.mod.mentionMatcher.highlight(content);
		}
		if (details.count() > 1 && this.mod.stacking.get()) {
			Style style = Style.EMPTY.withColor(TextColor.fromRgb(this.mod.stackColor.argb() & 0xFFFFFF));
			shown = Component.empty().append(shown).append(Component.literal(" (x" + details.count() + ")").withStyle(style));
		}
		return shown == content ? message : new GuiMessage(message.addedTime(), shown, message.signature(), message.source(), message.tag());
	}

	int textWidth(GuiMessage message, int maxWidth) {
		return Math.max(MIN_TEXT_WIDTH, maxWidth - slots(this.mod.log.of(message)).textX());
	}

	List<FormattedCharSequence> finish(List<FormattedCharSequence> lines) {
		if (this.mod.textShadow.get()) {
			return lines;
		}
		return lines.stream().map(line -> (FormattedCharSequence) FlatText.of(line, this::shaded)).toList();
	}

	private String timestamp(long epochMillis) {
		DateTimeFormatter current = this.formatter;
		if (current == null) {
			String pattern = this.mod.timestampFormat.get().pattern(this.mod.timestampSeconds.get());
			current = DateTimeFormatter.ofPattern(pattern, LanguageSetting.gameLocale());
			this.formatter = current;
		}
		return current.format(Instant.ofEpochMilli(epochMillis).atZone(ZoneId.systemDefault()));
	}
}
