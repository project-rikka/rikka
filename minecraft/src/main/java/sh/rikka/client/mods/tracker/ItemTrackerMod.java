package sh.rikka.client.mods.tracker;

import java.util.ArrayList;
import java.util.Collections;
import java.util.HashMap;
import java.util.Iterator;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.screens.inventory.AbstractContainerScreen;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import org.jspecify.annotations.Nullable;
import os.rikka.Rikka;
import os.rikka.View;
import sh.rikka.client.core.event.EventHandler;
import sh.rikka.client.core.mod.HudCanvas;
import sh.rikka.client.core.mod.OverlayHudMod;
import sh.rikka.client.core.setting.Anchor;
import sh.rikka.client.core.setting.BoolSetting;
import sh.rikka.client.core.setting.IntSetting;
import sh.rikka.client.core.setting.ScreenPosition;
import sh.rikka.client.game.event.DisconnectEvent;
import sh.rikka.client.game.event.TickEvent;
import sh.rikka.client.game.inventory.InventoryScan;
import sh.rikka.client.ui.hud.ItemPill;
import sh.rikka.client.ui.hud.RollingText;
import sh.rikka.client.ui.hud.RowStack;
import sh.rikka.client.ui.hud.style.HudLook;

public final class ItemTrackerMod extends OverlayHudMod {
	private static final float ROW_HEIGHT = ItemPill.HEIGHT;
	private static final float ROW_GAP = ItemPill.ROW_GAP;
	private static final float DELTA_SIZE = 14.0F;
	private static final float NAME_SIZE = 13.0F;
	private static final float SLIDE_DISTANCE = 36.0F;
	private static final float ARRIVAL_SHRINK = 0.15F;
	private static final int SETTLE_TICKS = 20;
	private static final int TICKS_PER_SECOND = 20;
	private static final String MINUS = "\u2212";
	private static final int SAMPLE_GAIN = 12;
	private static final int SAMPLE_LOSS = -1;

	private final IntSetting duration = integer("duration", 5, 1, 30);
	private final IntSetting maxRows = integer("max_rows", 6, 1, 12);
	private final BoolSetting gains = bool("gains", true);
	private final BoolSetting losses = bool("losses", true);
	private final BoolSetting screens = bool("screens", true);
	private final BoolSetting names = bool("names", true);
	private final BoolSetting background = bool("background", true);
	private final Map<String, Notice> notices = new LinkedHashMap<>();
	private final RowStack<Notice> stack = new RowStack<>();
	private Map<String, Stock> baseline = Map.of();
	private @Nullable LocalPlayer observedPlayer;
	private @Nullable ClientLevel observedLevel;
	private int settling;
	private long tick;
	private volatile List<Notice> shown = List.of();

	public ItemTrackerMod(ScreenPosition defaultPosition) {
		super("item_tracker", defaultPosition, "swap_horiz");
	}

	@Override
	protected void onDisable() {
		this.notices.clear();
		this.stack.clear();
		this.baseline = Map.of();
		this.observedPlayer = null;
		this.observedLevel = null;
		this.shown = List.of();
	}

	@EventHandler
	private void onDisconnect(DisconnectEvent event) {
		this.notices.clear();
		this.baseline = Map.of();
		this.observedPlayer = null;
		this.observedLevel = null;
	}

	@EventHandler
	private void onTick(TickEvent.Post event) {
		this.tick++;
		Minecraft minecraft = Minecraft.getInstance();
		LocalPlayer player = minecraft.player;
		if (player == null) {
			this.notices.clear();
			this.shown = editing() ? samples() : List.of();
			return;
		}
		Map<String, Stock> current = snapshot(player);
		if (player != this.observedPlayer || minecraft.level != this.observedLevel || player.isDeadOrDying()) {
			this.observedPlayer = player;
			this.observedLevel = minecraft.level;
			this.settling = SETTLE_TICKS;
			this.notices.clear();
		}
		boolean paused = !this.screens.get() && minecraft.gui.screen() instanceof AbstractContainerScreen<?>;
		if (this.settling > 0 || paused) {
			this.settling = Math.max(0, this.settling - 1);
		} else {
			record(current);
		}
		this.baseline = current;
		expire();
		this.shown = this.notices.isEmpty() && editing() ? samples() : order();
	}

	private static Map<String, Stock> snapshot(LocalPlayer player) {
		Map<String, Stock> stocks = new HashMap<>();
		for (ItemStack stack : InventoryScan.stacks(player, true, true, true)) {
			if (stack.isEmpty()) {
				continue;
			}
			String name = stack.getHoverName().getString();
			String key = BuiltInRegistries.ITEM.getKey(stack.getItem()) + "|" + name;
			Stock existing = stocks.get(key);
			stocks.put(key, existing == null ? new Stock(key, stack.copyWithCount(1), name, stack.getCount()) : existing.plus(stack.getCount()));
		}
		return stocks;
	}

	private void record(Map<String, Stock> current) {
		for (Stock stock : current.values()) {
			Stock before = this.baseline.get(stock.key());
			change(stock, stock.count() - (before == null ? 0 : before.count()));
		}
		for (Stock before : this.baseline.values()) {
			if (!current.containsKey(before.key())) {
				change(before, -before.count());
			}
		}
	}

	private void change(Stock stock, int delta) {
		if (delta == 0 || delta > 0 && !this.gains.get() || delta < 0 && !this.losses.get()) {
			return;
		}
		Notice notice = this.notices.get(stock.key());
		if (notice == null) {
			this.notices.put(stock.key(), new Notice(stock.key(), stock.icon(), stock.name(), delta, this.tick));
			return;
		}
		notice.merge(delta, this.tick);
		if (notice.delta() == 0) {
			this.notices.remove(stock.key());
		}
	}

	private void expire() {
		long lifetime = (long) this.duration.get() * TICKS_PER_SECOND;
		Iterator<Notice> iterator = this.notices.values().iterator();
		while (iterator.hasNext()) {
			if (this.tick - iterator.next().touchedTick() > lifetime) {
				iterator.remove();
			}
		}
		Iterator<Notice> oldest = this.notices.values().iterator();
		for (int excess = this.notices.size() - this.maxRows.get(); excess > 0 && oldest.hasNext(); excess--) {
			oldest.next();
			oldest.remove();
		}
	}

	private List<Notice> order() {
		List<Notice> newestFirst = new ArrayList<>(this.notices.values());
		Collections.reverse(newestFirst);
		return List.copyOf(newestFirst);
	}

	private List<Notice> samples() {
		return List.of(sample(Items.COBBLESTONE, SAMPLE_GAIN), sample(Items.ENDER_PEARL, SAMPLE_LOSS));
	}

	private static Notice sample(Item item, int delta) {
		ItemStack stack = new ItemStack(item);
		return new Notice("sample:" + BuiltInRegistries.ITEM.getKey(item), stack, stack.getHoverName().getString(), delta, 0L);
	}

	@Override
	public float width() {
		float widest = 0.0F;
		for (RowStack.Row<Notice> row : this.stack.rows()) {
			widest = Math.max(widest, rowWidth(row.value()));
		}
		for (Notice notice : this.shown) {
			widest = Math.max(widest, rowWidth(notice));
		}
		return widest;
	}

	@Override
	public float height() {
		int rows = this.shown.size();
		float targeted = rows == 0 ? 0.0F : (rows - 1) * (ROW_HEIGHT + ROW_GAP) + ROW_HEIGHT;
		return Math.max(targeted, this.stack.reach(ROW_HEIGHT));
	}

	@Override
	public boolean animating() {
		return !this.stack.isSettled();
	}

	@Override
	protected void view(View view, HudLook look) {
		List<RowStack.Row<Notice>> rows = this.stack.rows();
		float width = width();
		float height = height();
		boolean fromEnd = fromEnd();
		view.box(() -> {
				for (RowStack.Row<Notice> row : rows) {
					pill(view, look, row, width, RowStack.place(row.offset(), ROW_HEIGHT, height, fromEnd));
				}
			})
			.fillWidth()
			.fillHeight();
	}

	private void pill(View view, HudLook look, RowStack.Row<Notice> row, float boxWidth, float top) {
		Notice notice = row.value();
		String delta = delta(notice);
		float width = rowWidth(notice);
		float left = left(boxWidth, width, row.presence());
		float lift = lift(row.presence());
		ItemPill.view(view, look, this.background.get(), () -> {
				RollingText.view(view, look, delta, DELTA_SIZE, ItemPill.ICON, notice.rising(), false);
				if (this.names.get()) {
					look.mutedText(view.text(notice.name()).textSize(NAME_SIZE).textNoWrap());
				}
			})
			.key(notice.key())
			.position(left, top + lift)
			.width(width)
			.opacity(row.presence())
			.scale(1.0F - ARRIVAL_SHRINK * (1.0F - row.presence()));
	}

	@Override
	protected void extract(HudCanvas canvas) {
		this.stack.arrange(this.shown, ROW_HEIGHT + ROW_GAP);
		this.stack.advance();
		float width = width();
		float height = height();
		boolean fromEnd = fromEnd();
		for (RowStack.Row<Notice> row : this.stack.rows()) {
			if (!ItemPill.showsIcon(row.presence())) {
				continue;
			}
			float size = ItemPill.ICON * (1.0F - ARRIVAL_SHRINK * (1.0F - row.presence()));
			float top = RowStack.place(row.offset(), ROW_HEIGHT, height, fromEnd) + lift(row.presence());
			ItemPill.icon(canvas, row.value().icon(), left(width, rowWidth(row.value()), row.presence()), top, size);
		}
	}

	private float left(float boxWidth, float rowWidth, float presence) {
		float horizontal = position().get().anchor().horizontal();
		float slide = horizontal == 0.5F ? 0.0F : (1.0F - presence) * SLIDE_DISTANCE * (horizontal > 0.5F ? 1.0F : -1.0F);
		return (boxWidth - rowWidth) * horizontal + slide;
	}

	private float lift(float presence) {
		return position().get().anchor().horizontal() == 0.5F ? (1.0F - presence) * SLIDE_DISTANCE / 2.0F : 0.0F;
	}

	private boolean fromEnd() {
		Anchor anchor = position().get().anchor();
		return anchor.vertical() >= 1.0F;
	}

	private float rowWidth(Notice notice) {
		float content = RollingText.width(delta(notice), DELTA_SIZE);
		if (this.names.get()) {
			content += ItemPill.GAP + (float) Math.ceil(Rikka.textWidth(notice.name(), NAME_SIZE));
		}
		return ItemPill.width(content);
	}

	private static String delta(Notice notice) {
		int delta = notice.delta();
		return (delta > 0 ? "+" : MINUS) + Math.abs(delta);
	}
}
