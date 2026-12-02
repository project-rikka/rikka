package sh.rikka.client.mixin.fidelity.combat;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import net.minecraft.core.BlockPos;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.level.BlockGetter;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.state.BlockBehaviour;
import net.minecraft.world.level.block.state.BlockState;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.combat.LegacyMining;
import sh.rikka.client.fidelity.combat.LegacyTools;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(BlockBehaviour.BlockStateBase.class)
abstract class BlockStateBaseMixin {
	@Unique
	private static final float INSTANT_PROGRESS = 1.0F;

	@Shadow
	public abstract Block getBlock();

	@Shadow
	protected abstract BlockState asState();

	@ModifyReturnValue(method = "requiresCorrectToolForDrops", at = @At("RETURN"))
	private boolean rikka$legacyToolRequirement(boolean requires) {
		if (!ServerVersion.isTranslated()) {
			return requires;
		}
		return LegacyTools.applies() ? LegacyTools.requiresTool(this.asState()) : LegacyMining.requiresTool(this.getBlock(), requires);
	}

	@ModifyReturnValue(method = "getDestroySpeed", at = @At("RETURN"))
	private float rikka$legacyHardness(float hardness) {
		return ServerVersion.isTranslated() ? LegacyMining.hardness(this.getBlock(), hardness) : hardness;
	}

	@ModifyReturnValue(method = "getDestroyProgress", at = @At("RETURN"))
	private float rikka$swordsCutBambooInstantly(float progress, Player player, BlockGetter level, BlockPos pos) {
		return LegacyTools.applies() && LegacyTools.minesInstantly(player.getMainHandItem(), this.asState()) ? INSTANT_PROGRESS : progress;
	}
}
