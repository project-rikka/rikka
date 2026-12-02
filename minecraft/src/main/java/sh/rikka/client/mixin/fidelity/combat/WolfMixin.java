package sh.rikka.client.mixin.fidelity.combat;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.component.DataComponents;
import net.minecraft.sounds.SoundEvents;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.TamableAnimal;
import net.minecraft.world.entity.animal.wolf.Wolf;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.food.FoodProperties;
import net.minecraft.world.item.DyeColor;
import net.minecraft.world.item.DyeItem;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import net.minecraft.world.item.enchantment.EnchantmentEffectComponents;
import net.minecraft.world.item.enchantment.EnchantmentHelper;
import net.minecraft.world.level.Level;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.fidelity.world.WolfHealthTracker;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(Wolf.class)
abstract class WolfMixin extends TamableAnimal {
	@Unique
	private static final float LEGACY_MAX_FED_HEALTH = 20.0F;

	private WolfMixin(EntityType<? extends TamableAnimal> type, Level level) {
		super(type, level);
	}

	@Shadow
	public abstract DyeColor getCollarColor();

	@Shadow
	private void setCollarColor(DyeColor color) {
		throw new AssertionError();
	}

	@Inject(method = "mobInteract", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyWolfInteraction(Player player, InteractionHand hand, CallbackInfoReturnable<InteractionResult> callback) {
		ItemStack stack = player.getItemInHand(hand);
		if (ServerVersion.atMost(ProtocolVersion.v1_14_4)) {
			callback.setReturnValue(this.rikka$interact1_14(player, hand, stack));
		} else if (ServerVersion.atMost(ProtocolVersion.v1_21_5) && this.isTame() && this.rikka$shearsArmor(player, stack)) {
			this.playSound(SoundEvents.ARMOR_UNEQUIP_WOLF);
			callback.setReturnValue(InteractionResult.SUCCESS);
		}
	}

	@Unique
	private InteractionResult rikka$interact1_14(Player player, InteractionHand hand, ItemStack stack) {
		boolean infinite = player.getAbilities().instabuild;
		if (this.isTame()) {
			FoodProperties food = stack.get(DataComponents.FOOD);
			if (food != null) {
				if (this.isFood(stack) && WolfHealthTracker.healthOf(this) < LEGACY_MAX_FED_HEALTH) {
					if (!infinite) {
						stack.shrink(1);
					}
					this.heal(food.nutrition());
					return InteractionResult.SUCCESS;
				}
			} else if (stack.getItem() instanceof DyeItem) {
				DyeColor color = stack.get(DataComponents.DYE);
				if (color != null && color != this.getCollarColor()) {
					this.setCollarColor(color);
					if (!infinite) {
						stack.shrink(1);
					}
					return InteractionResult.SUCCESS;
				}
			}
		} else if (stack.is(Items.BONE) && !((Wolf) (Object) this).isAngry()) {
			if (!infinite) {
				stack.shrink(1);
			}
			return InteractionResult.SUCCESS;
		}
		return super.mobInteract(player, hand);
	}

	@Unique
	private boolean rikka$shearsArmor(Player player, ItemStack stack) {
		return stack.is(Items.SHEARS)
			&& this.isOwnedBy(player)
			&& this.isWearingBodyArmor()
			&& (!EnchantmentHelper.has(this.getBodyArmorItem(), EnchantmentEffectComponents.PREVENT_ARMOR_CHANGE) || player.isCreative());
	}
}
