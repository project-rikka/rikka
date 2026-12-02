package sh.rikka.client.mixin.fidelity.movement;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.BlockPos;
import net.minecraft.util.Mth;
import net.minecraft.world.level.LevelReader;
import net.minecraft.world.phys.AABB;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(LevelReader.class)
interface LevelReaderMixin {
	@Inject(method = "containsAnyLiquid", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyLiquidSearch(AABB box, CallbackInfoReturnable<Boolean> callback) {
		if (ServerVersion.atLeast(ProtocolVersion.v26_3)) {
			return;
		}
		LevelReader level = (LevelReader) this;
		BlockPos.MutableBlockPos pos = new BlockPos.MutableBlockPos();
		for (int x = Mth.floor(box.minX); x < Mth.ceil(box.maxX); x++) {
			for (int y = Mth.floor(box.minY); y < Mth.ceil(box.maxY); y++) {
				for (int z = Mth.floor(box.minZ); z < Mth.ceil(box.maxZ); z++) {
					if (!level.getBlockState(pos.set(x, y, z)).getFluidState().isEmpty()) {
						callback.setReturnValue(true);
						return;
					}
				}
			}
		}
		callback.setReturnValue(false);
	}
}
