package sh.rikka.client.mixin.fidelity.items;

import com.llamalad7.mixinextras.injector.wrapmethod.WrapMethod;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import java.util.function.Consumer;
import net.minecraft.core.Holder;
import net.minecraft.network.chat.Component;
import net.minecraft.world.entity.ai.attributes.Attribute;
import net.minecraft.world.entity.ai.attributes.AttributeModifier;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.component.ItemAttributeModifiers;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Mixin;
import sh.rikka.client.fidelity.items.AttributeTooltips;

@Mixin(ItemAttributeModifiers.Display.Default.class)
abstract class ItemAttributeModifiersDisplayDefaultMixin {
	@WrapMethod(method = "apply")
	private void rikka$legacyAttackDamage(Consumer<Component> consumer, @Nullable Player player, Holder<Attribute> attribute, AttributeModifier modifier, Operation<Void> original) {
		if (!AttributeTooltips.adjusts()) {
			original.call(consumer, player, attribute, modifier);
			return;
		}
		original.call(consumer, AttributeTooltips.showsBase() ? player : null, attribute, AttributeTooltips.adjust(modifier));
	}
}
