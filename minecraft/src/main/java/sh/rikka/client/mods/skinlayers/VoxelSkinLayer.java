package sh.rikka.client.mods.skinlayers;

import com.mojang.blaze3d.vertex.PoseStack;
import net.minecraft.client.model.player.PlayerModel;
import net.minecraft.client.renderer.SubmitNodeCollector;
import net.minecraft.client.renderer.entity.LivingEntityRenderer;
import net.minecraft.client.renderer.entity.RenderLayerParent;
import net.minecraft.client.renderer.entity.layers.RenderLayer;
import net.minecraft.client.renderer.entity.state.AvatarRenderState;

public final class VoxelSkinLayer extends RenderLayer<AvatarRenderState, PlayerModel> {
	private static final float NO_WHITE_OVERLAY = 0.0F;

	public VoxelSkinLayer(RenderLayerParent<AvatarRenderState, PlayerModel> renderer) {
		super(renderer);
	}

	@Override
	public void submit(PoseStack poseStack, SubmitNodeCollector collector, int lightCoords, AvatarRenderState state, float yRot, float xRot) {
		VoxelAvatar avatar = (VoxelAvatar) (Object) state;
		PlayerModel model = avatar.rikka$voxelModel();
		if (model == null || avatar.rikka$voxelParts() == 0) {
			return;
		}
		collector.submitModel(
			model, state, poseStack, state.skin.body().texturePath(), lightCoords, LivingEntityRenderer.getOverlayCoords(state, NO_WHITE_OVERLAY), state.outlineColor
		);
	}
}
