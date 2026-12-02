package sh.rikka.client.mixin.fidelity.combat;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.ShulkerBoxBlock;
import net.minecraft.world.level.block.state.BlockBehaviour;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.combat.LegacyMining;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(BlockBehaviour.BlockStateBase.class)
abstract class BlockStateBaseMixin {
	@Shadow
	public abstract Block getBlock();

	@ModifyReturnValue(method = "requiresCorrectToolForDrops", at = @At("RETURN"))
	private boolean rikka$shulkerBoxesNeedPickaxes(boolean requires) {
		return requires || this.getBlock() instanceof ShulkerBoxBlock && ServerVersion.olderThan(ProtocolVersion.v1_14);
	}

	@ModifyReturnValue(method = "getDestroySpeed", at = @At("RETURN"))
	private float rikka$legacyHardness(float hardness) {
		return ServerVersion.isTranslated() ? LegacyMining.hardness(this.getBlock(), hardness) : hardness;
	}
}
