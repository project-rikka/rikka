package sh.rikka.client.mods.preview;

import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.util.Mth;
import net.minecraft.world.item.component.ItemContainerContents;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.phys.BlockHitResult;
import net.minecraft.world.phys.HitResult;
import org.joml.Matrix3x2fStack;
import org.jspecify.annotations.Nullable;
import os.rikka.Align;
import os.rikka.Element;
import os.rikka.FontWeight;
import os.rikka.View;
import sh.rikka.client.core.mod.HudCanvas;
import sh.rikka.client.core.mod.OverlayHudMod;
import sh.rikka.client.core.setting.BoolSetting;
import sh.rikka.client.core.setting.EnumSetting;
import sh.rikka.client.core.setting.ScreenPosition;
import sh.rikka.client.mods.preview.memory.ContainerMemory;
import sh.rikka.client.mods.preview.memory.Remembered;
import sh.rikka.client.ui.Smoothed;
import sh.rikka.client.ui.hud.SteadyText;
import sh.rikka.client.ui.hud.style.HudLook;

public final class ContainerPeekMod extends OverlayHudMod {
	private static final float SLOT = 18.0F * UNITS_PER_GUI_PIXEL;
	private static final float ITEM = 16.0F * UNITS_PER_GUI_PIXEL;
	private static final float PADDING = 6.0F;
	private static final float HEADER_HEIGHT = 20.0F;
	private static final float TITLE_SIZE = 12.0F;
	private static final float AGE_SIZE = 10.0F;
	private static final float AGE_GAP = 8.0F;
	private static final float SLOT_INSET = 2.0F;
	private static final float SLOT_RADIUS = 4.0F;
	private static final float APPEAR_MILLIS = 70.0F;
	private static final float HIDDEN_SCALE = 0.92F;
	private static final float EPSILON = 0.001F;
	private static final float NATIVE_VISIBILITY = 0.5F;
	private static final int SAMPLE_SIZE = 27;

	private final EnumSetting<PreviewMode> mode = choice("mode", PreviewMode.FULL);
	private final BoolSetting sneaking = bool("sneaking", false);
	private final BoolSetting background = bool("background", true);
	private final BoolSetting title = bool("title", true);
	private final BoolSetting age = bool("age", true);
	private final ContainerMemory memory;
	private final Smoothed visibility = new Smoothed(APPEAR_MILLIS, EPSILON, 0.0F);
	private @Nullable Peek shown;
	private @Nullable Peek sample;
	private @Nullable PreviewGrid placeholder;

	public ContainerPeekMod(ContainerMemory memory, ScreenPosition defaultPosition) {
		super("container_peek", defaultPosition, "pageview");
		this.memory = memory;
	}

	@Override
	protected void onEnable() {
		this.memory.retain();
	}

	@Override
	protected void onDisable() {
		this.memory.release();
		this.shown = null;
		this.sample = null;
		this.visibility.snap(0.0F);
	}

	@Override
	public float width() {
		return width(sizedGrid());
	}

	@Override
	public float height() {
		return height(sizedGrid());
	}

	@Override
	public boolean animating() {
		Peek target = target();
		return target != null && target != this.shown
			|| (target == null) != (this.visibility.value() == 0.0F)
			|| !this.visibility.isSettled();
	}

	@Override
	protected void view(View view, HudLook look) {
		Peek target = target();
		if (target != null) {
			this.shown = target;
		}
		float shownVisibility = this.visibility.update(target != null ? 1.0F : 0.0F);
		Peek peek = this.shown;
		if (peek == null || shownVisibility == 0.0F) {
			if (shownVisibility == 0.0F) {
				this.shown = null;
			}
			return;
		}
		view.column(() -> content(view, look, peek))
			.position(0.0F, 0.0F)
			.width(width(peek.grid))
			.height(height(peek.grid))
			.opacity(shownVisibility)
			.scale(Mth.lerp(shownVisibility, HIDDEN_SCALE, 1.0F));
	}

	@Override
	protected void extract(HudCanvas canvas) {
		Peek peek = this.shown;
		float shownVisibility = this.visibility.value();
		if (peek == null || shownVisibility < NATIVE_VISIBILITY) {
			return;
		}
		Matrix3x2fStack pose = canvas.graphics().pose();
		pose.pushMatrix();
		try {
			pose.scale(Mth.lerp(shownVisibility, HIDDEN_SCALE, 1.0F));
			float inset = (SLOT - ITEM) / 2.0F;
			List<PreviewGrid.Cell> cells = peek.grid.cells();
			for (int index = 0; index < cells.size(); index++) {
				PreviewGrid.Cell cell = cells.get(index);
				canvas.item(cell.stack(), slotX(peek.grid, index) + inset, slotY(peek.grid, index) + inset, ITEM, cell.count());
			}
		} finally {
			pose.popMatrix();
		}
	}

	private void content(View view, HudLook look, Peek peek) {
		float width = width(peek.grid);
		Element panel = view.box(() -> {
		}).position(0.0F, 0.0F).width(width).height(height(peek.grid));
		if (this.background.get()) {
			look.panel(panel);
		}
		if (hasHeader()) {
			header(view, look, peek, width - PADDING * 2.0F);
		}
		for (int index = 0; index < peek.grid.cells().size(); index++) {
			look.faintMark(view.box(() -> {
			})
				.position(slotX(peek.grid, index) + SLOT_INSET, slotY(peek.grid, index) + SLOT_INSET)
				.width(SLOT - SLOT_INSET * 2.0F)
				.height(SLOT - SLOT_INSET * 2.0F)
				.cornerRadius(SLOT_RADIUS));
		}
	}

	private void header(View view, HudLook look, Peek peek, float contentWidth) {
		String ageLabel = this.age.get() ? SeenAge.describe(peek.remembered.seenMillis()).getString() : null;
		float ageWidth = ageLabel == null ? 0.0F : SteadyText.width(ageLabel, AGE_SIZE) + AGE_GAP;
		float titleWidth = Math.max(0.0F, contentWidth - ageWidth);
		view.row(() -> {
			if (this.title.get()) {
				view.box(() -> view.row(() -> look.text(view.text(peek.remembered.title().getString())
						.textSize(TITLE_SIZE)
						.textWeight(FontWeight.MEDIUM)
						.textNoWrap())))
					.width(titleWidth)
					.height(HEADER_HEIGHT)
					.shrink(0.0F)
					.clipContent();
			}
			view.spacer();
			if (ageLabel != null) {
				look.mutedText(view.text(ageLabel).textSize(AGE_SIZE).textNoWrap());
			}
		}).position(PADDING, PADDING).width(contentWidth).height(HEADER_HEIGHT).alignItems(Align.CENTER);
	}

	private @Nullable Peek target() {
		Minecraft minecraft = Minecraft.getInstance();
		LocalPlayer player = minecraft.player;
		if (minecraft.gui.screen() == null
			&& minecraft.level != null
			&& player != null
			&& (!this.sneaking.get() || player.isShiftKeyDown())
			&& minecraft.hitResult instanceof BlockHitResult hit
			&& hit.getType() == HitResult.Type.BLOCK) {
			Remembered remembered = this.memory.at(minecraft.level, hit.getBlockPos());
			if (remembered != null) {
				return peek(remembered);
			}
		}
		if (!editing()) {
			this.sample = null;
			return null;
		}
		Peek current = this.sample;
		if (current == null || current.mode != this.mode.get()) {
			Remembered example = new Remembered(Blocks.CHEST, Blocks.CHEST.getName(), SAMPLE_SIZE, ItemContainerContents.EMPTY, System.currentTimeMillis());
			current = peek(example);
			this.sample = current;
		}
		return current;
	}

	private Peek peek(Remembered remembered) {
		PreviewMode current = this.mode.get();
		Peek last = this.shown;
		if (last != null && last.remembered == remembered && last.mode == current) {
			return last;
		}
		ContainerLayout layout = ContainerLayout.of(remembered.block(), Math.max(remembered.size(), remembered.contents().size()));
		return new Peek(remembered, current, PreviewGrid.of(layout, remembered.contents(), current));
	}

	private PreviewGrid sizedGrid() {
		Peek peek = this.shown != null ? this.shown : target();
		if (peek != null) {
			return peek.grid;
		}
		PreviewGrid grid = this.placeholder;
		if (grid == null) {
			grid = PreviewGrid.empty(ContainerLayout.of(Blocks.CHEST, SAMPLE_SIZE));
			this.placeholder = grid;
		}
		return grid;
	}

	private boolean hasHeader() {
		return this.title.get() || this.age.get();
	}

	private float gridTop() {
		return hasHeader() ? PADDING + HEADER_HEIGHT : PADDING;
	}

	private static float width(PreviewGrid grid) {
		return grid.columns() * SLOT + PADDING * 2.0F;
	}

	private float height(PreviewGrid grid) {
		return gridTop() + grid.rows() * SLOT + PADDING;
	}

	private static float slotX(PreviewGrid grid, int index) {
		return PADDING + index % grid.columns() * SLOT;
	}

	private float slotY(PreviewGrid grid, int index) {
		return gridTop() + index / grid.columns() * SLOT;
	}

	private record Peek(Remembered remembered, PreviewMode mode, PreviewGrid grid) {
	}
}
