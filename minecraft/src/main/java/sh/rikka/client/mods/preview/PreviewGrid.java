package sh.rikka.client.mods.preview;

import it.unimi.dsi.fastutil.ints.IntArrayList;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import net.minecraft.util.Mth;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.component.ItemContainerContents;
import org.jspecify.annotations.Nullable;

record PreviewGrid(List<Cell> cells, int columns) {
	private static final int ROW = 9;
	private static final int THOUSAND = 1000;
	private static final int TEN_THOUSAND = 10_000;

	static PreviewGrid of(ContainerLayout layout, ItemContainerContents contents, PreviewMode mode) {
		List<ItemStack> slots = contents.itemCopies().toList();
		if (mode == PreviewMode.COMPACT) {
			PreviewGrid compact = compact(slots);
			if (!compact.cells.isEmpty()) {
				return compact;
			}
		}
		return full(layout, slots);
	}

	static PreviewGrid empty(ContainerLayout layout) {
		return full(layout, List.of());
	}

	int rows() {
		return Mth.positiveCeilDiv(this.cells.size(), this.columns);
	}

	private static PreviewGrid full(ContainerLayout layout, List<ItemStack> slots) {
		List<Cell> cells = new ArrayList<>(layout.size());
		for (int index = 0; index < layout.size(); index++) {
			cells.add(new Cell(index < slots.size() ? slots.get(index) : ItemStack.EMPTY, null));
		}
		return new PreviewGrid(List.copyOf(cells), layout.columns());
	}

	private static PreviewGrid compact(List<ItemStack> slots) {
		List<ItemStack> kinds = new ArrayList<>();
		IntArrayList counts = new IntArrayList();
		for (ItemStack stack : slots) {
			if (stack.isEmpty()) {
				continue;
			}
			int kind = indexOf(kinds, stack);
			if (kind < 0) {
				kinds.add(stack.copyWithCount(1));
				counts.add(stack.getCount());
			} else {
				counts.set(kind, counts.getInt(kind) + stack.getCount());
			}
		}
		List<Cell> cells = new ArrayList<>(kinds.size());
		for (int index = 0; index < kinds.size(); index++) {
			int count = counts.getInt(index);
			cells.add(new Cell(kinds.get(index), count == 1 ? null : countText(count)));
		}
		return new PreviewGrid(List.copyOf(cells), Math.clamp(cells.size(), 1, ROW));
	}

	private static int indexOf(List<ItemStack> kinds, ItemStack stack) {
		for (int index = 0; index < kinds.size(); index++) {
			if (ItemStack.isSameItemSameComponents(kinds.get(index), stack)) {
				return index;
			}
		}
		return -1;
	}

	private static String countText(int count) {
		if (count < THOUSAND) {
			return Integer.toString(count);
		}
		if (count < TEN_THOUSAND) {
			return String.format(Locale.ROOT, "%.1fk", Math.floor(count / 100.0) / 10.0);
		}
		return count / THOUSAND + "k";
	}

	record Cell(ItemStack stack, @Nullable String count) {
	}
}
