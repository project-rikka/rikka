package sh.rikka.client.mods.hud.panel;

import java.util.ArrayList;
import java.util.EnumMap;
import java.util.EnumSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import net.minecraft.client.Minecraft;
import net.minecraft.client.player.LocalPlayer;
import os.rikka.Align;
import os.rikka.Element;
import os.rikka.TransitionStyle;
import os.rikka.View;
import sh.rikka.client.core.event.EventHandler;
import sh.rikka.client.core.mod.HudMod;
import sh.rikka.client.core.mod.SimpleHudMod;
import sh.rikka.client.core.setting.BoolSetting;
import sh.rikka.client.core.setting.EnumSetSetting;
import sh.rikka.client.core.setting.EnumSetting;
import sh.rikka.client.core.setting.IntSetting;
import sh.rikka.client.core.setting.ScreenPosition;
import sh.rikka.client.game.event.TickEvent;
import sh.rikka.client.ui.hud.RollingText;
import sh.rikka.client.ui.hud.style.HudLook;

public final class VitalsMod extends HudMod {
	private static final float PILL_HEIGHT = SimpleHudMod.HEIGHT;
	private static final float PADDING = 8.0F;
	private static final float STACK_PADDING = 6.0F;
	private static final float ICON_SIZE = 15.0F;
	private static final float TEXT_SIZE = 13.0F;
	private static final float ICON_GAP = 6.0F;
	private static final float SEGMENT_GAP = 14.0F;
	private static final float ROW_HEIGHT = 22.0F;
	private static final float ROW_GAP = 2.0F;
	private static final float MAX_FOOD = 20.0F;

	private final EnumSetSetting<VitalStat> stats = choices("stats", EnumSet.of(VitalStat.HEALTH, VitalStat.ABSORPTION, VitalStat.FOOD));
	private final EnumSetting<VitalsLayout> layout = choice("layout", VitalsLayout.INLINE);
	private final EnumSetting<VitalsUnit> unit = choice("unit", VitalsUnit.POINTS);
	private final IntSetting decimals = integer("decimals", 1, 0, 2);
	private final BoolSetting showMax = bool("max", false);
	private final BoolSetting icon = bool("icon", true);
	private final BoolSetting background = bool("background", true);
	private final Map<VitalStat, Float> previous = new EnumMap<>(VitalStat.class);
	private final Map<VitalStat, Boolean> rising = new EnumMap<>(VitalStat.class);
	private volatile List<Segment> segments = List.of();

	private record Segment(VitalStat stat, String text, boolean rising) {
	}

	public VitalsMod(ScreenPosition defaultPosition) {
		super("vitals", defaultPosition, "favorite");
	}

	@Override
	protected void onDisable() {
		this.previous.clear();
		this.rising.clear();
		this.segments = List.of();
	}

	@EventHandler
	private void onTick(TickEvent.Post event) {
		LocalPlayer player = Minecraft.getInstance().player;
		if (player == null) {
			this.segments = List.of();
			return;
		}
		boolean preview = editing();
		float absorption = player.getAbsorptionAmount();
		List<Segment> next = new ArrayList<>();
		for (VitalStat stat : this.stats.get()) {
			if (stat == VitalStat.ABSORPTION && absorption <= 0.0F && !preview) {
				continue;
			}
			float value = value(player, stat);
			Float before = this.previous.put(stat, value);
			if (before != null && before != value) {
				this.rising.put(stat, value > before);
			}
			next.add(new Segment(stat, text(player, stat, value), this.rising.getOrDefault(stat, true)));
		}
		this.segments = List.copyOf(next);
	}

	private static float value(LocalPlayer player, VitalStat stat) {
		return switch (stat) {
			case HEALTH -> player.getHealth();
			case ABSORPTION -> player.getAbsorptionAmount();
			case FOOD -> player.getFoodData().getFoodLevel();
			case SATURATION -> player.getFoodData().getSaturationLevel();
		};
	}

	private String text(LocalPlayer player, VitalStat stat, float value) {
		VitalsUnit unit = this.unit.get();
		String shown = number(unit.of(value), stat);
		if (!this.showMax.get()) {
			return shown;
		}
		return switch (stat) {
			case HEALTH -> shown + "/" + number(unit.of(player.getMaxHealth()), stat);
			case FOOD -> shown + "/" + number(unit.of(MAX_FOOD), stat);
			case ABSORPTION, SATURATION -> shown;
		};
	}

	private String number(float value, VitalStat stat) {
		boolean whole = stat == VitalStat.FOOD && this.unit.get() == VitalsUnit.POINTS;
		return String.format(Locale.ROOT, "%." + (whole ? 0 : this.decimals.get()) + "f", value);
	}

	@Override
	public float width() {
		List<Segment> shown = this.segments;
		if (shown.isEmpty()) {
			return 0.0F;
		}
		if (this.layout.get() == VitalsLayout.STACKED) {
			float widest = 0.0F;
			for (Segment segment : shown) {
				widest = Math.max(widest, segmentWidth(segment));
			}
			return STACK_PADDING * 2.0F + widest;
		}
		float total = PADDING * 2.0F + (shown.size() - 1) * SEGMENT_GAP;
		for (Segment segment : shown) {
			total += segmentWidth(segment);
		}
		return total;
	}

	@Override
	public float height() {
		int rows = this.segments.size();
		if (rows == 0) {
			return 0.0F;
		}
		if (this.layout.get() == VitalsLayout.STACKED) {
			return STACK_PADDING * 2.0F + rows * ROW_HEIGHT + (rows - 1) * ROW_GAP;
		}
		return PILL_HEIGHT;
	}

	@Override
	protected void view(View view, HudLook look) {
		List<Segment> shown = this.segments;
		if (shown.isEmpty()) {
			return;
		}
		boolean stacked = this.layout.get() == VitalsLayout.STACKED;
		Element panel = view.box(() -> {
				Element content = stacked ? view.column(() -> segments(view, look, shown, ROW_HEIGHT)) : view.row(() -> segments(view, look, shown, PILL_HEIGHT));
				content.fillWidth().fillHeight().gap(stacked ? ROW_GAP : SEGMENT_GAP).alignItems(stacked ? Align.START : Align.CENTER);
			})
			.fillWidth()
			.fillHeight()
			.paddingEdges(stacked ? STACK_PADDING : 0.0F, stacked ? STACK_PADDING : PADDING, stacked ? STACK_PADDING : 0.0F, stacked ? STACK_PADDING : PADDING);
		if (this.background.get()) {
			look.panel(panel);
		}
	}

	private void segments(View view, HudLook look, List<Segment> shown, float height) {
		for (Segment segment : shown) {
			view.row(() -> {
					if (this.icon.get()) {
						look.text(view.icon(segment.stat().icon()).iconSize(ICON_SIZE));
					}
					RollingText.view(view, look, segment.text(), TEXT_SIZE, height, segment.rising(), false);
				})
				.key(segment.stat().name())
				.height(height)
				.gap(ICON_GAP)
				.alignItems(Align.CENTER)
				.shrink(0.0F)
				.transition(TransitionStyle.FADE_SCALE)
				.glide();
		}
	}

	private float segmentWidth(Segment segment) {
		return (this.icon.get() ? ICON_SIZE + ICON_GAP : 0.0F) + RollingText.width(segment.text(), TEXT_SIZE);
	}
}
