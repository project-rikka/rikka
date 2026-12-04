package sh.rikka.client.mods.preview;

import com.mojang.blaze3d.platform.InputConstants;
import java.util.Optional;
import java.util.OptionalLong;
import net.minecraft.ChatFormatting;
import net.minecraft.core.component.DataComponents;
import net.minecraft.network.chat.Component;
import net.minecraft.world.item.BlockItem;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import net.minecraft.world.item.component.ItemContainerContents;
import net.minecraft.world.item.component.TooltipDisplay;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.ShulkerBoxBlock;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.core.mod.Category;
import sh.rikka.client.core.mod.Mod;
import sh.rikka.client.core.setting.BoolSetting;
import sh.rikka.client.core.setting.EnumSetting;
import sh.rikka.client.core.setting.KeybindSetting;
import sh.rikka.client.mods.preview.memory.ContainerMemory;
import sh.rikka.client.mods.preview.memory.Remembered;

public final class ShulkerPreviewMod extends Mod {
	private static volatile @Nullable ShulkerPreviewMod active;

	private final BoolSetting always = bool("always", false);
	private final KeybindSetting previewKey = keybind("preview_key", InputConstants.KEY_LSHIFT).visibleWhen(() -> !this.always.get());
	private final EnumSetting<PreviewMode> mode = choice("mode", PreviewMode.FULL);
	private final KeybindSetting switchKey = keybind("switch_key", InputConstants.KEY_LALT);
	private final BoolSetting colored = bool("colored", true);
	private final BoolSetting hint = bool("hint", true).visibleWhen(() -> !this.always.get());
	private final BoolSetting containers = bool("containers", true);
	private final BoolSetting enderChest = bool("ender_chest", true);
	private final ContainerMemory memory;
	private @Nullable LastGrid last;

	public ShulkerPreviewMod(ContainerMemory memory) {
		super("shulker_preview", Category.UTILITY, "deployed_code");
		this.memory = memory;
	}

	static @Nullable ShulkerPreviewMod active() {
		return active;
	}

	@Override
	protected void onEnable() {
		this.memory.retain();
		active = this;
	}

	@Override
	protected void onDisable() {
		active = null;
		this.memory.release();
	}

	@Nullable Source source(ItemStack stack) {
		ItemContainerContents contents = stack.get(DataComponents.CONTAINER);
		Block block = stack.getItem() instanceof BlockItem blockItem ? blockItem.getBlock() : null;
		if (contents != null) {
			TooltipDisplay display = stack.getOrDefault(DataComponents.TOOLTIP_DISPLAY, TooltipDisplay.DEFAULT);
			boolean allowed = block instanceof ShulkerBoxBlock || this.containers.get();
			if (!allowed || !display.shows(DataComponents.CONTAINER) || !contents.nonEmptyItems().iterator().hasNext()) {
				return null;
			}
			return new Source(block, contents.size(), contents, OptionalLong.empty());
		}
		if (this.enderChest.get() && stack.is(Items.ENDER_CHEST)) {
			Remembered remembered = this.memory.enderChest();
			if (remembered != null) {
				return new Source(remembered.block(), remembered.size(), remembered.contents(), OptionalLong.of(remembered.seenMillis()));
			}
		}
		return null;
	}

	boolean previewing() {
		return this.always.get() || this.previewKey.isHeld();
	}

	Optional<Component> hint() {
		if (!this.hint.get() || this.always.get() || !this.previewKey.isBound()) {
			return Optional.empty();
		}
		return Optional.of(Component.translatable(translationKey() + ".hint", this.previewKey.get().getDisplayName()).withStyle(ChatFormatting.GRAY));
	}

	ContainerPreview preview(Source source) {
		PreviewMode shown = this.switchKey.isHeld() ? this.mode.get().other() : this.mode.get();
		int tint = this.colored.get() ? PreviewTint.of(source.block) : PreviewTint.NONE;
		Optional<Component> header = source.seenMillis.isPresent()
			? Optional.of(SeenAge.describe(source.seenMillis.getAsLong()))
			: Optional.empty();
		return new ContainerPreview(grid(source, shown), tint, header, source.contents.hashCode());
	}

	private PreviewGrid grid(Source source, PreviewMode shown) {
		LastGrid cached = this.last;
		if (cached != null && cached.source.equals(source) && cached.mode == shown) {
			return cached.grid;
		}
		ContainerLayout layout = ContainerLayout.of(source.block, Math.max(source.size, source.contents.size()));
		PreviewGrid grid = PreviewGrid.of(layout, source.contents, shown);
		this.last = new LastGrid(source, shown, grid);
		return grid;
	}

	record Source(@Nullable Block block, int size, ItemContainerContents contents, OptionalLong seenMillis) {
	}

	private record LastGrid(Source source, PreviewMode mode, PreviewGrid grid) {
	}
}
