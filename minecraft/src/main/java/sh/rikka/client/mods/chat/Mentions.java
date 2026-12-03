package sh.rikka.client.mods.chat;

import java.util.ArrayList;
import java.util.List;
import java.util.Optional;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import net.minecraft.client.Minecraft;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.MutableComponent;
import net.minecraft.network.chat.Style;
import net.minecraft.network.chat.TextColor;
import org.jspecify.annotations.Nullable;

final class Mentions {
	private static final String WORD_START = "(?<![\\p{L}\\p{N}_])";
	private static final String WORD_END = "(?![\\p{L}\\p{N}_])";

	private final ChatMod mod;
	private @Nullable Pattern pattern;
	private @Nullable String patternName;
	private @Nullable List<String> patternWords;

	Mentions(ChatMod mod) {
		this.mod = mod;
	}

	boolean matches(String text) {
		Pattern current = pattern();
		return current != null && current.matcher(text).find();
	}

	Component highlight(Component content) {
		Pattern current = pattern();
		if (current == null) {
			return content;
		}
		List<Piece> pieces = new ArrayList<>();
		content.visit((Style style, String text) -> {
			pieces.add(new Piece(text, style));
			return Optional.empty();
		}, Style.EMPTY);
		StringBuilder joined = new StringBuilder();
		for (Piece piece : pieces) {
			joined.append(piece.text);
		}
		Matcher matcher = current.matcher(joined);
		if (!matcher.find()) {
			return content;
		}
		int color = this.mod.mentionColor.argb() & 0xFFFFFF;
		boolean bold = this.mod.mentionBold.get();
		MutableComponent result = Component.empty();
		int offset = 0;
		int matchStart = matcher.start();
		int matchEnd = matcher.end();
		boolean more = true;
		for (Piece piece : pieces) {
			int pieceEnd = offset + piece.text.length();
			int cursor = offset;
			while (cursor < pieceEnd) {
				if (more && matchEnd <= cursor) {
					more = matcher.find();
					if (more) {
						matchStart = matcher.start();
						matchEnd = matcher.end();
					}
					continue;
				}
				boolean inside = more && matchStart <= cursor;
				int next = inside ? Math.min(pieceEnd, matchEnd) : more ? Math.min(pieceEnd, matchStart) : pieceEnd;
				Style style = inside ? emphasized(piece.style, color, bold) : piece.style;
				result.append(Component.literal(piece.text.substring(cursor - offset, next - offset)).withStyle(style));
				cursor = next;
			}
			offset = pieceEnd;
		}
		return result;
	}

	private static Style emphasized(Style style, int color, boolean bold) {
		Style colored = style.withColor(TextColor.fromRgb(color));
		return bold ? colored.withBold(true) : colored;
	}

	private @Nullable Pattern pattern() {
		String ownName = Minecraft.getInstance().getUser().getName();
		List<String> words = this.mod.mentionWords.get();
		if (ownName.equals(this.patternName) && words == this.patternWords) {
			return this.pattern;
		}
		StringBuilder alternatives = new StringBuilder();
		append(alternatives, ownName);
		for (String word : words) {
			append(alternatives, word.strip());
		}
		String key = alternatives.toString();
		this.patternName = ownName;
		this.patternWords = words;
		this.pattern = key.isEmpty() ? null : Pattern.compile(WORD_START + "(?:" + key + ")" + WORD_END, Pattern.CASE_INSENSITIVE | Pattern.UNICODE_CASE);
		return this.pattern;
	}

	private static void append(StringBuilder alternatives, String word) {
		if (word.isEmpty()) {
			return;
		}
		if (!alternatives.isEmpty()) {
			alternatives.append('|');
		}
		alternatives.append(Pattern.quote(word));
	}

	private record Piece(String text, Style style) {
	}
}
