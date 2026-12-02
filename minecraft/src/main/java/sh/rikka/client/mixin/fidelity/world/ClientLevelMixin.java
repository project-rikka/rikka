package sh.rikka.client.mixin.fidelity.world;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.util.List;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.multiplayer.prediction.BlockStatePredictionHandler;
import net.minecraft.util.Mth;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.level.entity.EntityTickList;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Mutable;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.fidelity.world.LoadedChunkTicking;
import sh.rikka.client.fidelity.world.NoBlockPrediction;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(ClientLevel.class)
abstract class ClientLevelMixin {
	private static final double BLOCKS_PER_CHUNK = 16.0;

	@Mutable
	@Shadow
	@Final
	private BlockStatePredictionHandler blockStatePredictionHandler;

	@Shadow
	@Final
	private EntityTickList tickingEntities;

	@Shadow
	protected abstract void tickPassenger(Entity vehicle, Entity entity);

	@Inject(method = "<init>", at = @At("RETURN"))
	private void rikka$dropBlockPrediction(CallbackInfo callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_18_2)) {
			this.blockStatePredictionHandler = new NoBlockPrediction();
		}
	}

	@Inject(method = "tickNonPassenger", at = @At("HEAD"), cancellable = true)
	private void rikka$tickOnlyInLoadedChunks(Entity entity, CallbackInfo callback) {
		LoadedChunkTicking ticking = (LoadedChunkTicking) entity;
		if (!ticking.rikka$isInLoadedChunkAndShouldTick() && !entity.isSpectator()) {
			entity.setOldPosAndRot();
			this.rikka$checkChunk(entity);
			if (ticking.rikka$isInLoadedChunkAndShouldTick()) {
				for (Entity passenger : entity.getPassengers()) {
					this.tickPassenger(entity, passenger);
				}
			}
			callback.cancel();
		}
	}

	@Inject(method = "tickPassenger", at = @At("HEAD"), cancellable = true)
	private void rikka$tickPassengersOnlyInLoadedChunks(Entity vehicle, Entity entity, CallbackInfo callback) {
		LoadedChunkTicking ticking = (LoadedChunkTicking) entity;
		if (!ticking.rikka$isInLoadedChunkAndShouldTick()) {
			if (entity.isRemoved() || entity.getVehicle() != vehicle) {
				entity.stopRiding();
			} else if (entity instanceof Player || this.tickingEntities.contains(entity)) {
				entity.setOldPosAndRot();
				this.rikka$checkChunk(entity);
				if (ticking.rikka$isInLoadedChunkAndShouldTick()) {
					for (Entity passenger : entity.getPassengers()) {
						this.tickPassenger(entity, passenger);
					}
				}
			}
			callback.cancel();
		}
	}

	@WrapOperation(method = "tickNonPassenger", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/Entity;getPassengers()Ljava/util/List;"))
	private List<Entity> rikka$passengersInLoadedChunks(Entity entity, Operation<List<Entity>> original) {
		this.rikka$checkChunk(entity);
		return ((LoadedChunkTicking) entity).rikka$isInLoadedChunkAndShouldTick() ? original.call(entity) : List.of();
	}

	@Unique
	private void rikka$checkChunk(Entity entity) {
		LoadedChunkTicking ticking = (LoadedChunkTicking) entity;
		int chunkX = Mth.floor(entity.getX() / BLOCKS_PER_CHUNK);
		int chunkZ = Mth.floor(entity.getZ() / BLOCKS_PER_CHUNK);
		boolean moved = entity.chunkPosition().x() != chunkX || entity.chunkPosition().z() != chunkZ;
		if ((!ticking.rikka$isInLoadedChunkAndShouldTick() || moved) && !((ClientLevel) (Object) this).getChunk(chunkX, chunkZ).isEmpty()) {
			ticking.rikka$setInLoadedChunkAndShouldTick(true);
		}
	}
}
