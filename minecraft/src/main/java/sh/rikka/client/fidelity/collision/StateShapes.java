package sh.rikka.client.fidelity.collision;

import net.minecraft.world.phys.shapes.VoxelShape;
import org.jspecify.annotations.Nullable;

record StateShapes(
	@Nullable VoxelShape outline,
	@Nullable VoxelShape collision,
	@Nullable VoxelShape visual,
	@Nullable VoxelShape support
) {
	static StateShapes outline(VoxelShape outline) {
		return new StateShapes(outline, null, null, null);
	}

	static StateShapes collision(VoxelShape collision) {
		return new StateShapes(null, collision, null, null);
	}

	static StateShapes of(VoxelShape outline, VoxelShape collision) {
		return new StateShapes(outline, collision, null, null);
	}

	static StateShapes visual(VoxelShape visual) {
		return new StateShapes(null, null, visual, null);
	}

	static StateShapes support(VoxelShape support) {
		return new StateShapes(null, null, null, support);
	}

	StateShapes merge(StateShapes other) {
		return new StateShapes(
			other.outline != null ? other.outline : this.outline,
			other.collision != null ? other.collision : this.collision,
			other.visual != null ? other.visual : this.visual,
			other.support != null ? other.support : this.support
		);
	}
}
