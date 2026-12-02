package sh.rikka.client.mixin.fidelity.visual;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.component.DataComponents;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.PotionItem;
import net.minecraft.world.item.alchemy.PotionContents;
import org.spongepowered.asm.mixin.Mixin;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(PotionItem.class)
abstract class PotionItemMixin extends Item {
	private PotionItemMixin(Properties properties) {
		super(properties);
	}

	@Override
	public boolean isFoil(ItemStack stack) {
		if (ServerVersion.atMost(ProtocolVersion.v1_19_3)) {
			return stack.getOrDefault(DataComponents.POTION_CONTENTS, PotionContents.EMPTY).hasEffects();
		}

		return super.isFoil(stack);
	}
}
