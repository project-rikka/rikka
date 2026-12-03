package sh.rikka.client.mods.tooltip;

import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.client.Options;
import net.minecraft.client.gui.screens.inventory.tooltip.ClientTooltipComponent;
import org.joml.Matrix3x2fStack;
import org.joml.Vector2ic;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.core.event.EventHandler;
import sh.rikka.client.core.event.Priority;
import sh.rikka.client.core.mod.Category;
import sh.rikka.client.core.mod.Mod;
import sh.rikka.client.core.setting.BoolSetting;
import sh.rikka.client.core.setting.EnumSetting;
import sh.rikka.client.core.setting.IntSetting;
import sh.rikka.client.game.event.MouseScrollEvent;

public final class ScrollableTooltipsMod extends Mod {
	private static volatile @Nullable ScrollableTooltipsMod active;

	private final EnumSetting<ScrollAxis> axis = choice("axis", ScrollAxis.VERTICAL);
	private final BoolSetting startAtTop = bool("start_at_top", true);
	private final IntSetting speed = integer("speed", 12, 2, 60);
	private final BoolSetting invert = bool("invert", false);
	private final BoolSetting smooth = bool("smooth", true);
	private final BoolSetting wrap = bool("wrap", false);
	private final BoolSetting textShadow = bool("text_shadow", true);
	private final TooltipScroll scroll = new TooltipScroll();

	public ScrollableTooltipsMod() {
		super("scrollable_tooltips", Category.UTILITY, "swap_vert");
	}

	static @Nullable ScrollableTooltipsMod active() {
		return active;
	}

	@Override
	protected void onEnable() {
		active = this;
	}

	@Override
	protected void onDisable() {
		active = null;
		this.scroll.reset();
	}

	boolean wrap() {
		return this.wrap.get();
	}

	boolean textShadow() {
		return this.textShadow.get();
	}

	Vector2ic place(Vector2ic vanilla, TooltipScroll.Extent extent, List<ClientTooltipComponent> lines) {
		int guiScale = Minecraft.getInstance().getWindow().getGuiScale();
		return this.scroll.place(vanilla, extent, () -> TooltipLines.signature(lines), new TooltipScroll.Placement(this.startAtTop.get(), this.smooth.get(), guiScale));
	}

	void translate(Matrix3x2fStack pose) {
		this.scroll.translate(pose);
	}

	@EventHandler(priority = Priority.HIGH)
	private void onScroll(MouseScrollEvent event) {
		Minecraft minecraft = Minecraft.getInstance();
		if (minecraft.gui.screen() == null) {
			return;
		}
		Options options = minecraft.options;
		boolean discrete = options.discreteMouseScroll().get();
		double sensitivity = options.mouseWheelSensitivity().get();
		double horizontal = (discrete ? Math.signum(event.horizontal()) : event.horizontal()) * sensitivity;
		double vertical = (discrete ? Math.signum(event.vertical()) : event.vertical()) * sensitivity;
		float step = this.invert.get() ? -this.speed.get() : this.speed.get();
		if (this.scroll.scroll(horizontal, vertical, this.axis.get(), minecraft.hasShiftDown(), step)) {
			event.cancel();
		}
	}
}
