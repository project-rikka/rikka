package sh.rikka.client.mods.visual;

import java.util.EnumMap;
import java.util.Map;
import net.minecraft.client.Camera;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.components.debug.DebugScreenEntries;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.renderer.culling.Frustum;
import net.minecraft.gizmos.GizmoProperties;
import net.minecraft.gizmos.GizmoStyle;
import net.minecraft.gizmos.Gizmos;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.boss.enderdragon.EnderDragon;
import net.minecraft.world.entity.boss.enderdragon.EnderDragonPart;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.Vec3;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.RikkaClient;
import sh.rikka.client.core.mod.Category;
import sh.rikka.client.core.mod.Mod;
import sh.rikka.client.core.setting.BoolSetting;
import sh.rikka.client.core.setting.ColorSetting;
import sh.rikka.client.core.setting.DoubleSetting;
import sh.rikka.client.core.setting.EnumSetting;
import sh.rikka.client.core.setting.IntSetting;

public final class HitboxesMod extends Mod {
	private static final float LOOK_VECTOR_LENGTH = 2.0F;
	private static final double CULL_MARGIN = 1.0;
	private static volatile @Nullable HitboxesMod active;

	private final EnumSetting<HitboxVisibility> visibility = choice("visibility", HitboxVisibility.ALWAYS);
	private final BoolSetting rangeLimit = bool("range_limit", false);
	private final IntSetting range = integer("range", 64, 4, 128).step(4).visibleWhen(this.rangeLimit::get);
	private final BoolSetting onlyCrosshair = bool("only_crosshair", false);
	private final BoolSetting throughWalls = bool("through_walls", false);
	private final BoolSetting invisible = bool("invisible", false);
	private final BoolSetting margin = bool("margin", false);
	private final DoubleSetting lineWidth = number("line_width", 2.0, 1.0, 6.0).step(0.5);
	private final Map<HitboxKind, KindStyle> styles = kindStyles();
	private final BoolSetting highlightTarget = bool("highlight_target", true);
	private final EnumSetting<ColorSource> targetSource = choice("target_source", ColorSource.ACCENT).visibleWhen(this.highlightTarget::get);
	private final ColorSetting targetColor = color("target_color", 0xFF5EA8FF)
		.opaque()
		.visibleWhen(() -> this.highlightTarget.get() && this.targetSource.is(ColorSource.CUSTOM));
	private final BoolSetting highlightHurt = bool("highlight_hurt", true);
	private final ColorSetting hurtColor = color("hurt_color", 0xFFFF3B3B).opaque().visibleWhen(this.highlightHurt::get);
	private final BoolSetting eyeLine = bool("eye_line", true);
	private final ColorSetting eyeColor = color("eye_color", 0xFFFF3B3B).opaque().visibleWhen(this.eyeLine::get);
	private final BoolSetting lookVector = bool("look_vector", false);
	private final ColorSetting lookColor = color("look_color", 0xFF3B6BFF).opaque().visibleWhen(this.lookVector::get);

	public HitboxesMod() {
		super("hitboxes", Category.VISUAL, "frame_inspect");
	}

	static @Nullable HitboxesMod active() {
		return active;
	}

	@Override
	protected void onEnable() {
		active = this;
	}

	@Override
	protected void onDisable() {
		active = null;
	}

	void emitGizmos(Camera camera) {
		Minecraft minecraft = Minecraft.getInstance();
		ClientLevel level = minecraft.level;
		if (level == null || !shown(minecraft)) {
			return;
		}
		Frustum frustum = camera.getCullFrustum();
		Vec3 cameraPosition = camera.position();
		Entity cameraEntity = minecraft.getCameraEntity();
		boolean firstPerson = minecraft.options.getCameraType().isFirstPerson();
		double rangeSquared = this.rangeLimit.get() ? Math.pow(this.range.get(), 2) : Double.POSITIVE_INFINITY;
		LivingEntity target = RikkaClient.targets().target();
		float width = this.lineWidth.getFloat();
		for (Entity entity : level.entitiesForRendering()) {
			HitboxKind kind = HitboxKind.of(entity);
			KindStyle style = this.styles.get(kind);
			if (!style.show().get() || entity.isInvisible() && !this.invisible.get() || entity == cameraEntity && firstPerson) {
				continue;
			}
			if (this.onlyCrosshair.get() && entity != minecraft.crosshairPickEntity) {
				continue;
			}
			float partialTick = minecraft.getDeltaTracker().getGameTimeDeltaPartialTick(!level.tickRateManager().isEntityFrozen(entity));
			Vec3 position = entity.getPosition(partialTick);
			AABB box = entity.getBoundingBox().move(position.subtract(entity.position()));
			if (this.margin.get()) {
				box = box.inflate(entity.getPickRadius());
			}
			if (box.getCenter().distanceToSqr(cameraPosition) > rangeSquared || !frustum.isVisible(box.inflate(CULL_MARGIN))) {
				continue;
			}
			int color = colorOf(entity, style, target);
			stroke(box, color, width);
			if (entity instanceof EnderDragon dragon) {
				for (EnderDragonPart part : dragon.getSubEntities()) {
					stroke(part.getBoundingBox().move(part.getPosition(partialTick).subtract(part.position())), color, width);
				}
			}
			if (this.eyeLine.get() && entity instanceof LivingEntity) {
				eyeLine(box, position.y + entity.getEyeHeight(), width);
			}
			if (this.lookVector.get()) {
				Vec3 eye = position.add(0.0, entity.getEyeHeight(), 0.0);
				onTop(Gizmos.arrow(eye, eye.add(entity.getViewVector(partialTick).scale(LOOK_VECTOR_LENGTH)), this.lookColor.argb(), width));
			}
		}
	}

	private boolean shown(Minecraft minecraft) {
		return this.visibility.is(HitboxVisibility.ALWAYS) || minecraft.debugEntries.isCurrentlyEnabled(DebugScreenEntries.ENTITY_HITBOXES);
	}

	private int colorOf(Entity entity, KindStyle style, @Nullable LivingEntity target) {
		if (this.highlightHurt.get() && entity instanceof LivingEntity living && living.hurtTime > 0) {
			return this.hurtColor.argb();
		}
		if (this.highlightTarget.get() && entity == target) {
			return this.targetSource.get().argb(this.targetColor, 1.0);
		}
		return style.color().argb();
	}

	private void stroke(AABB box, int color, float width) {
		onTop(Gizmos.cuboid(box, GizmoStyle.stroke(color, width)));
	}

	private void eyeLine(AABB box, double y, float width) {
		Vec3 southWest = new Vec3(box.minX, y, box.minZ);
		Vec3 southEast = new Vec3(box.maxX, y, box.minZ);
		Vec3 northEast = new Vec3(box.maxX, y, box.maxZ);
		Vec3 northWest = new Vec3(box.minX, y, box.maxZ);
		int color = this.eyeColor.argb();
		onTop(Gizmos.line(southWest, southEast, color, width));
		onTop(Gizmos.line(southEast, northEast, color, width));
		onTop(Gizmos.line(northEast, northWest, color, width));
		onTop(Gizmos.line(northWest, southWest, color, width));
	}

	private void onTop(GizmoProperties gizmo) {
		if (this.throughWalls.get()) {
			gizmo.setAlwaysOnTop();
		}
	}

	private Map<HitboxKind, KindStyle> kindStyles() {
		Map<HitboxKind, KindStyle> styles = new EnumMap<>(HitboxKind.class);
		for (HitboxKind kind : HitboxKind.values()) {
			styles.put(kind, new KindStyle(bool(kind.id() + "_show", true), color(kind.id() + "_color", kind.defaultColor())));
		}
		return styles;
	}

	private record KindStyle(BoolSetting show, ColorSetting color) {
	}
}
