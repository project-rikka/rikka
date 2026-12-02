package sh.rikka.client.mixin.fidelity.movement;

import com.viaversion.viaversion.protocols.v1_8to1_9.packet.ServerboundPackets1_8;
import net.raphimc.vialegacy.protocol.release.r1_7_6_10tor1_8.Protocolr1_7_6_10Tor1_8;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.fidelity.movement.LegacyStance;

@Mixin(value = Protocolr1_7_6_10Tor1_8.class, remap = false)
abstract class Protocolr1_7_6_10Tor1_8Mixin {
	@Inject(method = "registerPackets", at = @At("TAIL"))
	private void rikka$legacyStance(CallbackInfo callback) {
		Protocolr1_7_6_10Tor1_8 protocol = (Protocolr1_7_6_10Tor1_8) (Object) this;
		protocol.appendServerbound(ServerboundPackets1_8.MOVE_PLAYER_POS, LegacyStance::rewrite);
		protocol.appendServerbound(ServerboundPackets1_8.MOVE_PLAYER_POS_ROT, LegacyStance::rewrite);
	}
}
