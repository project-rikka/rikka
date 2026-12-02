package sh.rikka.client.mixin.fidelity.world;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.Minecraft;
import net.minecraft.network.PacketProcessor;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.fidelity.world.ScreenInputQueue;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(Minecraft.class)
abstract class MinecraftMixin {
	@Shadow
	@Final
	private PacketProcessor packetProcessor;

	@Inject(method = "tick", at = @At("HEAD"))
	private void rikka$processPacketsPerTick(CallbackInfo callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_7_6)) {
			this.packetProcessor.processQueuedPackets();
		}
	}

	@WrapOperation(method = "runTick", at = @At(value = "INVOKE", target = "Lnet/minecraft/network/PacketProcessor;processQueuedPackets()V"))
	private void rikka$processPacketsPerFrame(PacketProcessor processor, Operation<Void> original) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_7_6)) {
			original.call(processor);
		}
	}

	@Inject(method = "tick", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/Gui;tick()V", ordinal = 0))
	private void rikka$processScreenInput(CallbackInfo callback) {
		ScreenInputQueue.drain();
	}
}
