package sh.rikka.client.mixin.fidelity.visual;

import net.minecraft.client.multiplayer.PlayerInfo;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import sh.rikka.client.fidelity.visual.LegacyTabEntry;
import sh.rikka.client.fidelity.visual.LegacyTabList;

@Mixin(PlayerInfo.class)
abstract class PlayerInfoMixin implements LegacyTabEntry {
	@Unique
	private final int rikka$tabIndex = LegacyTabList.nextIndex();

	@Override
	public int rikka$tabIndex() {
		return this.rikka$tabIndex;
	}
}
