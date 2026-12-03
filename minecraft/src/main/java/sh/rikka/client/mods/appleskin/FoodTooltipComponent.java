package sh.rikka.client.mods.appleskin;

import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.inventory.tooltip.ClientTooltipComponent;
import net.minecraft.client.renderer.RenderPipelines;
import net.minecraft.resources.Identifier;

final class FoodTooltipComponent implements ClientTooltipComponent {
	private static final int ROW_HEIGHT = 10;
	private static final int ROWS = 2;
	private static final int TEXT_COLOR = 0xFFAAAAAA;
	private static final int TEXT_GAP = 3;

	private final FoodValues food;

	FoodTooltipComponent(FoodTooltip tooltip) {
		this.food = tooltip.food();
	}

	@Override
	public int getHeight(Font font) {
		return ROW_HEIGHT * ROWS;
	}

	@Override
	public int getWidth(Font font) {
		return Math.max(width(font, hungerIcons()), width(font, saturationIcons()));
	}

	@Override
	public void extractImage(Font font, int x, int y, int width, int height, GuiGraphicsExtractor graphics) {
		int hungerIcons = hungerIcons();
		boolean overflow = hungerIcons > FoodSprites.BAR_ICONS;
		int shown = overflow ? 1 : hungerIcons;
		for (int index = 0; index < shown; index++) {
			int left = x + index * FoodSprites.PITCH;
			graphics.blitSprite(RenderPipelines.GUI_TEXTURED, FoodSprites.empty(this.food.rotten()), left, y, FoodSprites.SIZE, FoodSprites.SIZE);
			int mark = index * 2 + 1;
			if (overflow || mark < this.food.hunger()) {
				graphics.blitSprite(RenderPipelines.GUI_TEXTURED, FoodSprites.full(this.food.rotten()), left, y, FoodSprites.SIZE, FoodSprites.SIZE);
			} else if (mark == this.food.hunger()) {
				graphics.blitSprite(RenderPipelines.GUI_TEXTURED, FoodSprites.half(this.food.rotten()), left, y, FoodSprites.SIZE, FoodSprites.SIZE);
			}
		}
		if (overflow) {
			graphics.text(font, "\u00d7" + hungerIcons, x + FoodSprites.SIZE + TEXT_GAP, y + 1, TEXT_COLOR);
		}
		saturationRow(font, x, y + ROW_HEIGHT, graphics);
	}

	private void saturationRow(Font font, int x, int y, GuiGraphicsExtractor graphics) {
		int icons = saturationIcons();
		if (icons > FoodSprites.BAR_ICONS) {
			graphics.blitSprite(RenderPipelines.GUI_TEXTURED, FoodSprites.SATURATION_FULL, x, y, FoodSprites.SIZE, FoodSprites.SIZE);
			graphics.text(font, "\u00d7" + icons, x + FoodSprites.SIZE + TEXT_GAP, y + 1, TEXT_COLOR);
			return;
		}
		for (int index = 0; index < icons; index++) {
			int tier = FoodSprites.saturationTier(this.food.saturation() / 2.0F - index);
			if (tier > 0) {
				Identifier sprite = FoodSprites.saturation(tier);
				graphics.blitSprite(RenderPipelines.GUI_TEXTURED, sprite, x + index * FoodSprites.PITCH, y, FoodSprites.SIZE, FoodSprites.SIZE);
			}
		}
	}

	private int hungerIcons() {
		return (this.food.hunger() + 1) / 2;
	}

	private int saturationIcons() {
		return (int) Math.ceil(this.food.saturation() / 2.0F);
	}

	private static int width(Font font, int icons) {
		if (icons > FoodSprites.BAR_ICONS) {
			return FoodSprites.SIZE + TEXT_GAP + font.width("\u00d7" + icons);
		}
		return icons == 0 ? 0 : (icons - 1) * FoodSprites.PITCH + FoodSprites.SIZE;
	}
}
