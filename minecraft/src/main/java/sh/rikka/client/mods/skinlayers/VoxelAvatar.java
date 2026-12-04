package sh.rikka.client.mods.skinlayers;

import net.minecraft.client.model.player.PlayerModel;
import org.jspecify.annotations.Nullable;

public interface VoxelAvatar {
	@Nullable PlayerModel rikka$voxelModel();

	int rikka$voxelParts();

	void rikka$voxel(@Nullable PlayerModel model, int parts);
}
