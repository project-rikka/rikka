package sh.rikka.client.mods.counter;

import java.util.HashMap;
import java.util.List;
import java.util.Map;
import net.minecraft.client.Minecraft;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.world.item.ItemStack;
import os.rikka.View;
import sh.rikka.client.core.event.EventHandler;
import sh.rikka.client.core.mod.HudCanvas;
import sh.rikka.client.core.mod.OverlayHudMod;
import sh.rikka.client.core.setting.Anchor;
import sh.rikka.client.core.setting.BoolSetting;
import sh.rikka.client.core.setting.EnumSetting;
import sh.rikka.client.core.setting.ScreenPosition;
import sh.rikka.client.game.event.TickEvent;
import sh.rikka.client.game.inventory.InventoryScan;
import sh.rikka.client.ui.hud.ItemPill;
import sh.rikka.client.ui.hud.RollingText;
import sh.rikka.client.ui.hud.RowStack;
import sh.rikka.client.ui.hud.style.HudLook;

abstract class CounterHudMod extends OverlayHudMod {
	private static final float ROW_HEIGHT = ItemPill.HEIGHT;
	private static final float ROW_GAP = ItemPill.ROW_GAP;
	private static final float COUNT_SIZE = 14.0F;
	private static final float DETAIL_SIZE = 12.0F;
	private static final float EMPHASIS_GROWTH = 0.14F;
	private static final float ARRIVAL_SHRINK = 0.2F;

	private final EnumSetting<CounterLayout> layout = choice("layout", CounterLayout.VERTICAL);
	private final BoolSetting hideZero = bool("hide_zero", true);
	private final BoolSetting offhand = bool("offhand", true);
	private final BoolSetting background = bool("background", true);
	private final RowStack<CounterRow> stack = new RowStack<>();
	private final Map<String, Integer> counts = new HashMap<>();
	private final Map<String, Boolean> rising = new HashMap<>();
	private volatile List<CounterRow> target = List.of();

	protected CounterHudMod(String id, ScreenPosition defaultPosition, String icon) {
		super(id, defaultPosition, icon);
	}

	protected abstract List<CounterRow> rows(List<ItemStack> stacks);

	protected abstract List<CounterRow> samples();

	protected boolean countsArmor() {
		return false;
	}

	protected float emphasis(CounterRow row) {
		return 0.0F;
	}

	protected boolean emphasized() {
		return false;
	}

	@Override
	protected void onDisable() {
		this.stack.clear();
		this.counts.clear();
		this.rising.clear();
		this.target = List.of();
	}

	@EventHandler
	private void onTick(TickEvent.Post event) {
		LocalPlayer player = Minecraft.getInstance().player;
		List<CounterRow> rows = player == null ? List.of() : counted(player);
		for (CounterRow row : rows) {
			Integer previous = this.counts.put(row.key(), row.count());
			if (previous != null && previous != row.count()) {
				this.rising.put(row.key(), row.count() > previous);
			}
		}
		this.target = rows.isEmpty() && editing() ? samples() : rows;
	}

	private List<CounterRow> counted(LocalPlayer player) {
		List<CounterRow> rows = rows(InventoryScan.stacks(player, this.offhand.get(), countsArmor(), false));
		if (!this.hideZero.get()) {
			return rows;
		}
		return rows.stream().filter(row -> row.count() > 0 || !row.detail().isEmpty()).toList();
	}

	@Override
	public float width() {
		float cell = cell();
		if (this.layout.get() == CounterLayout.VERTICAL) {
			return cell;
		}
		return extent(cell + ROW_GAP, cell);
	}

	@Override
	public float height() {
		if (this.layout.get() == CounterLayout.VERTICAL) {
			return extent(ROW_HEIGHT + ROW_GAP, ROW_HEIGHT);
		}
		return this.target.isEmpty() && this.stack.rows().isEmpty() ? 0.0F : ROW_HEIGHT;
	}

	@Override
	public boolean animating() {
		return !this.stack.isSettled() || emphasized();
	}

	@Override
	protected void view(View view, HudLook look) {
		List<RowStack.Row<CounterRow>> rows = this.stack.rows();
		float cell = cell();
		boolean vertical = this.layout.get() == CounterLayout.VERTICAL;
		float extent = vertical ? height() : width();
		boolean fromEnd = fromEnd(vertical);
		view.box(() -> {
				for (RowStack.Row<CounterRow> row : rows) {
					pill(view, look, row, cell, vertical, RowStack.place(row.offset(), vertical ? ROW_HEIGHT : cell, extent, fromEnd));
				}
			})
			.fillWidth()
			.fillHeight();
	}

	private void pill(View view, HudLook look, RowStack.Row<CounterRow> row, float cell, boolean vertical, float offset) {
		CounterRow value = row.value();
		float emphasis = emphasis(value);
		boolean rising = this.rising.getOrDefault(value.key(), true);
		ItemPill.view(view, look, this.background.get(), () -> {
				RollingText.view(view, look, Integer.toString(value.count()), COUNT_SIZE, ItemPill.ICON, rising, false);
				if (!value.detail().isEmpty()) {
					RollingText.view(view, look, value.detail(), DETAIL_SIZE, ItemPill.ICON, rising, true);
				}
			})
			.key(value.key())
			.position(vertical ? 0.0F : offset, vertical ? offset : 0.0F)
			.width(cell)
			.opacity(row.presence())
			.scale((1.0F - ARRIVAL_SHRINK * (1.0F - row.presence())) * (1.0F + EMPHASIS_GROWTH * emphasis));
	}

	@Override
	protected void extract(HudCanvas canvas) {
		boolean vertical = this.layout.get() == CounterLayout.VERTICAL;
		float cell = cell();
		this.stack.arrange(this.target, vertical ? ROW_HEIGHT + ROW_GAP : cell + ROW_GAP);
		this.stack.advance();
		float extent = vertical ? height() : width();
		boolean fromEnd = fromEnd(vertical);
		for (RowStack.Row<CounterRow> row : this.stack.rows()) {
			if (!ItemPill.showsIcon(row.presence())) {
				continue;
			}
			float size = ItemPill.ICON * (1.0F - ARRIVAL_SHRINK * (1.0F - row.presence())) * (1.0F + EMPHASIS_GROWTH * emphasis(row.value()));
			float offset = RowStack.place(row.offset(), vertical ? ROW_HEIGHT : cell, extent, fromEnd);
			ItemPill.icon(canvas, row.value().icon(), vertical ? 0.0F : offset, vertical ? offset : 0.0F, size);
		}
	}

	private boolean fromEnd(boolean vertical) {
		Anchor anchor = position().get().anchor();
		return (vertical ? anchor.vertical() : anchor.horizontal()) >= 1.0F;
	}

	private float cell() {
		float widest = 0.0F;
		for (RowStack.Row<CounterRow> row : this.stack.rows()) {
			widest = Math.max(widest, textWidth(row.value()));
		}
		for (CounterRow row : this.target) {
			widest = Math.max(widest, textWidth(row));
		}
		return ItemPill.width(widest);
	}

	private static float textWidth(CounterRow row) {
		float width = RollingText.width(Integer.toString(row.count()), COUNT_SIZE);
		if (!row.detail().isEmpty()) {
			width += ItemPill.GAP + RollingText.width(row.detail(), DETAIL_SIZE);
		}
		return width;
	}

	private float extent(float pitch, float size) {
		int rows = this.target.size();
		float targeted = rows == 0 ? 0.0F : (rows - 1) * pitch + size;
		return Math.max(targeted, this.stack.reach(size));
	}
}
