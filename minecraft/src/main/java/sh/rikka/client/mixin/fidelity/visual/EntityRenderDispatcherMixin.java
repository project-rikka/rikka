package sh.rikka.client.mixin.fidelity.visual;

import com.llamalad7.mixinextras.sugar.Local;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.renderer.entity.EntityRenderDispatcher;
import net.minecraft.client.renderer.entity.EntityRenderer;
import net.minecraft.client.renderer.entity.EntityRendererProvider;
import net.minecraft.client.renderer.entity.state.BoatRenderState;
import net.minecraft.client.renderer.entity.state.EntityRenderState;
import net.minecraft.server.packs.resources.ResourceManager;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.fidelity.visual.LegacyBoatRenderer;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(EntityRenderDispatcher.class)
abstract class EntityRenderDispatcherMixin {
	@Unique
	private @Nullable LegacyBoatRenderer rikka$boatRenderer;

	@Inject(method = "onResourceManagerReload", at = @At("TAIL"))
	private void rikka$createBoatRenderer(
		ResourceManager resourceManager, CallbackInfo callback, @Local(name = "context") EntityRendererProvider.Context context
	) {
		this.rikka$boatRenderer = new LegacyBoatRenderer(context);
	}

	@SuppressWarnings("unchecked")
	@Inject(
		method = "getRenderer(Lnet/minecraft/client/renderer/entity/state/EntityRenderState;)Lnet/minecraft/client/renderer/entity/EntityRenderer;",
		at = @At("HEAD"),
		cancellable = true
	)
	private <S extends EntityRenderState> void rikka$legacyBoat(S state, CallbackInfoReturnable<EntityRenderer<?, ? super S>> callback) {
		if (this.rikka$boatRenderer != null && state instanceof BoatRenderState && ServerVersion.atMost(ProtocolVersion.v1_8)) {
			callback.setReturnValue((EntityRenderer<?, ? super S>) this.rikka$boatRenderer);
		}
	}
}
