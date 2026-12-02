package sh.rikka.client.mixin.fidelity.combat;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.BlockPos;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.DyeItem;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.SignBlock;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.phys.BlockHitResult;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(SignBlock.class)
abstract class SignBlockMixin {
	@Inject(method = "useItemOn", at = @At("HEAD"), cancellable = true)
	private void rikka$legacySignUse(ItemStack stack, BlockState state, Level level, BlockPos pos, Player player, InteractionHand hand, BlockHitResult hit, CallbackInfoReturnable<InteractionResult> callback) {
		if (!level.isClientSide()) {
			return;
		}
		if (ServerVersion.atMost(ProtocolVersion.v1_14_4)) {
			callback.setReturnValue(InteractionResult.SUCCESS);
		} else if (ServerVersion.atMost(ProtocolVersion.v1_19_4)) {
			ItemStack held = player.getItemInHand(hand);
			boolean inkSac = (held.is(Items.GLOW_INK_SAC) || held.is(Items.INK_SAC)) && ServerVersion.newerThan(ProtocolVersion.v1_16_4);
			boolean applies = (held.getItem() instanceof DyeItem || inkSac) && player.mayBuild();
			callback.setReturnValue(applies ? InteractionResult.SUCCESS : InteractionResult.CONSUME);
		}
	}
}
