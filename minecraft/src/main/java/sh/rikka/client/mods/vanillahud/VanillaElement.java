package sh.rikka.client.mods.vanillahud;

import java.util.Optional;
import java.util.function.Supplier;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.network.chat.Component;
import org.jspecify.annotations.Nullable;
import org.joml.Matrix3x2fStack;
import sh.rikka.client.core.mod.HudBounds;
import sh.rikka.client.core.mod.HudEditing;
import sh.rikka.client.core.mod.HudElement;
import sh.rikka.client.core.mod.HudKind;
import sh.rikka.client.core.mod.HudMod;
import sh.rikka.client.core.mod.Mod;
import sh.rikka.client.core.setting.BoolSetting;
import sh.rikka.client.core.setting.DoubleSetting;
import sh.rikka.client.core.setting.PositionSetting;

public final class VanillaElement implements HudElement {
	private static final String ID_PREFIX = "vanilla_hud.";

	private final VanillaElementKind part;
	private final BoolSetting visible;
	private final PositionSetting position;
	private final DoubleSetting scale;
	private volatile GuiRect natural = GuiRect.EMPTY;
	private boolean drawn;

	VanillaElement(VanillaElementKind part, BoolSetting visible, PositionSetting position, DoubleSetting scale) {
		this.part = part;
		this.visible = visible;
		this.position = position;
		this.scale = scale;
	}

	@Override
	public String id() {
		return ID_PREFIX + this.part.id();
	}

	@Override
	public Component name() {
		return this.part.displayName();
	}

	@Override
	public String icon() {
		return this.part.icon();
	}

	@Override
	public Optional<Mod> owner() {
		return Optional.empty();
	}

	@Override
	public HudKind kind() {
		return HudKind.VANILLA;
	}

	@Override
	public boolean isEnabled() {
		return !this.part.requiresWorld() || Minecraft.getInstance().level != null;
	}

	@Override
	public PositionSetting position() {
		return this.position;
	}

	@Override
	public DoubleSetting scale() {
		return this.scale;
	}

	@Override
	public Optional<BoolSetting> visibility() {
		return Optional.of(this.visible);
	}

	@Override
	public float width() {
		return this.natural.width() * HudMod.UNITS_PER_GUI_PIXEL;
	}

	@Override
	public float height() {
		return this.natural.height() * HudMod.UNITS_PER_GUI_PIXEL;
	}

	@Override
	public HudBounds bounds(float screenWidth, float screenHeight) {
		if (isUntouched()) {
			GuiRect natural = this.natural;
			float units = HudMod.UNITS_PER_GUI_PIXEL;
			return new HudBounds(natural.left() * units, natural.top() * units, natural.width() * units, natural.height() * units);
		}
		return anchored(screenWidth, screenHeight);
	}

	boolean isUntouched() {
		return this.position.isDefault() && this.scale.isDefault();
	}

	void clearDrawn() {
		this.drawn = false;
	}

	boolean wasDrawn() {
		return this.drawn;
	}

	void draw(GuiGraphicsExtractor graphics, Supplier<GuiRect> natural, Runnable content) {
		if (this.visible.get() || HudEditing.isEditing(HudKind.VANILLA)) {
			place(graphics, natural, content);
		} else {
			measure(natural);
		}
	}

	void place(GuiGraphicsExtractor graphics, Supplier<GuiRect> natural, Runnable content) {
		measure(natural);
		GuiTransform transform = transform(graphics.guiWidth(), graphics.guiHeight());
		if (transform == null) {
			content.run();
			return;
		}
		Matrix3x2fStack pose = graphics.pose();
		pose.pushMatrix();
		try {
			transform.apply(pose);
			content.run();
		} finally {
			pose.popMatrix();
		}
	}

	public @Nullable GuiTransform transform(int guiWidth, int guiHeight) {
		if (isUntouched()) {
			return null;
		}
		GuiRect natural = this.natural;
		float units = HudMod.UNITS_PER_GUI_PIXEL;
		HudBounds placed = anchored(guiWidth * units, guiHeight * units);
		float scale = this.scale.getFloat();
		float dx = placed.left() / units - scale * natural.left();
		float dy = placed.top() / units - scale * natural.top();
		if (scale == 1.0F) {
			dx = Math.round(dx);
			dy = Math.round(dy);
		}
		return new GuiTransform(dx, dy, scale);
	}

	private void measure(Supplier<GuiRect> natural) {
		this.drawn = true;
		if (!isUntouched() || HudEditing.isEditing(HudKind.VANILLA)) {
			this.natural = natural.get();
		}
	}
}
