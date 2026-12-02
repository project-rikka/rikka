package sh.rikka.client.mixin.fidelity.items;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import java.util.stream.Stream;
import net.minecraft.core.HolderLookup;
import net.minecraft.world.flag.FeatureFlagSet;
import net.minecraft.world.item.CreativeModeTab;
import net.minecraft.world.item.CreativeModeTabs;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.fidelity.items.ItemAvailability;
import sh.rikka.client.fidelity.items.LegacyCreativeTabs;

@Mixin(CreativeModeTabs.class)
abstract class CreativeModeTabsMixin {
	@Shadow
	private static CreativeModeTab.@Nullable ItemDisplayParameters CACHED_PARAMETERS;

	@Inject(method = "tryRebuildTabContents", at = @At("HEAD"))
	private static void rikka$rebuildForServerVersion(FeatureFlagSet features, boolean hasPermissions, HolderLookup.Provider lookup, CallbackInfoReturnable<Boolean> callback) {
		if (ItemAvailability.versionChanged()) {
			CACHED_PARAMETERS = null;
		}
	}

	@ModifyReturnValue(method = "streamAllTabs", at = @At("RETURN"))
	private static Stream<CreativeModeTab> rikka$legacyTabs(Stream<CreativeModeTab> vanilla) {
		return LegacyCreativeTabs.active() ? LegacyCreativeTabs.tabs(vanilla.toList()).stream() : vanilla;
	}

	@ModifyReturnValue(method = "getDefaultTab", at = @At("RETURN"))
	private static CreativeModeTab rikka$legacyDefaultTab(CreativeModeTab tab) {
		if (!LegacyCreativeTabs.active()) {
			return tab;
		}
		return CreativeModeTabs.allTabs().stream().filter(candidate -> candidate.getType() == CreativeModeTab.Type.CATEGORY).findFirst().orElse(tab);
	}
}
