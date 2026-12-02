package sh.rikka.client.mixin.fidelity.movement;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.network.FriendlyByteBuf;
import net.minecraft.network.protocol.game.ServerboundPlayerAbilitiesPacket;
import net.minecraft.world.entity.player.Abilities;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(ServerboundPlayerAbilitiesPacket.class)
abstract class ServerboundPlayerAbilitiesPacketMixin {
	@Unique
	private static final int INVULNERABLE = 1;
	@Unique
	private static final int MAY_FLY = 4;
	@Unique
	private static final int INSTABUILD = 8;

	@Unique
	private int rikka$legacyFlags;

	@Inject(method = "<init>(Lnet/minecraft/world/entity/player/Abilities;)V", at = @At("RETURN"))
	private void rikka$captureLegacyFlags(Abilities abilities, CallbackInfo callback) {
		this.rikka$legacyFlags = (abilities.invulnerable ? INVULNERABLE : 0) | (abilities.mayfly ? MAY_FLY : 0) | (abilities.instabuild ? INSTABUILD : 0);
	}

	@WrapOperation(method = "write", at = @At(value = "INVOKE", target = "Lnet/minecraft/network/FriendlyByteBuf;writeByte(I)Lnet/minecraft/network/FriendlyByteBuf;"))
	private FriendlyByteBuf rikka$writeLegacyFlags(FriendlyByteBuf output, int flags, Operation<FriendlyByteBuf> original) {
		return original.call(output, ServerVersion.atMost(ProtocolVersion.v1_15_2) ? flags | this.rikka$legacyFlags : flags);
	}
}
