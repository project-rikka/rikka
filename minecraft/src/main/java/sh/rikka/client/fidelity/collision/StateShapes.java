package sh.rikka.client.fidelity.collision;

import net.minecraft.world.phys.shapes.VoxelShape;
import org.jspecify.annotations.Nullable;

record StateShapes(
	@Nullable VoxelShape outline,
	@Nullable VoxelShape collision,
	@Nullable VoxelShape visual,
	@Nullable VoxelShape support,
	@Nullable VoxelShape selection,
	@Nullable ShapeAt outlineAt,
	@Nullable ShapeAt collisionAt
) {
	private static final StateShapes NONE = new StateShapes(null, null, null, null, null, null, null);

	static StateShapes outline(VoxelShape outline) {
		return NONE.withOutline(outline);
	}

	static StateShapes collision(VoxelShape collision) {
		return NONE.withCollision(collision);
	}

	static StateShapes of(VoxelShape outline, VoxelShape collision) {
		return NONE.withOutline(outline).withCollision(collision);
	}

	static StateShapes visual(VoxelShape visual) {
		return NONE.withVisual(visual);
	}

	static StateShapes support(VoxelShape support) {
		return NONE.withSupport(support);
	}

	static StateShapes outlineAt(ShapeAt outlineAt) {
		return NONE.withOutlineAt(outlineAt);
	}

	static StateShapes collisionAt(VoxelShape outline, ShapeAt collisionAt) {
		return NONE.withOutline(outline).withCollisionAt(collisionAt);
	}

	static StateShapes selection(VoxelShape selection) {
		return NONE.withSelection(selection);
	}

	StateShapes withOutline(VoxelShape outline) {
		return new StateShapes(outline, this.collision, this.visual, this.support, this.selection, this.outlineAt, this.collisionAt);
	}

	StateShapes withCollision(VoxelShape collision) {
		return new StateShapes(this.outline, collision, this.visual, this.support, this.selection, this.outlineAt, this.collisionAt);
	}

	StateShapes withVisual(VoxelShape visual) {
		return new StateShapes(this.outline, this.collision, visual, this.support, this.selection, this.outlineAt, this.collisionAt);
	}

	StateShapes withSupport(VoxelShape support) {
		return new StateShapes(this.outline, this.collision, this.visual, support, this.selection, this.outlineAt, this.collisionAt);
	}

	StateShapes withSelection(VoxelShape selection) {
		return new StateShapes(this.outline, this.collision, this.visual, this.support, selection, this.outlineAt, this.collisionAt);
	}

	StateShapes withOutlineAt(ShapeAt outlineAt) {
		return new StateShapes(this.outline, this.collision, this.visual, this.support, this.selection, outlineAt, this.collisionAt);
	}

	StateShapes withCollisionAt(ShapeAt collisionAt) {
		return new StateShapes(this.outline, this.collision, this.visual, this.support, this.selection, this.outlineAt, collisionAt);
	}

	StateShapes merge(StateShapes other) {
		return new StateShapes(
			other.outline != null ? other.outline : this.outline,
			other.collision != null ? other.collision : this.collision,
			other.visual != null ? other.visual : this.visual,
			other.support != null ? other.support : this.support,
			other.selection != null ? other.selection : this.selection,
			other.outlineAt != null ? other.outlineAt : this.outlineAt,
			other.collisionAt != null ? other.collisionAt : this.collisionAt
		);
	}
}
