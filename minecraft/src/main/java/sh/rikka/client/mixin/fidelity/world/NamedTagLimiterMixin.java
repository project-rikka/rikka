package sh.rikka.client.mixin.fidelity.world;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.nbt.limiter.TagLimiter;
import com.viaversion.viaversion.api.type.types.misc.NamedCompoundTagType;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;

@Mixin(value = NamedCompoundTagType.class, remap = false)
abstract class NamedTagLimiterMixin {
	@WrapOperation(
		method = "read(Lio/netty/buffer/ByteBuf;IZ)Lcom/viaversion/nbt/tag/CompoundTag;",
		at = @At(value = "INVOKE", target = "Lcom/viaversion/nbt/limiter/TagLimiter;create(II)Lcom/viaversion/nbt/limiter/TagLimiter;")
	)
	private static TagLimiter rikka$readAnySize(int maxBytes, int maxLevels, Operation<TagLimiter> original) {
		return original.call(Integer.MAX_VALUE, maxLevels);
	}
}
