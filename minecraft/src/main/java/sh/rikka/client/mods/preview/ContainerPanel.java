package sh.rikka.client.mods.preview;

import java.util.List;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.renderer.RenderPipelines;
import net.minecraft.resources.Identifier;
import net.minecraft.util.ARGB;

final class ContainerPanel {
	static final int SLOT = 18;

	private static final int BORDER = 4;
	private static final int BEVEL = 2;
	private static final int ITEM_INSET = 1;
	private static final int OUTLINE = 0xFF000000;
	private static final int HIGHLIGHT = 0xFFFFFFFF;
	private static final int SHADOW = 0xFF555555;
	private static final int FILL = 0xFFC6C6C6;
	private static final Identifier SLOT_SPRITE = Identifier.withDefaultNamespace("container/slot");

	private ContainerPanel() {
	}

	static int width(PreviewGrid grid) {
		return grid.columns() * SLOT + BORDER * 2;
	}

	static int height(PreviewGrid grid) {
		return grid.rows() * SLOT + BORDER * 2;
	}

	static void extract(GuiGraphicsExtractor graphics, Font font, int x, int y, PreviewGrid grid, int tint) {
		frame(graphics, x, y, x + width(grid), y + height(grid), tint);
		List<PreviewGrid.Cell> cells = grid.cells();
		for (int index = 0; index < cells.size(); index++) {
			int slotX = x + BORDER + index % grid.columns() * SLOT;
			int slotY = y + BORDER + index / grid.columns() * SLOT;
			graphics.blitSprite(RenderPipelines.GUI_TEXTURED, SLOT_SPRITE, slotX, slotY, SLOT, SLOT, tint);
			PreviewGrid.Cell cell = cells.get(index);
			if (!cell.stack().isEmpty()) {
				graphics.item(cell.stack(), slotX + ITEM_INSET, slotY + ITEM_INSET);
				graphics.itemDecorations(font, cell.stack(), slotX + ITEM_INSET, slotY + ITEM_INSET, cell.count());
			}
		}
	}

	private static void frame(GuiGraphicsExtractor graphics, int left, int top, int right, int bottom, int tint) {
		int outline = ARGB.multiply(OUTLINE, tint);
		int highlight = ARGB.multiply(HIGHLIGHT, tint);
		int shadow = ARGB.multiply(SHADOW, tint);
		graphics.fill(left + 1, top, right - 1, top + 1, outline);
		graphics.fill(left + 1, bottom - 1, right - 1, bottom, outline);
		graphics.fill(left, top + 1, left + 1, bottom - 1, outline);
		graphics.fill(right - 1, top + 1, right, bottom - 1, outline);
		graphics.fill(left + 1, top + 1, right - 1, bottom - 1, ARGB.multiply(FILL, tint));
		int inner = 1 + BEVEL;
		graphics.fill(left + 1, top + 1, right - inner, top + inner, highlight);
		graphics.fill(left + 1, top + inner, left + inner, bottom - inner, highlight);
		graphics.fill(left + inner, bottom - inner, right - 1, bottom - 1, shadow);
		graphics.fill(right - inner, top + inner, right - 1, bottom - inner, shadow);
	}
}
