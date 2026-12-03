package sh.rikka.client.mods.preview;

import net.minecraft.util.ARGB;
import net.minecraft.world.item.DyeColor;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.EnderChestBlock;
import net.minecraft.world.level.block.ShulkerBoxBlock;
import org.jspecify.annotations.Nullable;

final class PreviewTint {
	static final int NONE = 0xFFFFFFFF;

	private static final int UNDYED_SHULKER = 0xFF976997;
	private static final int ENDER_CHEST = 0xFF1F6F62;
	private static final float LIGHTEN = 0.35F;

	private PreviewTint() {
	}

	static int of(@Nullable Block block) {
		int base = switch (block) {
			case ShulkerBoxBlock shulker -> shulkerColor(shulker.getColor());
			case EnderChestBlock enderChest -> ENDER_CHEST;
			case null, default -> NONE;
		};
		return base == NONE ? NONE : ARGB.srgbLerp(LIGHTEN, base, NONE);
	}

	private static int shulkerColor(@Nullable DyeColor color) {
		return color == null ? UNDYED_SHULKER : ARGB.opaque(color.getTextureDiffuseColor());
	}
}
