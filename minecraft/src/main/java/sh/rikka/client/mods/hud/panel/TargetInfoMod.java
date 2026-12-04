package sh.rikka.client.mods.hud.panel;

import java.util.List;
import java.util.Locale;
import java.util.Objects;
import java.util.function.UnaryOperator;
import net.minecraft.ChatFormatting;
import net.minecraft.client.Minecraft;
import net.minecraft.client.player.AbstractClientPlayer;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.util.ARGB;
import net.minecraft.util.Mth;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.entity.LivingEntity;
import org.joml.Matrix3x2fStack;
import org.jspecify.annotations.Nullable;
import os.rikka.Align;
import os.rikka.ColorRole;
import os.rikka.Element;
import os.rikka.FontWeight;
import os.rikka.Justification;
import os.rikka.TransitionStyle;
import os.rikka.View;
import sh.rikka.client.RikkaClient;
import sh.rikka.client.core.mod.HudCanvas;
import sh.rikka.client.core.mod.OverlayHudMod;
import sh.rikka.client.core.setting.BoolSetting;
import sh.rikka.client.core.setting.ScreenPosition;
import sh.rikka.client.mods.privacy.PrivacyHooks;
import sh.rikka.client.ui.Smoothed;
import sh.rikka.client.ui.hud.SteadyText;
import sh.rikka.client.ui.hud.style.HudLook;

public final class TargetInfoMod extends OverlayHudMod {
	private static final List<EquipmentSlot> EQUIPMENT = List.of(
		EquipmentSlot.MAINHAND,
		EquipmentSlot.HEAD,
		EquipmentSlot.CHEST,
		EquipmentSlot.LEGS,
		EquipmentSlot.FEET
	);
	private static final float PADDING = 7.0F;
	private static final float PORTRAIT_GAP = 8.0F;
	private static final float PORTRAIT_RADIUS = 5.0F;
	private static final float NAME_SIZE = 13.0F;
	private static final float NAME_HEIGHT = 16.0F;
	private static final float DETAIL_SIZE = 11.0F;
	private static final float DISTANCE_GAP = 6.0F;
	private static final float ITEM = 16.0F * UNITS_PER_GUI_PIXEL;
	private static final float ITEM_GAP = 2.0F;
	private static final float SLOT_INSET = 3.0F;
	private static final float SLOT_RADIUS = 4.0F;
	private static final float EQUIPMENT_GAP = 3.0F;
	private static final float CONTENT_WIDTH = EQUIPMENT.size() * ITEM + (EQUIPMENT.size() - 1) * ITEM_GAP;
	private static final float HEALTH_HEIGHT = 14.0F;
	private static final float HEALTH_GAP = 4.0F;
	private static final float SECTION_GAP = 6.0F;
	private static final float BAR_HEIGHT = 5.0F;
	private static final float LABEL_GAP = 8.0F;
	private static final float HEART = 11.0F;
	private static final float HEART_GAP = 3.0F;
	private static final float APPEAR_MILLIS = 70.0F;
	private static final float HEALTH_MILLIS = 90.0F;
	private static final float TRAIL_MILLIS = 380.0F;
	private static final float HIDDEN_SCALE = 0.92F;
	private static final float EPSILON = 0.001F;
	private static final float NATIVE_VISIBILITY = 0.5F;
	private static final int HURT_TINT = 0xFFFF7070;
	private static final int UNTINTED = 0xFFFFFFFF;

	private final BoolSetting background = bool("background", true);
	private final BoolSetting portrait = bool("portrait", true);
	private final BoolSetting equipment = bool("equipment", true);
	private final BoolSetting distance = bool("distance", false);
	private final Smoothed visibility = new Smoothed(APPEAR_MILLIS, EPSILON, 0.0F);
	private final Smoothed health = new Smoothed(HEALTH_MILLIS, EPSILON, 0.0F);
	private final Smoothed shielded = new Smoothed(HEALTH_MILLIS, EPSILON, 0.0F);
	private final Smoothed trail = new Smoothed(TRAIL_MILLIS, EPSILON, 0.0F);
	private @Nullable LivingEntity shown;

	public TargetInfoMod(ScreenPosition defaultPosition) {
		super("target_info", defaultPosition, "person_search");
	}

	@Override
	protected void onDisable() {
		this.shown = null;
		this.visibility.snap(0.0F);
	}

	@Override
	public float width() {
		return layout().width();
	}

	@Override
	public float height() {
		return layout().height();
	}

	@Override
	public boolean animating() {
		LivingEntity target = target();
		return target != this.shown && target != null
			|| (target == null) != (this.visibility.value() == 0.0F)
			|| !this.visibility.isSettled()
			|| !this.health.isSettled()
			|| !this.shielded.isSettled()
			|| !this.trail.isSettled();
	}

	@Override
	protected void view(View view, HudLook look) {
		LivingEntity target = target();
		if (target != null && target != this.shown) {
			boolean appearing = this.shown == null || this.visibility.value() == 0.0F;
			this.shown = target;
			if (appearing) {
				Vitals vitals = Vitals.of(target);
				this.health.snap(vitals.healthFraction());
				this.shielded.snap(vitals.shieldedFraction());
				this.trail.snap(vitals.healthFraction());
			}
		}
		float shownVisibility = this.visibility.update(target != null ? 1.0F : 0.0F);
		LivingEntity entity = this.shown;
		if (entity == null || shownVisibility == 0.0F) {
			if (shownVisibility == 0.0F) {
				this.shown = null;
			}
			return;
		}
		Vitals vitals = Vitals.of(entity);
		float shownHealth = this.health.update(vitals.healthFraction());
		Bar bar = new Bar(
			shownHealth,
			Math.max(this.shielded.update(vitals.shieldedFraction()), shownHealth),
			Math.max(this.trail.update(vitals.healthFraction()), shownHealth)
		);
		Layout layout = layout();
		view.column(() -> content(view, look, layout, entity, vitals, bar))
			.position(0.0F, 0.0F)
			.width(layout.width())
			.height(layout.height())
			.opacity(shownVisibility)
			.scale(Mth.lerp(shownVisibility, HIDDEN_SCALE, 1.0F));
	}

	private void content(View view, HudLook look, Layout layout, LivingEntity entity, Vitals vitals, Bar bar) {
		Element panel = view.box(() -> {
		}).position(0.0F, 0.0F).width(layout.width()).height(layout.height());
		if (this.background.get()) {
			look.panel(panel);
		}
		if (this.portrait.get() && !(entity instanceof AbstractClientPlayer)) {
			look.faintMark(view.box(() -> {
			}).position(PADDING, PADDING).width(layout.portrait()).height(layout.portrait()).cornerRadius(PORTRAIT_RADIUS));
		}
		nameRow(view, look, layout, entity);
		if (this.equipment.get()) {
			emptySlots(view, look, layout, entity);
		}
		healthRow(view, look, layout, vitals, bar);
	}

	private void nameRow(View view, HudLook look, Layout layout, LivingEntity entity) {
		String distanceLabel = distanceLabel(entity);
		float distanceWidth = distanceLabel == null ? 0.0F : SteadyText.width(distanceLabel, DETAIL_SIZE) + DISTANCE_GAP;
		float nameWidth = CONTENT_WIDTH - distanceWidth;
		view.row(() -> {
			view.box(() -> view.row(() -> look.text(view.text(name(entity)).textSize(NAME_SIZE).textWeight(FontWeight.MEDIUM).textNoWrap()))
					.position(0.0F, 0.0F)
					.width(nameWidth)
					.height(NAME_HEIGHT)
					.alignItems(Align.CENTER)
					.key("name:" + entity.getId())
					.transition(TransitionStyle.FADE))
				.width(nameWidth)
				.height(NAME_HEIGHT)
				.shrink(0.0F)
				.clipContent();
			if (distanceLabel != null) {
				view.spacer();
				look.mutedText(view.text(distanceLabel).textSize(DETAIL_SIZE).textNoWrap());
			}
		}).position(layout.contentLeft(), PADDING).width(CONTENT_WIDTH).height(NAME_HEIGHT).alignItems(Align.CENTER);
	}

	private static void emptySlots(View view, HudLook look, Layout layout, LivingEntity entity) {
		for (int index = 0; index < EQUIPMENT.size(); index++) {
			if (!entity.getItemBySlot(EQUIPMENT.get(index)).isEmpty()) {
				continue;
			}
			look.faintMark(view.box(() -> {
				})
					.position(layout.slotLeft(index) + SLOT_INSET, layout.equipmentTop() + SLOT_INSET)
					.width(ITEM - SLOT_INSET * 2.0F)
					.height(ITEM - SLOT_INSET * 2.0F)
					.cornerRadius(SLOT_RADIUS))
				.key("slot:" + index)
				.transition(TransitionStyle.FADE);
		}
	}

	private static void healthRow(View view, HudLook look, Layout layout, Vitals vitals, Bar bar) {
		float labelWidth = SteadyText.width(vitals.widestLabel(), DETAIL_SIZE) + HEART_GAP + HEART;
		float barWidth = layout.healthWidth() - labelWidth - LABEL_GAP;
		float left = layout.healthLeft();
		float top = layout.healthTop() + (HEALTH_HEIGHT - BAR_HEIGHT) / 2.0F;
		pill(view, left, top, barWidth, 1.0F, look::faintMark);
		pill(view, left, top, barWidth, bar.trail(), look::mutedMark);
		pill(view, left, top, barWidth, bar.shielded(), box -> box.background(view.paletteColor(ColorRole.WARNING)));
		pill(view, left, top, barWidth, bar.health(), look::mark);
		view.row(() -> {
				look.text(view.text(vitals.label()).textSize(DETAIL_SIZE).textWeight(FontWeight.MEDIUM).textNoWrap());
				view.icon("favorite").iconSize(HEART).iconFilled().tint(view.paletteColor(ColorRole.DANGER));
			})
			.position(left + barWidth + LABEL_GAP, layout.healthTop())
			.width(labelWidth)
			.height(HEALTH_HEIGHT)
			.gap(HEART_GAP)
			.alignItems(Align.CENTER)
			.justify(Justification.END);
	}

	private static void pill(View view, float left, float top, float width, float fraction, UnaryOperator<Element> paint) {
		if (fraction <= 0.0F) {
			return;
		}
		paint.apply(view.box(() -> {
		}).position(left, top).width(width * Math.min(fraction, 1.0F)).height(BAR_HEIGHT).cornerRadius(BAR_HEIGHT / 2.0F));
	}

	@Override
	protected void extract(HudCanvas canvas) {
		LivingEntity entity = this.shown;
		float shownVisibility = this.visibility.value();
		if (entity == null || shownVisibility == 0.0F) {
			return;
		}
		Layout layout = layout();
		Matrix3x2fStack pose = canvas.graphics().pose();
		pose.pushMatrix();
		try {
			pose.scale(Mth.lerp(shownVisibility, HIDDEN_SCALE, 1.0F));
			if (this.portrait.get()) {
				if (entity instanceof AbstractClientPlayer player) {
					int tint = entity.hurtTime > 0 ? HURT_TINT : UNTINTED;
					canvas.face(player.getSkin(), PADDING, PADDING, layout.portrait(), ARGB.multiplyAlpha(tint, shownVisibility));
				} else if (shownVisibility >= NATIVE_VISIBILITY) {
					canvas.entity(entity, PADDING, PADDING, layout.portrait(), layout.portrait());
				}
			}
			if (this.equipment.get() && shownVisibility >= NATIVE_VISIBILITY) {
				for (int index = 0; index < EQUIPMENT.size(); index++) {
					canvas.item(entity.getItemBySlot(EQUIPMENT.get(index)), layout.slotLeft(index), layout.equipmentTop(), ITEM);
				}
			}
		} finally {
			pose.popMatrix();
		}
	}

	private Layout layout() {
		return Layout.of(this.portrait.get(), this.equipment.get());
	}

	private @Nullable String distanceLabel(LivingEntity entity) {
		LocalPlayer player = Minecraft.getInstance().player;
		if (!this.distance.get() || player == null || entity == player) {
			return null;
		}
		return String.format(Locale.ROOT, "%.1f m", entity.distanceTo(player));
	}

	private static @Nullable LivingEntity target() {
		if (editing()) {
			return Minecraft.getInstance().player;
		}
		return RikkaClient.targets().target();
	}

	private static String name(LivingEntity entity) {
		return PrivacyHooks.text(Objects.requireNonNullElse(ChatFormatting.stripFormatting(entity.getDisplayName().getString()), ""));
	}

	private record Layout(float portrait, float contentLeft, float equipmentTop, float healthLeft, float healthTop, float width, float height) {
		static Layout of(boolean portrait, boolean equipment) {
			float header = NAME_HEIGHT + (equipment ? EQUIPMENT_GAP + ITEM : HEALTH_GAP + HEALTH_HEIGHT);
			float portraitSize = portrait ? header : 0.0F;
			float contentLeft = portrait ? PADDING + portraitSize + PORTRAIT_GAP : PADDING;
			float width = contentLeft + CONTENT_WIDTH + PADDING;
			if (equipment) {
				float healthTop = PADDING + header + SECTION_GAP;
				return new Layout(portraitSize, contentLeft, PADDING + NAME_HEIGHT + EQUIPMENT_GAP, PADDING, healthTop, width, healthTop + HEALTH_HEIGHT + PADDING);
			}
			return new Layout(portraitSize, contentLeft, 0.0F, contentLeft, PADDING + NAME_HEIGHT + HEALTH_GAP, width, PADDING + header + PADDING);
		}

		float slotLeft(int index) {
			return this.contentLeft + index * (ITEM + ITEM_GAP);
		}

		float healthWidth() {
			return this.width - PADDING - this.healthLeft;
		}
	}

	private record Bar(float health, float shielded, float trail) {
	}

	private record Vitals(float health, float absorption, float scale) {
		static Vitals of(LivingEntity entity) {
			float health = Math.max(entity.getHealth(), 0.0F);
			float absorption = Math.max(entity.getAbsorptionAmount(), 0.0F);
			return new Vitals(health, absorption, Math.max(Math.max(entity.getMaxHealth(), health + absorption), 1.0F));
		}

		float healthFraction() {
			return Mth.clamp(this.health / this.scale, 0.0F, 1.0F);
		}

		float shieldedFraction() {
			return Mth.clamp((this.health + this.absorption) / this.scale, 0.0F, 1.0F);
		}

		String label() {
			int tenths = Math.round((this.health + this.absorption) * 10.0F);
			return tenths % 10 == 0 ? Integer.toString(tenths / 10) : tenths / 10 + "." + tenths % 10;
		}

		String widestLabel() {
			return "0".repeat(Integer.toString((int) Math.ceil(this.scale)).length()) + ".0";
		}
	}
}
