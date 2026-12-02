package sh.rikka.client.mixin.fidelity.visual;

import java.util.HashMap;
import java.util.Map;
import net.minecraft.client.gui.components.debug.DebugScreenEntries;
import net.minecraft.client.gui.components.debug.DebugScreenEntry;
import net.minecraft.client.gui.components.debug.DebugScreenEntryStatus;
import net.minecraft.client.gui.components.debug.DebugScreenProfile;
import net.minecraft.resources.Identifier;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Mutable;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.fidelity.visual.VersionDebugEntry;

@Mixin(DebugScreenEntries.class)
abstract class DebugScreenEntriesMixin {
	@Mutable
	@Shadow
	@Final
	public static Map<DebugScreenProfile, Map<Identifier, DebugScreenEntryStatus>> PROFILES;

	@Shadow
	private static Identifier register(Identifier id, DebugScreenEntry entry) {
		throw new AssertionError();
	}

	@Inject(method = "<clinit>", at = @At("RETURN"))
	private static void rikka$registerProtocolEntry(CallbackInfo callback) {
		Identifier id = register(VersionDebugEntry.ID, new VersionDebugEntry());
		Map<DebugScreenProfile, Map<Identifier, DebugScreenEntryStatus>> profiles = new HashMap<>();
		for (Map.Entry<DebugScreenProfile, Map<Identifier, DebugScreenEntryStatus>> profile : PROFILES.entrySet()) {
			Map<Identifier, DebugScreenEntryStatus> entries = new HashMap<>(profile.getValue());
			if (profile.getKey() == DebugScreenProfile.DEFAULT) {
				entries.put(id, DebugScreenEntryStatus.IN_OVERLAY);
			}

			profiles.put(profile.getKey(), entries);
		}

		PROFILES = profiles;
	}
}
