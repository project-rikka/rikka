package sh.rikka.client.mixin.fidelity.world;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import it.unimi.dsi.fastutil.ints.Int2ObjectMap;
import java.util.Map;
import java.util.UUID;
import net.minecraft.world.level.entity.EntityAccess;
import net.minecraft.world.level.entity.EntityLookup;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(EntityLookup.class)
abstract class EntityLookupMixin<T extends EntityAccess> {
	@Shadow
	@Final
	private Int2ObjectMap<T> byId;

	@WrapOperation(method = "add", at = @At(value = "INVOKE", target = "Ljava/util/Map;containsKey(Ljava/lang/Object;)Z"))
	private boolean rikka$allowDuplicateUuid(Map<UUID, T> byUuid, Object uuid, Operation<Boolean> original) {
		return ServerVersion.newerThan(ProtocolVersion.v1_16_4) && original.call(byUuid, uuid);
	}

	@Inject(method = "count", at = @At("HEAD"), cancellable = true)
	private void rikka$countEntities(CallbackInfoReturnable<Integer> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_16_4)) {
			callback.setReturnValue(this.byId.size());
		}
	}
}
