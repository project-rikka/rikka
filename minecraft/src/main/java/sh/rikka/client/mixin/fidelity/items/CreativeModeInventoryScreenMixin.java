package sh.rikka.client.mixin.fidelity.items;

import net.minecraft.client.gui.screens.inventory.CreativeModeInventoryScreen;
import net.minecraft.world.item.CreativeModeTab;
import net.minecraft.world.item.CreativeModeTabs;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.ModifyVariable;

@Mixin(CreativeModeInventoryScreen.class)
abstract class CreativeModeInventoryScreenMixin {
	@ModifyVariable(method = "init", at = @At("STORE"), ordinal = 0)
	private CreativeModeTab rikka$keepSelectionInLayout(CreativeModeTab selected) {
		return CreativeModeTabs.allTabs().contains(selected) ? selected : CreativeModeTabs.getDefaultTab();
	}
}
