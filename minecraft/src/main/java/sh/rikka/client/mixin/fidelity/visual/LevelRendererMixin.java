package sh.rikka.client.mixin.fidelity.visual;

import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import net.minecraft.client.renderer.LevelRenderer;
import net.minecraft.core.BlockPos;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.phys.Vec3;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.visual.LegacyBlockOffset;

@Mixin(LevelRenderer.class)
abstract class LevelRendererMixin {
	@WrapOperation(
		method = "submitBlockDestroyAnimation",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/world/level/block/state/BlockState;getOffset(Lnet/minecraft/core/BlockPos;)Lnet/minecraft/world/phys/Vec3;")
	)
	private Vec3 rikka$legacyOffset(BlockState state, BlockPos pos, Operation<Vec3> original) {
		return LegacyBlockOffset.replacesRenderOffset() ? LegacyBlockOffset.render(state, pos) : original.call(state, pos);
	}
}
