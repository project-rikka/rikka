package sh.rikka.client.mods.potion;

import com.mojang.blaze3d.platform.NativeImage;
import java.util.HashMap;
import java.util.Map;
import java.util.Optional;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Hud;
import net.minecraft.client.renderer.texture.SpriteContents;
import net.minecraft.client.renderer.texture.TextureAtlas;
import net.minecraft.client.renderer.texture.TextureAtlasSprite;
import net.minecraft.core.Holder;
import net.minecraft.data.AtlasIds;
import net.minecraft.util.ARGB;
import net.minecraft.world.effect.MobEffect;
import org.jspecify.annotations.Nullable;
import os.rikka.Image;
import sh.rikka.client.mixin.render.SpriteContentsAccessor;

final class EffectIcons {
	private static final int UPSCALE = 8;
	private static final int CHANNELS = 4;

	private final Map<Holder<MobEffect>, Optional<Image>> images = new HashMap<>();

	@Nullable Image get(Holder<MobEffect> effect) {
		return this.images.computeIfAbsent(effect, EffectIcons::read).orElse(null);
	}

	void clear() {
		this.images.values().forEach(image -> image.ifPresent(Image::close));
		this.images.clear();
	}

	private static Optional<Image> read(Holder<MobEffect> effect) {
		TextureAtlas atlas = Minecraft.getInstance().getAtlasManager().getAtlasOrThrow(AtlasIds.GUI);
		TextureAtlasSprite sprite = atlas.getSprite(Hud.getMobEffectSprite(effect));
		if (sprite == atlas.missingSprite()) {
			return Optional.empty();
		}
		SpriteContents contents = sprite.contents();
		NativeImage source = ((SpriteContentsAccessor) contents).rikka$originalImage();
		int width = Math.min(contents.width(), source.getWidth());
		int height = Math.min(contents.height(), source.getHeight());
		return Optional.of(upscaled(source, width, height));
	}

	private static Image upscaled(NativeImage source, int width, int height) {
		int scaledWidth = width * UPSCALE;
		int scaledHeight = height * UPSCALE;
		byte[] pixels = new byte[scaledWidth * scaledHeight * CHANNELS];
		for (int y = 0; y < scaledHeight; y++) {
			for (int x = 0; x < scaledWidth; x++) {
				int argb = source.getPixel(x / UPSCALE, y / UPSCALE);
				int offset = (y * scaledWidth + x) * CHANNELS;
				pixels[offset] = (byte) ARGB.red(argb);
				pixels[offset + 1] = (byte) ARGB.green(argb);
				pixels[offset + 2] = (byte) ARGB.blue(argb);
				pixels[offset + 3] = (byte) ARGB.alpha(argb);
			}
		}
		return Image.fromRgba(scaledWidth, scaledHeight, pixels);
	}
}
