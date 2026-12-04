package sh.rikka.client.mods.chat;

import java.util.Locale;
import java.util.Optional;
import net.minecraft.ChatFormatting;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.Style;
import net.minecraft.network.chat.TextColor;
import org.jspecify.annotations.Nullable;

final class LegacyText {
	private static final char HEX_MARKER = 'x';
	private static final int HEX_DIGITS = 6;

	private LegacyText() {
	}

	static String of(Component component) {
		StringBuilder result = new StringBuilder();
		String[] active = {""};
		component.visit((Style style, String text) -> {
			if (text.isEmpty()) {
				return Optional.empty();
			}
			String codes = codes(style);
			if (!codes.equals(active[0])) {
				if (!active[0].isEmpty()) {
					result.append(ChatFormatting.RESET);
				}
				result.append(codes);
				active[0] = codes;
			}
			result.append(text);
			return Optional.empty();
		}, Style.EMPTY);
		return result.toString();
	}

	private static String codes(Style style) {
		StringBuilder codes = new StringBuilder();
		TextColor color = style.getColor();
		if (color != null) {
			ChatFormatting named = named(color);
			if (named != null) {
				codes.append(named);
			} else {
				codes.append(ChatFormatting.PREFIX_CODE).append(HEX_MARKER);
				for (char digit : String.format(Locale.ROOT, "%0" + HEX_DIGITS + "x", color.getValue()).toCharArray()) {
					codes.append(ChatFormatting.PREFIX_CODE).append(digit);
				}
			}
		}
		if (style.isBold()) {
			codes.append(ChatFormatting.BOLD);
		}
		if (style.isItalic()) {
			codes.append(ChatFormatting.ITALIC);
		}
		if (style.isUnderlined()) {
			codes.append(ChatFormatting.UNDERLINE);
		}
		if (style.isStrikethrough()) {
			codes.append(ChatFormatting.STRIKETHROUGH);
		}
		if (style.isObfuscated()) {
			codes.append(ChatFormatting.OBFUSCATED);
		}
		return codes.toString();
	}

	private static @Nullable ChatFormatting named(TextColor color) {
		for (ChatFormatting formatting : ChatFormatting.values()) {
			TextColor legacy = TextColor.fromLegacyFormat(formatting);
			if (legacy != null && legacy.getValue() == color.getValue()) {
				return formatting;
			}
		}
		return null;
	}
}
