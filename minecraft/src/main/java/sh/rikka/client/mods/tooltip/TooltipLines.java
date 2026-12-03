package sh.rikka.client.mods.tooltip;

import it.unimi.dsi.fastutil.ints.IntArrayList;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import net.minecraft.client.StringSplitter;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.screens.inventory.tooltip.ClientTextTooltip;
import net.minecraft.client.gui.screens.inventory.tooltip.ClientTooltipComponent;
import net.minecraft.network.chat.Style;
import net.minecraft.util.FormattedCharSequence;
import net.minecraft.util.FormattedCharSink;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.mixin.tooltip.ClientTextTooltipAccessor;
import sh.rikka.client.render.gui.KeyedTooltip;

final class TooltipLines {
	private static final long HASH_PRIME = 0x100000001B3L;
	private static final long HASH_SEED = 0xCBF29CE484222325L;
	private static final int WRAP_CACHE_LIMIT = 64;
	private static final Map<WrapKey, WrappedTextTooltip> WRAPPED = new HashMap<>();

	private TooltipLines() {
	}

	static List<ClientTooltipComponent> wrap(Font font, List<ClientTooltipComponent> lines, int maxWidth) {
		if (maxWidth <= 0) {
			return lines;
		}
		List<ClientTooltipComponent> wrapped = null;
		for (int index = 0; index < lines.size(); index++) {
			ClientTooltipComponent line = lines.get(index);
			if (line instanceof ClientTextTooltip text && line.getWidth(font) > maxWidth) {
				if (wrapped == null) {
					wrapped = new ArrayList<>(lines.subList(0, index));
				}
				wrapped.add(wrapped(font, ((ClientTextTooltipAccessor) text).rikka$text(), maxWidth));
			} else if (wrapped != null) {
				wrapped.add(line);
			}
		}
		return wrapped == null ? lines : wrapped;
	}

	static long signature(List<ClientTooltipComponent> lines) {
		Hasher hasher = new Hasher(false);
		for (ClientTooltipComponent line : lines) {
			hasher.mix(line.getClass().getName().hashCode());
			switch (line) {
				case ClientTextTooltip text -> ((ClientTextTooltipAccessor) text).rikka$text().accept(hasher);
				case WrappedTextTooltip text -> text.lines().forEach(part -> part.accept(hasher));
				case KeyedTooltip keyed -> hasher.mix(keyed.contentKey());
				default -> {
				}
			}
		}
		return hasher.hash;
	}

	private static WrappedTextTooltip wrapped(Font font, FormattedCharSequence text, int maxWidth) {
		Hasher hasher = new Hasher(true);
		text.accept(hasher);
		WrapKey key = new WrapKey(hasher.hash, maxWidth);
		WrappedTextTooltip cached = WRAPPED.get(key);
		if (cached != null) {
			return cached;
		}
		if (WRAPPED.size() >= WRAP_CACHE_LIMIT) {
			WRAPPED.clear();
		}
		WrappedTextTooltip split = new WrappedTextTooltip(split(font, text, maxWidth));
		WRAPPED.put(key, split);
		return split;
	}

	private static List<FormattedCharSequence> split(Font font, FormattedCharSequence text, int maxWidth) {
		Glyphs glyphs = Glyphs.of(text);
		StringSplitter splitter = font.getSplitter();
		int count = glyphs.size();
		float[] widths = new float[count];
		for (int index = 0; index < count; index++) {
			widths[index] = splitter.stringWidth(FormattedCharSequence.codepoint(glyphs.codepoint(index), glyphs.style(index)));
		}
		List<FormattedCharSequence> parts = new ArrayList<>();
		int start = 0;
		while (start < count) {
			int end = start;
			int breakAt = -1;
			float width = 0.0F;
			while (end < count && (end == start || width + widths[end] <= maxWidth)) {
				width += widths[end];
				if (Character.isWhitespace(glyphs.codepoint(end))) {
					breakAt = end;
				}
				end++;
			}
			if (end < count && breakAt > start) {
				parts.add(glyphs.slice(start, breakAt));
				start = breakAt + 1;
			} else {
				parts.add(glyphs.slice(start, end));
				start = end;
			}
		}
		return parts;
	}

	private record Glyphs(int[] codepoints, Style[] styles) {
		static Glyphs of(FormattedCharSequence text) {
			IntArrayList codepoints = new IntArrayList();
			List<Style> styles = new ArrayList<>();
			text.accept((index, style, codepoint) -> {
				codepoints.add(codepoint);
				styles.add(style);
				return true;
			});
			return new Glyphs(codepoints.toIntArray(), styles.toArray(Style[]::new));
		}

		int size() {
			return this.codepoints.length;
		}

		int codepoint(int index) {
			return this.codepoints[index];
		}

		Style style(int index) {
			return this.styles[index];
		}

		FormattedCharSequence slice(int from, int to) {
			return sink -> {
				for (int index = from; index < to; index++) {
					if (!sink.accept(index - from, this.styles[index], this.codepoints[index])) {
						return false;
					}
				}
				return true;
			};
		}
	}

	private record WrapKey(long text, int maxWidth) {
	}

	private static final class Hasher implements FormattedCharSink {
		private final boolean styled;
		private long hash = HASH_SEED;
		private @Nullable Style lastStyle;

		Hasher(boolean styled) {
			this.styled = styled;
		}

		void mix(int value) {
			this.hash = (this.hash ^ value) * HASH_PRIME;
		}

		@Override
		public boolean accept(int index, Style style, int codepoint) {
			if (this.styled && style != this.lastStyle) {
				this.lastStyle = style;
				mix(style.hashCode());
			}
			mix(codepoint);
			return true;
		}
	}
}
