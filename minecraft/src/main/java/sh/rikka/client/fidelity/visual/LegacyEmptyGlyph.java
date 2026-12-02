package sh.rikka.client.fidelity.visual;

import com.mojang.blaze3d.font.GlyphBitmap;
import com.mojang.blaze3d.font.GlyphInfo;
import com.mojang.renderpearl.api.textures.GpuTexture;
import net.minecraft.client.gui.font.GlyphStitcher;
import net.minecraft.client.gui.font.glyphs.BakedSheetGlyph;
import org.jspecify.annotations.Nullable;

public enum LegacyEmptyGlyph implements GlyphInfo {
	INSTANCE;

	private static final int WIDTH = 0;
	private static final int HEIGHT = 8;

	@Override
	public float getAdvance() {
		return WIDTH;
	}

	public @Nullable BakedSheetGlyph bake(GlyphStitcher stitcher) {
		return stitcher.stitch(this, new GlyphBitmap() {
			@Override
			public int getPixelWidth() {
				return WIDTH;
			}

			@Override
			public int getPixelHeight() {
				return HEIGHT;
			}

			@Override
			public void upload(int x, int y, GpuTexture texture) {
			}

			@Override
			public float getOversample() {
				return 1.0F;
			}

			@Override
			public boolean isColored() {
				return true;
			}
		});
	}
}
