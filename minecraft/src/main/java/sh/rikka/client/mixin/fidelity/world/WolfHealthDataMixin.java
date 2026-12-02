package sh.rikka.client.mixin.fidelity.world;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.protocols.v1_14_4to1_15.rewriter.EntityPacketRewriter1_15;
import com.viaversion.viaversion.rewriter.entitydata.EntityDataFilter;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.world.WolfHealthTracker;

@Mixin(value = EntityPacketRewriter1_15.class, remap = false)
abstract class WolfHealthDataMixin {
	@WrapOperation(
		method = "registerRewrites",
		at = @At(value = "INVOKE", target = "Lcom/viaversion/viaversion/rewriter/entitydata/EntityDataFilter$Builder;removeIndex(I)V")
	)
	private void rikka$trackWolfHealth(EntityDataFilter.Builder filter, int index, Operation<Void> original) {
		filter.handler((event, data) -> {
			int dataIndex = event.index();
			if (dataIndex == index) {
				event.user().get(WolfHealthTracker.class).update(event.entityId(), data.value());
				event.cancel();
			} else if (dataIndex > index) {
				event.setIndex(dataIndex - 1);
			}
		});
	}
}
