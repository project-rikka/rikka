package sh.rikka.client.mixin.fidelity.combat;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.tags.BlockTags;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.item.LeadItem;
import net.minecraft.world.item.context.UseOnContext;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(LeadItem.class)
abstract class LeadItemMixin {
	@ModifyReturnValue(method = "useOn", at = @At("RETURN"))
	private InteractionResult rikka$swingAtFences(InteractionResult result, UseOnContext context) {
		if (ServerVersion.atMost(ProtocolVersion.v1_21) && context.getLevel().getBlockState(context.getClickedPos()).is(BlockTags.FENCES)) {
			return InteractionResult.SUCCESS;
		}
		return result;
	}
}
