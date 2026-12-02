package sh.rikka.client.mixin.fidelity.visual;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import net.minecraft.core.BlockPos;
import net.minecraft.world.level.block.state.BlockBehaviour;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.phys.Vec3;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.visual.LegacyBlockOffset;

@Mixin(BlockBehaviour.BlockStateBase.class)
abstract class BlockStateBaseMixin implements LegacyBlockOffset.RenderOffset {
	@Shadow
	@Final
	private BlockBehaviour.@Nullable OffsetFunction offsetFunction;

	@Shadow
	protected abstract BlockState asState();

	@ModifyReturnValue(method = "getOffset", at = @At("RETURN"))
	private Vec3 rikka$legacyShapeOffset(Vec3 vanilla) {
		return LegacyBlockOffset.hasShapeOffset() ? vanilla : Vec3.ZERO;
	}

	@Override
	public Vec3 rikka$renderOffset(BlockPos pos) {
		BlockBehaviour.OffsetFunction function = this.offsetFunction;
		return function == null ? Vec3.ZERO : function.evaluate(this.asState(), pos);
	}
}
