package sh.rikka.client.mixin.fidelity.world;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.entity.Entity;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import sh.rikka.client.fidelity.world.LoadedChunkTicking;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(Entity.class)
abstract class EntityMixin implements LoadedChunkTicking {
	@Unique
	private boolean rikka$inLoadedChunk;

	@Override
	public boolean rikka$isInLoadedChunkAndShouldTick() {
		return this.rikka$inLoadedChunk || !(ServerVersion.newerThan(ProtocolVersion.v1_8) && ServerVersion.olderThan(ProtocolVersion.v1_17));
	}

	@Override
	public void rikka$setInLoadedChunkAndShouldTick(boolean value) {
		this.rikka$inLoadedChunk = value;
	}
}
