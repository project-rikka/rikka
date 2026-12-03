package sh.rikka.client.ui.hud;

import net.minecraft.world.item.ItemStack;
import os.rikka.Align;
import os.rikka.Element;
import os.rikka.View;
import sh.rikka.client.core.mod.HudCanvas;
import sh.rikka.client.core.mod.HudMod;
import sh.rikka.client.ui.hud.style.HudLook;

public final class ItemPill {
	public static final float ICON = 16.0F * HudMod.UNITS_PER_GUI_PIXEL;
	public static final float GAP = 7.0F;
	public static final float ROW_GAP = 4.0F;

	private static final float PADDING_X = 9.0F;
	private static final float PADDING_Y = 5.0F;
	private static final float ICON_VISIBLE_PRESENCE = 0.5F;

	public static final float HEIGHT = ICON + PADDING_Y * 2.0F;

	private ItemPill() {
	}

	public static float width(float contentWidth) {
		return PADDING_X * 2.0F + ICON + GAP + contentWidth;
	}

	public static Element view(View view, HudLook look, boolean background, Runnable content) {
		Element pill = view.box(() -> view.row(() -> {
					view.box(() -> {
					}).width(ICON).height(ICON).shrink(0.0F);
					content.run();
				})
				.fillHeight()
				.gap(GAP)
				.alignItems(Align.CENTER))
			.height(HEIGHT)
			.shrink(0.0F)
			.paddingEdges(0.0F, PADDING_X, 0.0F, PADDING_X);
		if (background) {
			look.panel(pill);
		}
		return pill;
	}

	public static boolean showsIcon(float presence) {
		return presence >= ICON_VISIBLE_PRESENCE;
	}

	public static void icon(HudCanvas canvas, ItemStack icon, float left, float top, float size) {
		canvas.item(icon, left + PADDING_X + (ICON - size) / 2.0F, top + (HEIGHT - size) / 2.0F, size);
	}
}
