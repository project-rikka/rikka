package sh.rikka.client.mixin.skinlayers;

import net.minecraft.client.model.player.PlayerModel;
import net.minecraft.client.renderer.entity.state.AvatarRenderState;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import sh.rikka.client.mods.skinlayers.VoxelAvatar;

@Mixin(AvatarRenderState.class)
abstract class AvatarRenderStateMixin implements VoxelAvatar {
	@Unique
	private @Nullable PlayerModel rikka$voxelModel;

	@Unique
	private int rikka$voxelParts;

	@Override
	public @Nullable PlayerModel rikka$voxelModel() {
		return this.rikka$voxelModel;
	}

	@Override
	public int rikka$voxelParts() {
		return this.rikka$voxelParts;
	}

	@Override
	public void rikka$voxel(@Nullable PlayerModel model, int parts) {
		this.rikka$voxelModel = model;
		this.rikka$voxelParts = parts;
	}
}
