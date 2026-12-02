package sh.rikka.client.mixin.fidelity.items;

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
}
