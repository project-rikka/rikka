package sh.rikka.client.mixin.fidelity.visual;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.mojang.authlib.GameProfile;
import com.mojang.authlib.services.ProfileResult;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.util.Optional;
import java.util.concurrent.CompletableFuture;
import net.minecraft.client.Minecraft;
import net.minecraft.client.resources.SkinManager;
import net.minecraft.util.Util;
import net.minecraft.world.entity.player.PlayerSkin;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(SkinManager.class)
abstract class SkinManagerMixin {
	private static final String TEXTURES = "textures";

	@WrapOperation(
		method = "createLookup",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/resources/SkinManager;get(Lcom/mojang/authlib/GameProfile;)Ljava/util/concurrent/CompletableFuture;")
	)
	private CompletableFuture<Optional<PlayerSkin>> rikka$fetchTextures(
		SkinManager manager, GameProfile profile, Operation<CompletableFuture<Optional<PlayerSkin>>> original
	) {
		if (!ServerVersion.between(ProtocolVersion.v1_13, ProtocolVersion.v1_20) || profile.properties().containsKey(TEXTURES)) {
			return original.call(manager, profile);
		}

		return CompletableFuture.supplyAsync(() -> {
			ProfileResult result = Minecraft.getInstance().services().sessionService().fetchProfile(profile.id(), true);
			return result == null ? profile : result.profile();
		}, Util.backgroundExecutor()).thenCompose(manager::get);
	}
}
