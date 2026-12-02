package sh.rikka.client.mixin.fidelity.combat;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.sounds.SoundEvent;
import net.minecraft.sounds.SoundEvents;
import net.minecraft.tags.TagKey;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.monster.Creeper;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import org.objectweb.asm.Opcodes;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(Creeper.class)
abstract class CreeperMixin {
	@ModifyExpressionValue(method = "mobInteract", at = @At(value = "FIELD", target = "Lnet/minecraft/sounds/SoundEvents;FIRECHARGE_USE:Lnet/minecraft/sounds/SoundEvent;", opcode = Opcodes.GETSTATIC))
	private SoundEvent rikka$igniteSound(SoundEvent sound) {
		return ServerVersion.atMost(ProtocolVersion.v1_19_1) ? SoundEvents.FLINTANDSTEEL_USE : sound;
	}

	@WrapOperation(method = "mobInteract", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/item/ItemStack;is(Lnet/minecraft/tags/TagKey;)Z"))
	private boolean rikka$onlyFlintIgnites(ItemStack stack, TagKey<Item> igniters, Operation<Boolean> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_19_1) ? stack.is(Items.FLINT_AND_STEEL) : original.call(stack, igniters);
	}

	@Inject(method = "mobInteract", at = @At(value = "FIELD", target = "Lnet/minecraft/world/InteractionResult;SUCCESS:Lnet/minecraft/world/InteractionResult$Success;", opcode = Opcodes.GETSTATIC), cancellable = true)
	private void rikka$swingWhenIgniting(Player player, InteractionHand hand, CallbackInfoReturnable<InteractionResult> callback) {
		Creeper creeper = (Creeper) (Object) this;
		if (creeper.level().isClientSide() && ServerVersion.atMost(ProtocolVersion.v1_14_4)) {
			player.swing(hand, player.getItemInHand(hand).getInteractAnimation(), false);
			callback.setReturnValue(InteractionResult.PASS);
		}
	}
}
