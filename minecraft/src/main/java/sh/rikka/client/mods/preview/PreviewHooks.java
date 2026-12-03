package sh.rikka.client.mods.preview;

import java.util.Optional;
import java.util.function.Consumer;
import net.minecraft.network.chat.Component;
import net.minecraft.world.inventory.AbstractContainerMenu;
import net.minecraft.world.inventory.tooltip.TooltipComponent;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.phys.BlockHitResult;
import sh.rikka.client.mods.preview.memory.ContainerMemory;

public final class PreviewHooks {
	private PreviewHooks() {
	}

	public static Optional<TooltipComponent> tooltipImage(ItemStack stack, Optional<TooltipComponent> vanilla) {
		ShulkerPreviewMod mod = ShulkerPreviewMod.active();
		if (mod == null || vanilla.isPresent() || !mod.previewing()) {
			return vanilla;
		}
		ShulkerPreviewMod.Source source = mod.source(stack);
		return source == null ? vanilla : Optional.of(mod.preview(source));
	}

	public static void containerLines(ItemStack stack, Consumer<Component> lines, Runnable vanilla) {
		ShulkerPreviewMod mod = ShulkerPreviewMod.active();
		if (mod == null || mod.source(stack) == null) {
			vanilla.run();
			return;
		}
		if (mod.previewing()) {
			return;
		}
		vanilla.run();
		mod.hint().ifPresent(lines);
	}

	public static void interacted(BlockHitResult hit) {
		ContainerMemory memory = ContainerMemory.recording();
		if (memory != null) {
			memory.interacted(hit);
		}
	}

	public static void opened(int containerId, Component title) {
		ContainerMemory memory = ContainerMemory.recording();
		if (memory != null) {
			memory.opened(containerId, title);
		}
	}

	public static void contentsArrived(int containerId) {
		ContainerMemory memory = ContainerMemory.recording();
		if (memory != null) {
			memory.contentsArrived(containerId);
		}
	}

	public static void closing(AbstractContainerMenu menu) {
		ContainerMemory memory = ContainerMemory.recording();
		if (memory != null) {
			memory.closing(menu);
		}
	}
}
