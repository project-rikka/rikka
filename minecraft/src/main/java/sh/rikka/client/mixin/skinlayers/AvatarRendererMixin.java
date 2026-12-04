package sh.rikka.client.mixin.skinlayers;

import com.llamalad7.mixinextras.injector.wrapmethod.WrapMethod;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.mojang.blaze3d.vertex.PoseStack;
import net.minecraft.client.model.geom.ModelPart;
import net.minecraft.client.model.player.PlayerModel;
import net.minecraft.client.renderer.SubmitNodeCollector;
import net.minecraft.client.renderer.entity.EntityRendererProvider;
import net.minecraft.client.renderer.entity.RenderLayerParent;
import net.minecraft.client.renderer.entity.player.AvatarRenderer;
import net.minecraft.client.renderer.entity.state.AvatarRenderState;
import net.minecraft.resources.Identifier;
import net.minecraft.world.entity.Avatar;
import net.minecraft.world.entity.player.PlayerModelType;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.mods.skinlayers.SkinLayerHooks;
import sh.rikka.client.mods.skinlayers.VoxelSkinLayer;

@Mixin(AvatarRenderer.class)
abstract class AvatarRendererMixin {
	@Unique
	private boolean rikka$slim;

	@Inject(method = "<init>", at = @At("RETURN"))
	private void rikka$addVoxelLayer(EntityRendererProvider.Context context, boolean slimSteve, CallbackInfo callback) {
		this.rikka$slim = slimSteve;
		RenderLayerParent<AvatarRenderState, PlayerModel> parent = (AvatarRenderer<?>) (Object) this;
		((LivingEntityRendererInvoker) (Object) this).rikka$addLayer(new VoxelSkinLayer(parent));
	}

	@Inject(
		method = "extractRenderState(Lnet/minecraft/world/entity/Avatar;Lnet/minecraft/client/renderer/entity/state/AvatarRenderState;F)V",
		at = @At("TAIL")
	)
	private void rikka$planVoxelLayers(Avatar entity, AvatarRenderState state, float partialTicks, CallbackInfo callback) {
		SkinLayerHooks.avatarExtracted(state, state.skin.model() == PlayerModelType.SLIM);
	}

	@WrapMethod(method = "renderHand")
	private void rikka$voxelSleeve(
		PoseStack poseStack,
		SubmitNodeCollector collector,
		int lightCoords,
		Identifier skinTexture,
		ModelPart arm,
		boolean hasSleeve,
		Operation<Void> original
	) {
		PlayerModel model = ((AvatarRenderer<?>) (Object) this).getModel();
		SkinLayerHooks.firstPersonHand(
			model,
			this.rikka$slim,
			poseStack,
			collector,
			lightCoords,
			skinTexture,
			arm,
			hasSleeve,
			sleeve -> original.call(poseStack, collector, lightCoords, skinTexture, arm, sleeve)
		);
	}
}
