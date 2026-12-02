package sh.rikka.client.mixin.fidelity.world;

import com.mojang.authlib.services.response.KeyPairResponse;
import net.minecraft.client.multiplayer.AccountProfileKeyPairManager;
import net.minecraft.world.entity.player.ProfilePublicKey;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.fidelity.world.LegacyKeySignatures;

@Mixin(AccountProfileKeyPairManager.class)
abstract class AccountProfileKeyPairManagerMixin {
	@Inject(method = "parsePublicKey", at = @At("RETURN"))
	private static void rikka$carryLegacySignature(KeyPairResponse response, CallbackInfoReturnable<ProfilePublicKey.Data> callback) {
		LegacyKeySignatures.carry(response, callback.getReturnValue());
	}
}
