package sh.rikka.client.mods.preview;

import java.util.Optional;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.inventory.tooltip.ClientTooltipComponent;
import net.minecraft.network.chat.Component;
import sh.rikka.client.render.gui.KeyedTooltip;
import sh.rikka.client.render.gui.TooltipImage;

record ContainerPreview(PreviewGrid grid, int tint, Optional<Component> header, int contentKey) implements TooltipImage {
	private static final int HEADER_HEIGHT = 10;
	private static final int HEADER_COLOR = 0xFFAAAAAA;
	private static final int GAP_BELOW = 2;

	@Override
	public ClientTooltipComponent client() {
		return new Client(this);
	}

	private record Client(ContainerPreview preview) implements ClientTooltipComponent, KeyedTooltip {
		@Override
		public int contentKey() {
			return this.preview.contentKey;
		}

		@Override
		public int getHeight(Font font) {
			return headerHeight() + ContainerPanel.height(this.preview.grid) + GAP_BELOW;
		}

		@Override
		public int getWidth(Font font) {
			int header = this.preview.header.map(font::width).orElse(0);
			return Math.max(header, ContainerPanel.width(this.preview.grid));
		}

		@Override
		public void extractText(GuiGraphicsExtractor graphics, Font font, int x, int y) {
			this.preview.header.ifPresent(header -> graphics.text(font, header, x, y, HEADER_COLOR, true));
		}

		@Override
		public void extractImage(Font font, int x, int y, int w, int h, GuiGraphicsExtractor graphics) {
			ContainerPanel.extract(graphics, font, x, y + headerHeight(), this.preview.grid, this.preview.tint);
		}

		private int headerHeight() {
			return this.preview.header.isPresent() ? HEADER_HEIGHT : 0;
		}
	}
}
