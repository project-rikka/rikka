package sh.rikka.client.mixin.fidelity.combat;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import com.llamalad7.mixinextras.injector.v2.WrapWithCondition;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.core.Holder;
import net.minecraft.core.component.BlockTransformer;
import net.minecraft.core.component.DataComponents;
import net.minecraft.resources.ResourceKey;
import net.minecraft.sounds.SoundEvent;
import net.minecraft.sounds.SoundSource;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.item.component.BlockTransformers;
import net.minecraft.world.item.context.UseOnContext;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.CampfireBlock;
import net.minecraft.world.level.block.state.BlockState;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(BlockTransformer.class)
abstract class BlockTransformerMixin {
	@Inject(method = "transformBlock", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyTransforms(UseOnContext context, CallbackInfoReturnable<InteractionResult> callback) {
		if (rikka$is(context, BlockTransformers.SHOVEL) && ServerVersion.atMost(ProtocolVersion.v1_8)
			|| rikka$is(context, BlockTransformers.AXE) && ServerVersion.atMost(ProtocolVersion.v1_12_2)) {
			callback.setReturnValue(InteractionResult.PASS);
			return;
		}
		if (rikka$is(context, BlockTransformers.SHOVEL) && ServerVersion.atMost(ProtocolVersion.v26_2) && context.getClickedFace() != Direction.DOWN) {
			BlockState state = context.getLevel().getBlockState(context.getClickedPos());
			if (state.getBlock() instanceof CampfireBlock && state.getValue(CampfireBlock.LIT)) {
				CampfireBlock.douse(context.getPlayer(), context.getLevel(), context.getClickedPos(), state);
				callback.setReturnValue(InteractionResult.SUCCESS);
			}
		}
	}

	@ModifyExpressionValue(method = "transformBlock", at = @At(value = "INVOKE", target = "Lnet/minecraft/core/component/BlockTransformer;playerHasBlockingItemUseIntent(Lnet/minecraft/world/item/context/UseOnContext;)Z"))
	private boolean rikka$transformWhileHoldingShield(boolean blocking) {
		return blocking && !ServerVersion.atMost(ProtocolVersion.v1_20_5);
	}

	@ModifyReturnValue(method = "playerHasBlockingItemUseIntent", at = @At("RETURN"))
	private static boolean rikka$onlyAxesYieldToShields(boolean blocking, UseOnContext context) {
		return blocking && (!ServerVersion.atMost(ProtocolVersion.v26_2) || rikka$is(context, BlockTransformers.AXE));
	}

	@WrapWithCondition(method = "transformBlock", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/level/Level;playSound(Lnet/minecraft/world/entity/Entity;Lnet/minecraft/core/BlockPos;Lnet/minecraft/sounds/SoundEvent;Lnet/minecraft/sounds/SoundSource;FF)V"))
	private boolean rikka$transformSoundFromServer(Level level, @Nullable Entity except, BlockPos pos, SoundEvent sound, SoundSource source, float volume, float pitch) {
		return !ServerVersion.atMost(ProtocolVersion.v1_8);
	}

	@Unique
	private static boolean rikka$is(UseOnContext context, ResourceKey<BlockTransformer> transformer) {
		Holder<BlockTransformer> held = context.getItemInHand().get(DataComponents.BLOCK_TRANSFORMER);
		return held != null && held.is(transformer);
	}
}
