package sh.rikka.client.mods.skinlayers;

import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.blaze3d.vertex.VertexConsumer;
import java.util.Set;
import net.minecraft.client.model.geom.ModelPart;
import org.joml.Matrix4f;
import org.joml.Vector3f;
import org.joml.Vector3fc;
import sh.rikka.client.mods.skinlayers.SkinPart.Box;
import sh.rikka.client.mods.skinlayers.VoxelShell.Geometry;
import sh.rikka.client.render.entity.CubeMesh;
import sh.rikka.client.render.entity.CubeMeshHolder;
import sh.rikka.client.render.skin.StreamedCube;

final class VoxelCube extends ModelPart.Cube implements CubeMeshHolder, StreamedCube {
	private static final int VERTICES_PER_QUAD = 4;
	private static final Vector3fc[] NORMALS = {
		new Vector3f(1.0F, 0.0F, 0.0F),
		new Vector3f(-1.0F, 0.0F, 0.0F),
		new Vector3f(0.0F, 1.0F, 0.0F),
		new Vector3f(0.0F, -1.0F, 0.0F),
		new Vector3f(0.0F, 0.0F, 1.0F),
		new Vector3f(0.0F, 0.0F, -1.0F)
	};

	private final Geometry geometry;
	private final CubeMesh mesh;

	VoxelCube(Box box, Geometry geometry) {
		super(0, 0, box.x(), box.y(), box.z(), box.width(), box.height(), box.depth(), 0.0F, 0.0F, 0.0F, false, SkinMask.SIZE, SkinMask.SIZE, Set.of());
		this.geometry = geometry;
		this.mesh = CubeMesh.ofQuads(geometry.positions(), geometry.u(), geometry.v(), geometry.directions());
	}

	@Override
	public CubeMesh rikka$mesh() {
		return this.mesh;
	}

	@Override
	public void compile(PoseStack.Pose pose, VertexConsumer builder, int lightCoords, int overlayCoords, int color) {
		Matrix4f matrix = pose.pose();
		Vector3f position = new Vector3f();
		Vector3f normal = new Vector3f();
		float[] positions = this.geometry.positions();
		int[] directions = this.geometry.directions();
		for (int quad = 0; quad < directions.length; quad++) {
			pose.transformNormal(NORMALS[directions[quad]], normal);
			for (int corner = 0; corner < VERTICES_PER_QUAD; corner++) {
				int vertex = quad * VERTICES_PER_QUAD + corner;
				matrix.transformPosition(positions[vertex * 3], positions[vertex * 3 + 1], positions[vertex * 3 + 2], position);
				builder.addVertex(
					position.x(), position.y(), position.z(), color, this.geometry.u()[vertex], this.geometry.v()[vertex], overlayCoords, lightCoords, normal.x(), normal.y(), normal.z()
				);
			}
		}
	}
}
