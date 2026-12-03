package sh.rikka.client.mixin.skinlayers;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.llamalad7.mixinextras.sugar.Local;
import com.mojang.blaze3d.vertex.PoseStack;
import net.minecraft.client.model.object.skull.SkullModelBase;
import net.minecraft.client.renderer.PlayerSkinRenderCache;
import net.minecraft.client.renderer.SubmitNodeCollector;
import net.minecraft.client.renderer.blockentity.SkullBlockRenderer;
import net.minecraft.client.renderer.blockentity.state.SkullBlockRenderState;
import net.minecraft.client.renderer.feature.ModelFeatureRenderer;
import net.minecraft.client.renderer.rendertype.RenderType;
import net.minecraft.client.renderer.state.level.CameraRenderState;
import net.minecraft.client.resources.DefaultPlayerSkin;
import net.minecraft.resources.Identifier;
import net.minecraft.world.item.component.ResolvableProfile;
import net.minecraft.world.level.block.SkullBlock;
import net.minecraft.world.level.block.entity.SkullBlockEntity;
import net.minecraft.world.phys.Vec3;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.mods.skinlayers.SkinLayerHooks;
import sh.rikka.client.mods.skinlayers.SkullKind;
import sh.rikka.client.mods.skinlayers.SkullTexture;

@Mixin(SkullBlockRenderer.class)
abstract class SkullBlockRendererMixin {
	@Unique
	private static final double CENTER = 0.5;

	@Shadow
	@Final
	private PlayerSkinRenderCache playerSkinRenderCache;

	@Inject(
		method = "extractRenderState(Lnet/minecraft/world/level/block/entity/SkullBlockEntity;Lnet/minecraft/client/renderer/blockentity/state/SkullBlockRenderState;FLnet/minecraft/world/phys/Vec3;Lnet/minecraft/client/renderer/feature/ModelFeatureRenderer$CrumblingOverlay;)V",
		at = @At("TAIL")
	)
	private void rikka$rememberSkin(
		SkullBlockEntity blockEntity,
		SkullBlockRenderState state,
		float partialTicks,
		Vec3 cameraPosition,
		ModelFeatureRenderer.@Nullable CrumblingOverlay breakProgress,
		CallbackInfo callback
	) {
		Identifier texture = null;
		if (state.skullType == SkullBlock.Types.PLAYER && SkinLayerHooks.isActive()) {
			ResolvableProfile profile = blockEntity.getOwnerProfile();
			texture = profile != null ? this.playerSkinRenderCache.getOrDefault(profile).playerSkin().body().texturePath() : DefaultPlayerSkin.getDefaultTexture();
		}
		((SkullTexture) (Object) state).rikka$skullTexture(texture);
	}

	@WrapOperation(
		method = "submit(Lnet/minecraft/client/renderer/blockentity/state/SkullBlockRenderState;Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/SubmitNodeCollector;Lnet/minecraft/client/renderer/state/level/CameraRenderState;)V",
		at = @At(
			value = "INVOKE",
			target = "Lnet/minecraft/client/renderer/blockentity/SkullBlockRenderer;submitSkull(FLcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/SubmitNodeCollector;ILnet/minecraft/client/model/object/skull/SkullModelBase;Lnet/minecraft/client/renderer/rendertype/RenderType;ILnet/minecraft/client/renderer/feature/ModelFeatureRenderer$CrumblingOverlay;)V"
		)
	)
	private void rikka$voxelSkull(
		float animationValue,
		PoseStack poseStack,
		SubmitNodeCollector collector,
		int lightCoords,
		SkullModelBase model,
		RenderType renderType,
		int outlineColor,
		ModelFeatureRenderer.@Nullable CrumblingOverlay breakProgress,
		Operation<Void> original,
		@Local(argsOnly = true) SkullBlockRenderState state,
		@Local(argsOnly = true) CameraRenderState camera
	) {
		double dx = state.blockPos.getX() + CENTER - camera.pos.x;
		double dy = state.blockPos.getY() + CENTER - camera.pos.y;
		double dz = state.blockPos.getZ() + CENTER - camera.pos.z;
		SkinLayerHooks.skull(
			SkullKind.BLOCK,
			((SkullTexture) (Object) state).rikka$skullTexture(),
			dx * dx + dy * dy + dz * dz,
			model,
			shown -> original.call(animationValue, poseStack, collector, lightCoords, shown, renderType, outlineColor, breakProgress)
		);
	}
}
