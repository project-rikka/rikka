package sh.rikka.client.mixin.fidelity.world;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.mojang.authlib.minecraft.client.MinecraftClient;
import com.mojang.authlib.services.MinecraftServicesUserApiService;
import com.mojang.authlib.services.response.KeyPairResponse;
import java.net.URL;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.RikkaClient;
import sh.rikka.client.fidelity.world.KeyPairResponse1_19_0;
import sh.rikka.client.fidelity.world.LegacyKeySignatures;

@Mixin(value = MinecraftServicesUserApiService.class, remap = false)
abstract class MinecraftServicesUserApiServiceMixin {
	@WrapOperation(
		method = "getKeyPair",
		at = @At(value = "INVOKE", target = "Lcom/mojang/authlib/minecraft/client/MinecraftClient;post(Ljava/net/URL;Ljava/lang/Class;)Ljava/lang/Object;")
	)
	private Object rikka$fetchLegacyKeySignature(MinecraftClient client, URL url, Class<?> type, Operation<Object> original) {
		KeyPairResponse1_19_0 legacy = (KeyPairResponse1_19_0) original.call(client, url, KeyPairResponse1_19_0.class);
		if (legacy == null) {
			return null;
		}
		KeyPairResponse response = new KeyPairResponse(legacy.keyPair(), legacy.publicKeySignatureV2(), legacy.expiresAt(), legacy.refreshedAfter());
		if (legacy.publicKeySignature() != null && legacy.publicKeySignature().array().length != 0) {
			LegacyKeySignatures.remember(response, legacy.publicKeySignature().array());
		} else {
			RikkaClient.LOGGER.error("the profile certificate has no legacy signature, 1.19 servers that enforce secure profiles will reject chat");
		}
		return response;
	}
}
