package sh.rikka.client.mods.skinlayers;

import net.minecraft.client.model.geom.ModelPart;
import net.minecraft.client.model.player.PlayerModel;
import net.minecraft.client.renderer.entity.state.AvatarRenderState;

final class VoxelPlayerModel extends PlayerModel {
	VoxelPlayerModel(ModelPart root, boolean slim) {
		super(root, slim);
	}

	@Override
	public void setupAnim(AvatarRenderState state) {
		super.setupAnim(state);
		int parts = ((VoxelAvatar) (Object) state).rikka$voxelParts();
		for (SkinPart part : SkinPart.values()) {
			part.on(this).visible = part.in(parts);
		}
	}
}
