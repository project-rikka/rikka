package sh.rikka.client.mods.skinlayers;

import com.mojang.blaze3d.vertex.PoseStack;
import net.minecraft.client.model.geom.ModelPart;
import net.minecraft.client.model.object.skull.SkullModel;
import net.minecraft.client.model.object.skull.SkullModelBase;
import net.minecraft.client.model.player.PlayerModel;
import net.minecraft.client.renderer.PlayerSkinRenderCache;
import net.minecraft.client.renderer.SubmitNodeCollector;
import net.minecraft.client.renderer.entity.state.AvatarRenderState;
import net.minecraft.client.renderer.rendertype.RenderTypes;
import net.minecraft.client.renderer.texture.OverlayTexture;
import net.minecraft.client.resources.DefaultPlayerSkin;
import net.minecraft.resources.Identifier;
import net.minecraft.world.item.component.ResolvableProfile;
import org.jspecify.annotations.Nullable;

public final class SkinLayerHooks {
	private SkinLayerHooks() {
	}

	@FunctionalInterface
	public interface HandRender {
		void render(boolean hasSleeve);
	}

	@FunctionalInterface
	public interface SkullSubmit {
		void submit(SkullModelBase model);
	}

	public static @Nullable Identifier playerSkullTexture(
		boolean playerHead,
		PlayerSkinRenderCache skins,
		@Nullable ResolvableProfile profile
	) {
		if (!playerHead || !isActive()) {
			return null;
		}
		return profile != null ? skins.getOrDefault(profile).playerSkin().body().texturePath() : DefaultPlayerSkin.getDefaultTexture();
	}

	public static void avatarExtracted(AvatarRenderState state, boolean slim) {
		SkinLayersMod mod = SkinLayersMod.active();
		PlayerModel model = null;
		int parts = 0;
		if (mod != null) {
			parts = mod.avatarParts(state);
			if (parts != 0) {
				model = mod.skins().player(state.skin.body().texturePath(), slim, ShellContext.BODY, mod.size(ShellContext.BODY));
				if (model == null) {
					parts = 0;
				}
			}
		}
		((VoxelAvatar) (Object) state).rikka$voxel(model, parts);
	}

	public static void avatarAnimated(PlayerModel model, AvatarRenderState state) {
		if (model instanceof VoxelPlayerModel) {
			return;
		}
		int parts = ((VoxelAvatar) (Object) state).rikka$voxelParts();
		if (parts == 0) {
			return;
		}
		for (SkinPart part : SkinPart.values()) {
			if (part.in(parts)) {
				part.on(model).visible = false;
			}
		}
	}

	public static void firstPersonHand(
		PlayerModel model,
		boolean slim,
		PoseStack poseStack,
		SubmitNodeCollector collector,
		int lightCoords,
		Identifier texture,
		ModelPart arm,
		boolean hasSleeve,
		HandRender render
	) {
		SkinLayersMod mod = SkinLayersMod.active();
		boolean right = arm == model.rightArm;
		SkinPart sleeve = right ? SkinPart.RIGHT_SLEEVE : SkinPart.LEFT_SLEEVE;
		if (mod == null || !hasSleeve || !mod.isFirstPersonEnabled() || !mod.isEnabled(sleeve)) {
			render.render(hasSleeve);
			return;
		}
		VoxelPlayerModel voxel = mod.skins().player(texture, slim, ShellContext.FIRST_PERSON, mod.size(ShellContext.FIRST_PERSON));
		if (voxel == null) {
			render.render(hasSleeve);
			return;
		}
		render.render(false);
		ModelPart voxelArm = right ? voxel.rightArm : voxel.leftArm;
		voxelArm.loadPose(arm.storePose());
		collector.submitModelPart(voxelArm, poseStack, RenderTypes.entityTranslucent(texture), lightCoords, OverlayTexture.NO_OVERLAY, null);
	}

	public static boolean isActive() {
		return SkinLayersMod.active() != null;
	}

	public static void skull(SkullKind kind, @Nullable Identifier texture, double distanceSquared, SkullModelBase model, SkullSubmit submit) {
		SkinLayersMod mod = SkinLayersMod.active();
		if (mod == null || texture == null || !(model instanceof SkullModel) || !mod.isSkullEnabled(kind) || distanceSquared > mod.renderDistanceSquared()) {
			submit.submit(model);
			return;
		}
		SkullModel voxel = mod.skins().skull(texture, mod.size(ShellContext.SKULL));
		submit.submit(voxel == null ? model : voxel);
	}
}
