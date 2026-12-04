package sh.rikka.client.mixin.visual;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import net.minecraft.world.item.ItemStack;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.mods.visual.VisualHooks;

@Mixin(ItemStack.class)
abstract class ItemStackFoilMixin {
	@ModifyReturnValue(method = "hasFoil", at = @At("RETURN"))
	private boolean rikka$foil(boolean vanilla) {
		return VisualHooks.hasFoil((ItemStack) (Object) this, vanilla);
	}
}
