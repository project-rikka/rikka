package sh.rikka.client.mods.chat;

import it.unimi.dsi.fastutil.ints.IntArrayList;
import java.util.ArrayList;
import java.util.IdentityHashMap;
import java.util.List;
import java.util.Map;
import java.util.function.UnaryOperator;
import net.minecraft.network.chat.Style;
import net.minecraft.util.FormattedCharSequence;
import net.minecraft.util.FormattedCharSink;

final class FlatText implements FormattedCharSequence {
	private final int[] positions;
	private final int[] codePoints;
	private final Style[] styles;

	private FlatText(int[] positions, int[] codePoints, Style[] styles) {
		this.positions = positions;
		this.codePoints = codePoints;
		this.styles = styles;
	}

	static FlatText of(FormattedCharSequence source, UnaryOperator<Style> mapper) {
		IntArrayList positions = new IntArrayList();
		IntArrayList codePoints = new IntArrayList();
		List<Style> styles = new ArrayList<>();
		Map<Style, Style> mapped = new IdentityHashMap<>();
		source.accept((position, style, codePoint) -> {
			positions.add(position);
			codePoints.add(codePoint);
			styles.add(mapped.computeIfAbsent(style, mapper));
			return true;
		});
		return new FlatText(positions.toIntArray(), codePoints.toIntArray(), styles.toArray(Style[]::new));
	}

	@Override
	public boolean accept(FormattedCharSink output) {
		for (int index = 0; index < this.codePoints.length; index++) {
			if (!output.accept(this.positions[index], this.styles[index], this.codePoints[index])) {
				return false;
			}
		}
		return true;
	}
}
