package sh.rikka.client.mods.skinlayers;

import com.mojang.blaze3d.platform.NativeImage;
import java.io.IOException;
import net.minecraft.client.renderer.texture.AbstractTexture;
import net.minecraft.client.renderer.texture.DynamicTexture;
import net.minecraft.client.renderer.texture.ReloadableTexture;
import net.minecraft.client.renderer.texture.TextureContents;
import net.minecraft.server.packs.resources.ResourceManager;
import org.jspecify.annotations.Nullable;

final class SkinMask {
	static final int SIZE = 64;
	private static final int ALPHA_SHIFT = 24;

	private final byte[] alpha;

	private SkinMask(byte[] alpha) {
		this.alpha = alpha;
	}

	int alpha(int u, int v) {
		return this.alpha[v * SIZE + u] & 0xFF;
	}

	static @Nullable SkinMask of(AbstractTexture texture, ResourceManager resources) {
		if (texture instanceof DynamicTexture dynamic) {
			return of(dynamic.getPixels());
		}
		if (texture instanceof ReloadableTexture reloadable) {
			try (TextureContents contents = reloadable.loadContents(resources)) {
				return of(contents.image());
			} catch (IOException | RuntimeException failure) {
				return null;
			}
		}
		return null;
	}

	private static @Nullable SkinMask of(NativeImage image) {
		if (image.isClosed() || image.format() != NativeImage.Format.RGBA || image.getWidth() != SIZE || image.getHeight() != SIZE) {
			return null;
		}
		int[] pixels = image.getPixelsABGR();
		byte[] alpha = new byte[pixels.length];
		for (int index = 0; index < pixels.length; index++) {
			alpha[index] = (byte) (pixels[index] >>> ALPHA_SHIFT);
		}
		return new SkinMask(alpha);
	}
}
