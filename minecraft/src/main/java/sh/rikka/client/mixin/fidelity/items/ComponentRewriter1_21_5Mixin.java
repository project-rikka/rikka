package sh.rikka.client.mixin.fidelity.items;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.nbt.tag.CompoundTag;
import com.viaversion.viaversion.protocols.v1_21_4to1_21_5.Protocol1_21_4To1_21_5;
import com.viaversion.viaversion.protocols.v1_21_4to1_21_5.rewriter.ComponentRewriter1_21_5;
import com.viaversion.viaversion.util.TagUtil;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.items.ViaItemTags;

@Mixin(value = ComponentRewriter1_21_5.class, remap = false)
abstract class ComponentRewriter1_21_5Mixin {
	@WrapOperation(method = "handleShowItem", at = @At(value = "INVOKE", target = "Lcom/viaversion/viaversion/util/TagUtil;removeNamespaced(Lcom/viaversion/nbt/tag/CompoundTag;Ljava/lang/String;)Z"))
	private boolean rikka$backupHiddenAdditionalTooltip(CompoundTag tag, String key, Operation<Boolean> original) {
		if (key.equals("hide_additional_tooltip")) {
			CompoundTag customData = TagUtil.getNamespacedCompoundTag(tag, "custom_data");
			if (customData == null) {
				customData = new CompoundTag();
				tag.put("custom_data", customData);
			}
			CompoundTag backup = new CompoundTag();
			backup.putBoolean(key, true);
			customData.put(ViaItemTags.name(Protocol1_21_4To1_21_5.class, "backup"), backup);
		}
		return original.call(tag, key);
	}
}
