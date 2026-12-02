package sh.rikka.client.mixin.fidelity.items;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import net.minecraft.world.item.CreativeModeTab;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.items.LegacyCreativeTabs;

@Mixin(CreativeModeTab.class)
abstract class CreativeModeTabMixin {
	@ModifyReturnValue(method = "row", at = @At("RETURN"))
	private CreativeModeTab.Row rikka$legacyRow(CreativeModeTab.Row row) {
		LegacyCreativeTabs.Placement placement = LegacyCreativeTabs.placement((CreativeModeTab) (Object) this);
		return placement == null ? row : placement.row();
	}

	@ModifyReturnValue(method = "column", at = @At("RETURN"))
	private int rikka$legacyColumn(int column) {
		LegacyCreativeTabs.Placement placement = LegacyCreativeTabs.placement((CreativeModeTab) (Object) this);
		return placement == null ? column : placement.column();
	}

	@ModifyReturnValue(method = "isAlignedRight", at = @At("RETURN"))
	private boolean rikka$legacyAlignment(boolean aligned) {
		LegacyCreativeTabs.Placement placement = LegacyCreativeTabs.placement((CreativeModeTab) (Object) this);
		return placement == null ? aligned : placement.alignedRight();
	}
}
