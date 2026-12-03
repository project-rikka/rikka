package sh.rikka.client.mixin.skinlayers;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.llamalad7.mixinextras.sugar.Local;
import com.mojang.blaze3d.vertex.PoseStack;
import net.minecraft.client.model.object.skull.SkullModelBase;
import net.minecraft.client.renderer.PlayerSkinRenderCache;
import net.minecraft.client.renderer.SubmitNodeCollector;
import net.minecraft.client.renderer.entity.layers.CustomHeadLayer;
import net.minecraft.client.renderer.entity.state.LivingEntityRenderState;
import net.minecraft.client.renderer.feature.ModelFeatureRenderer;
import net.minecraft.client.renderer.rendertype.RenderType;
import net.minecraft.client.resources.DefaultPlayerSkin;
import net.minecraft.resources.Identifier;
import net.minecraft.world.item.component.ResolvableProfile;
import net.minecraft.world.level.block.SkullBlock;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.mods.skinlayers.SkinLayerHooks;
import sh.rikka.client.mods.skinlayers.SkullKind;

@Mixin(CustomHeadLayer.class)
abstract class CustomHeadLayerMixin {
	@Shadow
	@Final
	private PlayerSkinRenderCache playerSkinRenderCache;

	@WrapOperation(
		method = "submit(Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/SubmitNodeCollector;ILnet/minecraft/client/renderer/entity/state/LivingEntityRenderState;FF)V",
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
		@Local(argsOnly = true) LivingEntityRenderState state
	) {
		Identifier texture = null;
		if (state.wornHeadType == SkullBlock.Types.PLAYER && SkinLayerHooks.isActive()) {
			ResolvableProfile profile = state.wornHeadProfile;
			texture = profile != null ? this.playerSkinRenderCache.getOrDefault(profile).playerSkin().body().texturePath() : DefaultPlayerSkin.getDefaultTexture();
		}
		SkinLayerHooks.skull(
			SkullKind.WORN,
			texture,
			0.0,
			model,
			shown -> original.call(animationValue, poseStack, collector, lightCoords, shown, renderType, outlineColor, breakProgress)
		);
	}
}
