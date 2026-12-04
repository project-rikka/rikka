package sh.rikka.client.mods.tooltip;

import java.util.function.LongSupplier;
import net.minecraft.client.gui.screens.inventory.tooltip.TooltipRenderUtil;
import net.minecraft.util.Mth;
import net.minecraft.util.Util;
import org.joml.Matrix3x2fStack;
import org.joml.Vector2i;
import org.joml.Vector2ic;
import sh.rikka.client.ui.Smoothed;

final class TooltipScroll {
	static final int CHROME = TooltipRenderUtil.PADDING_LEFT + 1;
	static final int SCREEN_MARGIN = 4;

	private static final long SHOWN_NANOS = 250_000_000L;
	private static final float GLIDE_MILLIS = 45.0F;
	private static final float SETTLED = 0.01F;

	private final Axis horizontal = new Axis();
	private final Axis vertical = new Axis();
	private boolean shown;
	private long shownAt;
	private long signature;
	private float fractionX;
	private float fractionY;

	Vector2ic place(Vector2ic vanilla, Extent extent, LongSupplier signatureOf, Placement placement) {
		this.fractionX = 0.0F;
		this.fractionY = 0.0F;
		if (!Axis.overflows(extent.width(), extent.screenWidth()) && !Axis.overflows(extent.height(), extent.screenHeight())) {
			this.horizontal.fit();
			this.vertical.fit();
			this.shown = false;
			return vanilla;
		}
		long now = Util.getNanos();
		long signature = signatureOf.getAsLong();
		boolean fresh = !isShown(now) || signature != this.signature;
		this.shown = true;
		this.shownAt = now;
		this.signature = signature;
		float x = snap(this.horizontal.place(vanilla.x(), extent.width(), extent.screenWidth(), fresh, true, placement.smooth()), placement.guiScale());
		float y = snap(this.vertical.place(vanilla.y(), extent.height(), extent.screenHeight(), fresh, placement.startAtTop(), placement.smooth()), placement.guiScale());
		int left = Mth.floor(x);
		int top = Mth.floor(y);
		this.fractionX = x - left;
		this.fractionY = y - top;
		return new Vector2i(left, top);
	}

	void translate(Matrix3x2fStack pose) {
		if (this.fractionX != 0.0F || this.fractionY != 0.0F) {
			pose.translate(this.fractionX, this.fractionY);
		}
		this.fractionX = 0.0F;
		this.fractionY = 0.0F;
	}

	boolean scroll(double horizontalAmount, double verticalAmount, ScrollAxis primary, boolean swapped, float step) {
		if (!isShown(Util.getNanos())) {
			return false;
		}
		boolean used = false;
		if (horizontalAmount != 0.0) {
			used = this.horizontal.scroll((float) -horizontalAmount * step);
		}
		if (verticalAmount != 0.0) {
			Axis chosen = (primary == ScrollAxis.VERTICAL) != swapped ? this.vertical : this.horizontal;
			Axis other = chosen == this.vertical ? this.horizontal : this.vertical;
			used |= (chosen.isScrollable() ? chosen : other).scroll((float) verticalAmount * step);
		}
		return used;
	}

	void reset() {
		this.shown = false;
	}

	private boolean isShown(long now) {
		return this.shown && now - this.shownAt <= SHOWN_NANOS;
	}

	private static float snap(float position, int guiScale) {
		return Math.round(position * guiScale) / (float) guiScale;
	}

	record Extent(int width, int height, int screenWidth, int screenHeight) {
	}

	record Placement(boolean startAtTop, boolean smooth, int guiScale) {
	}

	private static final class Axis {
		private final Smoothed glide = new Smoothed(GLIDE_MILLIS, SETTLED, 0.0F);
		private boolean scrollable;
		private float low;
		private float high;
		private float target;

		static boolean overflows(int size, int screen) {
			return size + CHROME * 2 + SCREEN_MARGIN * 2 > screen;
		}

		void fit() {
			this.scrollable = false;
		}

		float place(int vanilla, int size, int screen, boolean fresh, boolean startAtStart, boolean smooth) {
			boolean wasScrollable = this.scrollable;
			this.scrollable = overflows(size, screen);
			if (!this.scrollable) {
				return vanilla;
			}
			this.low = screen - SCREEN_MARGIN - CHROME - size;
			this.high = SCREEN_MARGIN + CHROME;
			if (fresh || !wasScrollable) {
				this.target = startAtStart ? this.high : this.low;
				this.glide.snap(this.target);
			}
			this.target = Mth.clamp(this.target, this.low, this.high);
			if (!smooth) {
				this.glide.snap(this.target);
				return this.target;
			}
			return this.glide.update(this.target);
		}

		boolean isScrollable() {
			return this.scrollable;
		}

		boolean scroll(float delta) {
			if (!this.scrollable) {
				return false;
			}
			this.target = Mth.clamp(this.target + delta, this.low, this.high);
			return true;
		}
	}
}
