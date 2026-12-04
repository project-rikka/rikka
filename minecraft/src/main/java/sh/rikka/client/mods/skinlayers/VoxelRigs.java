package sh.rikka.client.mods.skinlayers;

import java.util.EnumSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import net.minecraft.client.model.geom.ModelPart;
import net.minecraft.client.model.geom.builders.CubeDeformation;
import net.minecraft.client.model.geom.builders.LayerDefinition;
import net.minecraft.client.model.object.skull.SkullModel;
import net.minecraft.client.model.player.PlayerModel;
import net.minecraft.core.Direction;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.mods.skinlayers.VoxelShell.Geometry;

final class VoxelRigs {
	private static final String HEAD = "head";
	private static final List<String> BONES = List.of(HEAD, "body", "right_arm", "left_arm", "right_leg", "left_leg");
	private static final Set<Direction> ALL_FACES = Set.copyOf(EnumSet.allOf(Direction.class));

	private VoxelRigs() {
	}

	static VoxelPlayerModel player(SkinMask mask, boolean slim, ShellContext context, ShellSize size) {
		ModelPart vanilla = LayerDefinition.create(PlayerModel.createMesh(CubeDeformation.NONE, slim), SkinMask.SIZE, SkinMask.SIZE).bakeRoot();
		Map<String, ModelPart> bones = new LinkedHashMap<>();
		for (String boneName : BONES) {
			ModelPart template = vanilla.getChild(boneName);
			Map<String, ModelPart> overlays = new LinkedHashMap<>();
			for (SkinPart part : SkinPart.values()) {
				if (part.bone().equals(boneName)) {
					overlays.put(part.modelName(), overlay(part, template.getChild(part.modelName()), context.includes(part) ? mask : null, slim, size));
				}
			}
			bones.put(boneName, posed(new ModelPart(List.of(), overlays), template));
		}
		return new VoxelPlayerModel(new ModelPart(List.of(), bones), slim);
	}

	static SkullModel skull(SkinMask mask, ShellSize size) {
		ModelPart hat = new ModelPart(voxelCubes(SkinPart.HAT, mask, false, size), Map.of());
		ModelPart.Cube skin = new ModelPart.Cube(0, 0, -4.0F, -8.0F, -4.0F, 8.0F, 8.0F, 8.0F, 0.0F, 0.0F, 0.0F, false, SkinMask.SIZE, SkinMask.SIZE, ALL_FACES);
		ModelPart head = new ModelPart(List.of(skin), Map.of(SkinPart.HAT.modelName(), hat));
		return new SkullModel(new ModelPart(List.of(), Map.of(HEAD, head)));
	}

	private static ModelPart overlay(SkinPart part, ModelPart template, @Nullable SkinMask mask, boolean slim, ShellSize size) {
		return posed(new ModelPart(voxelCubes(part, mask, slim, size), Map.of()), template);
	}

	private static List<ModelPart.Cube> voxelCubes(SkinPart part, @Nullable SkinMask mask, boolean slim, ShellSize size) {
		if (mask == null) {
			return List.of();
		}
		Geometry geometry = VoxelShell.build(mask, part, slim, size.thickness(part));
		return geometry.quadCount() == 0 ? List.of() : List.of(new VoxelCube(part.box(slim), geometry));
	}

	private static ModelPart posed(ModelPart part, ModelPart template) {
		part.setInitialPose(template.getInitialPose());
		part.loadPose(template.getInitialPose());
		return part;
	}
}
