package sh.rikka.client.mods.visual;

import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.client.renderer.SubmitNodeCollector;
import net.minecraft.client.renderer.gizmos.DrawableGizmoPrimitives;
import net.minecraft.client.renderer.state.level.BlockOutlineRenderState;
import net.minecraft.client.renderer.state.level.LevelRenderState;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.world.phys.BlockHitResult;
import net.minecraft.world.phys.Vec3;
import net.minecraft.world.phys.shapes.VoxelShape;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.core.mod.Category;
import sh.rikka.client.core.mod.Mod;
import sh.rikka.client.core.setting.BoolSetting;
import sh.rikka.client.core.setting.ColorSetting;
import sh.rikka.client.core.setting.DoubleSetting;
import sh.rikka.client.core.setting.EnumSetting;

public final class BlockOverlayMod extends Mod {
	private static final double FACE_OFFSET = 0.002;
	private static final double HIT_PLANE_TOLERANCE = 1.0e-4;
	private static volatile @Nullable BlockOverlayMod active;

	private final BoolSetting outline = bool("outline", true);
	private final DoubleSetting lineWidth = number("line_width", 2.5, 1.0, 10.0).step(0.5).visibleWhen(this.outline::get);
	private final DoubleSetting outlineOpacity = number("outline_opacity", 1.0, 0.1, 1.0).step(0.05).visibleWhen(this.outline::get);
	private final EnumSetting<BlockFill> fill = choice("fill", BlockFill.BLOCK);
	private final DoubleSetting fillOpacity = number("fill_opacity", 0.25, 0.05, 1.0).step(0.05).visibleWhen(this::fills);
	private final EnumSetting<ColorSource> colorSource = choice("color_source", ColorSource.CUSTOM);
	private final ColorSetting outlineColor = color("outline_color", 0xFF5EA8FF)
		.opaque()
		.visibleWhen(() -> this.outline.get() && this.colorSource.is(ColorSource.CUSTOM));
	private final ColorSetting fillColor = color("fill_color", 0xFF5EA8FF)
		.opaque()
		.visibleWhen(() -> fills() && this.colorSource.is(ColorSource.CUSTOM));
	private final BoolSetting throughWalls = bool("through_walls", false);
	private final BoolSetting animated = bool("animated", true);
	private final OutlineGlide glide = new OutlineGlide();
	private @Nullable VoxelShape facedShape;
	private List<ShapeFaces.Face> faces = List.of();

	public BlockOverlayMod() {
		super("block_overlay", Category.VISUAL, "highlight_alt");
	}

	static @Nullable BlockOverlayMod active() {
		return active;
	}

	@Override
	protected void onEnable() {
		this.glide.lose();
		active = this;
	}

	@Override
	protected void onDisable() {
		active = null;
	}

	void submit(LevelRenderState levelState, SubmitNodeCollector collector) {
		BlockOutlineRenderState state = levelState.blockOutlineRenderState;
		if (state == null || state.shape().isEmpty() || !this.outline.get() && !fills()) {
			this.glide.lose();
			return;
		}
		DrawableGizmoPrimitives primitives = new DrawableGizmoPrimitives();
		Vec3 origin = Vec3.atLowerCornerOf(state.pos());
		OutlineGlide.Morph morph = this.glide.follow(state.shape().bounds().move(state.pos()), this.animated.get());
		ColorSource source = this.colorSource.get();
		if (fills()) {
			fill(primitives, state.shape(), state.pos(), origin, morph, source.argb(this.fillColor, this.fillOpacity.get()));
		}
		if (this.outline.get()) {
			outline(primitives, state.shape(), origin, morph, source.argb(this.outlineColor, this.outlineOpacity.get()));
		}
		primitives.submit(collector, levelState.cameraRenderState, this.throughWalls.get());
	}

	private boolean fills() {
		return !this.fill.is(BlockFill.NONE);
	}

	private void outline(DrawableGizmoPrimitives primitives, VoxelShape shape, Vec3 origin, OutlineGlide.Morph morph, int color) {
		float width = this.lineWidth.getFloat();
		shape.forAllEdges((x1, y1, z1, x2, y2, z2) -> primitives.addLine(
			morph.map(origin.add(x1, y1, z1)),
			morph.map(origin.add(x2, y2, z2)),
			color,
			width
		));
	}

	private void fill(DrawableGizmoPrimitives primitives, VoxelShape shape, BlockPos pos, Vec3 origin, OutlineGlide.Morph morph, int color) {
		if (shape != this.facedShape) {
			this.facedShape = shape;
			this.faces = ShapeFaces.of(shape);
		}
		List<ShapeFaces.Face> faces = this.faces;
		if (this.fill.is(BlockFill.FACE)) {
			faces = struck(faces, pos, origin);
		}
		for (ShapeFaces.Face face : faces) {
			Vec3[] corners = face.corners(origin, FACE_OFFSET);
			primitives.addQuad(morph.map(corners[0]), morph.map(corners[1]), morph.map(corners[2]), morph.map(corners[3]), color);
		}
	}

	private static List<ShapeFaces.Face> struck(List<ShapeFaces.Face> faces, BlockPos pos, Vec3 origin) {
		if (!(Minecraft.getInstance().hitResult instanceof BlockHitResult hit) || !hit.getBlockPos().equals(pos)) {
			return List.of();
		}
		Direction direction = hit.getDirection();
		double hitPlane = hit.getLocation().subtract(origin).get(direction.getAxis());
		List<ShapeFaces.Face> facing = faces.stream().filter(face -> face.direction() == direction).toList();
		List<ShapeFaces.Face> touched = facing.stream().filter(face -> Math.abs(face.plane() - hitPlane) < HIT_PLANE_TOLERANCE).toList();
		return touched.isEmpty() ? facing : touched;
	}
}
