package sh.rikka.client.mods.tooltip;

import java.util.List;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.inventory.tooltip.ClientTooltipComponent;
import net.minecraft.util.FormattedCharSequence;

final class WrappedTextTooltip implements ClientTooltipComponent {
	private static final int LINE_HEIGHT = 10;
	private static final int TEXT_COLOR = 0xFFFFFFFF;

	private final List<FormattedCharSequence> lines;

	WrappedTextTooltip(List<FormattedCharSequence> lines) {
		this.lines = List.copyOf(lines);
	}

	List<FormattedCharSequence> lines() {
		return this.lines;
	}

	@Override
	public int getHeight(Font font) {
		return LINE_HEIGHT * this.lines.size();
	}

	@Override
	public int getWidth(Font font) {
		int width = 0;
		for (FormattedCharSequence line : this.lines) {
			width = Math.max(width, font.width(line));
		}
		return width;
	}

	@Override
	public void extractText(GuiGraphicsExtractor graphics, Font font, int x, int y) {
		boolean shadow = TooltipHooks.textShadow(true);
		for (int index = 0; index < this.lines.size(); index++) {
			graphics.text(font, this.lines.get(index), x, y + index * LINE_HEIGHT, TEXT_COLOR, shadow);
		}
	}
}
