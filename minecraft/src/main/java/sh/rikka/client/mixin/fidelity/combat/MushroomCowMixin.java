package sh.rikka.client.mixin.fidelity.combat;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.util.Optional;
import net.minecraft.tags.BlockItemTags;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.animal.cow.AbstractCow;
import net.minecraft.world.entity.animal.cow.MushroomCow;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.component.SuspiciousStewEffects;
import net.minecraft.world.level.Level;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(MushroomCow.class)
abstract class MushroomCowMixin extends AbstractCow {
	private MushroomCowMixin(EntityType<? extends AbstractCow> type, Level level) {
		super(type, level);
	}

	@Shadow
	private Optional<SuspiciousStewEffects> getEffectsFromItemStack(ItemStack stack) {
		throw new AssertionError();
	}

	@WrapOperation(method = "mobInteract", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/animal/cow/MushroomCow;isBaby()Z", ordinal = 0))
	private boolean rikka$milkBabies(MushroomCow cow, Operation<Boolean> original) {
		return ServerVersion.newerThan(ProtocolVersion.v1_21_11) && original.call(cow);
	}

	@Inject(method = "mobInteract", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/animal/cow/MushroomCow;getEffectsFromItemStack(Lnet/minecraft/world/item/ItemStack;)Ljava/util/Optional;"), cancellable = true)
	private void rikka$feedOnlySmallFlowers(Player player, InteractionHand hand, CallbackInfoReturnable<InteractionResult> callback) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_21_2)) {
			return;
		}
		ItemStack held = player.getItemInHand(hand);
		if (!held.is(BlockItemTags.SMALL_FLOWERS.item())) {
			callback.setReturnValue(super.mobInteract(player, hand));
		} else if (this.getEffectsFromItemStack(held).isEmpty()) {
			callback.setReturnValue(InteractionResult.PASS);
		}
	}
}
