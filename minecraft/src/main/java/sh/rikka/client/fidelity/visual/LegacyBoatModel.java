package sh.rikka.client.fidelity.visual;

import net.minecraft.client.model.EntityModel;
import net.minecraft.client.model.geom.ModelLayerLocation;
import net.minecraft.client.model.geom.ModelPart;
import net.minecraft.client.model.geom.PartPose;
import net.minecraft.client.model.geom.builders.CubeListBuilder;
import net.minecraft.client.model.geom.builders.LayerDefinition;
import net.minecraft.client.model.geom.builders.MeshDefinition;
import net.minecraft.client.model.geom.builders.PartDefinition;
import net.minecraft.client.renderer.entity.state.BoatRenderState;
import net.minecraft.resources.Identifier;
import sh.rikka.client.RikkaClient;

public final class LegacyBoatModel extends EntityModel<BoatRenderState> {
	public static final ModelLayerLocation LAYER = new ModelLayerLocation(Identifier.fromNamespaceAndPath(RikkaClient.MOD_ID, "legacy_boat"), "main");

	private static final int TEXTURE_WIDTH = 64;
	private static final int TEXTURE_HEIGHT = 32;
	private static final float WIDTH = 24.0F;
	private static final float WALL_HEIGHT = 6.0F;
	private static final float BASE_WIDTH = 20.0F;
	private static final float PIVOT_Y = 4.0F;

	public LegacyBoatModel(ModelPart root) {
		super(root);
	}

	public static LayerDefinition createLayer() {
		MeshDefinition mesh = new MeshDefinition();
		PartDefinition root = mesh.getRoot();
		root.addOrReplaceChild(
			"bottom",
			CubeListBuilder.create().texOffs(0, 8).addBox(-WIDTH / 2, -BASE_WIDTH / 2 + 2, -3, WIDTH, BASE_WIDTH - 4, 4),
			PartPose.offsetAndRotation(0, PIVOT_Y, 0, (float) Math.PI / 2, 0, 0)
		);
		root.addOrReplaceChild("back", wall(), PartPose.offsetAndRotation(-WIDTH / 2 + 1, PIVOT_Y, 0, 0, (float) Math.PI * 1.5F, 0));
		root.addOrReplaceChild("front", wall(), PartPose.offsetAndRotation(WIDTH / 2 - 1, PIVOT_Y, 0, 0, (float) Math.PI / 2, 0));
		root.addOrReplaceChild("right", wall(), PartPose.offsetAndRotation(0, PIVOT_Y, -BASE_WIDTH / 2 + 1, 0, (float) Math.PI, 0));
		root.addOrReplaceChild("left", wall(), PartPose.offset(0, PIVOT_Y, BASE_WIDTH / 2 - 1));
		return LayerDefinition.create(mesh, TEXTURE_WIDTH, TEXTURE_HEIGHT);
	}

	private static CubeListBuilder wall() {
		return CubeListBuilder.create().texOffs(0, 0).addBox(-WIDTH / 2 + 2, -WALL_HEIGHT - 1, -1, WIDTH - 4, WALL_HEIGHT, 2);
	}

	@Override
	public void setupAnim(BoatRenderState state) {
	}
}
