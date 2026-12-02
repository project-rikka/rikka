package sh.rikka.client.mixin.fidelity.combat;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.BlockPos;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.CrossCollisionBlock;
import net.minecraft.world.level.block.FenceBlock;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.phys.BlockHitResult;
import org.spongepowered.asm.mixin.Mixin;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(FenceBlock.class)
abstract class FenceBlockMixin extends CrossCollisionBlock {
	private FenceBlockMixin(float postWidth, float postHeight, float wallWidth, float wallHeight, float collisionHeight, Properties properties) {
		super(postWidth, postHeight, wallWidth, wallHeight, collisionHeight, properties);
	}

	@Override
	protected InteractionResult useItemOn(ItemStack stack, BlockState state, Level level, BlockPos pos, Player player, InteractionHand hand, BlockHitResult hit) {
		if (!level.isClientSide() || !ServerVersion.atMost(ProtocolVersion.v1_21)) {
			return super.useItemOn(stack, state, level, pos, player, hand, hit);
		}
		if (ServerVersion.atMost(ProtocolVersion.v1_10)) {
			return InteractionResult.SUCCESS;
		}
		boolean bindsLeash = stack.is(Items.LEAD) || stack.isEmpty() && ServerVersion.atMost(ProtocolVersion.v1_14_4);
		return bindsLeash ? InteractionResult.SUCCESS : InteractionResult.PASS;
	}
}
