package sh.rikka.client.mods.tooltip;

import java.util.List;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.screens.inventory.tooltip.ClientTooltipComponent;
import org.joml.Matrix3x2fStack;
import org.joml.Vector2ic;

public final class TooltipHooks {
	private TooltipHooks() {
	}

	public static List<ClientTooltipComponent> lines(Font font, List<ClientTooltipComponent> lines, int screenWidth) {
		ScrollableTooltipsMod mod = ScrollableTooltipsMod.active();
		if (mod == null || !mod.wrap()) {
			return lines;
		}
		return TooltipLines.wrap(font, lines, screenWidth - (TooltipScroll.CHROME + TooltipScroll.SCREEN_MARGIN) * 2);
	}

	public static Vector2ic place(Vector2ic vanilla, int width, int height, int screenWidth, int screenHeight, List<ClientTooltipComponent> lines) {
		ScrollableTooltipsMod mod = ScrollableTooltipsMod.active();
		if (mod == null) {
			return vanilla;
		}
		return mod.place(vanilla, new TooltipScroll.Extent(width, height, screenWidth, screenHeight), lines);
	}

	public static void translate(Matrix3x2fStack pose) {
		ScrollableTooltipsMod mod = ScrollableTooltipsMod.active();
		if (mod != null) {
			mod.translate(pose);
		}
	}

	public static boolean textShadow(boolean vanilla) {
		ScrollableTooltipsMod mod = ScrollableTooltipsMod.active();
		return mod == null ? vanilla : vanilla && mod.textShadow();
	}
}
