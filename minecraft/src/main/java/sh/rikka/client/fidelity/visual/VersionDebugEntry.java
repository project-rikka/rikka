package sh.rikka.client.fidelity.visual;

import com.viaversion.viaversion.api.connection.UserConnection;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.gui.components.debug.DebugScreenDisplayer;
import net.minecraft.client.gui.components.debug.DebugScreenEntry;
import net.minecraft.resources.Identifier;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.chunk.LevelChunk;
import net.raphimc.vialegacy.protocol.release.r1_7_6_10tor1_8.storage.EntityTracker;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.RikkaClient;
import sh.rikka.client.protocol.ServerConnection;
import sh.rikka.client.protocol.ServerVersion;

public final class VersionDebugEntry implements DebugScreenEntry {
	public static final Identifier ID = Identifier.fromNamespaceAndPath(RikkaClient.MOD_ID, "protocol");

	@Override
	public void display(
		DebugScreenDisplayer displayer, @Nullable Level level, @Nullable LevelChunk clientChunk, @Nullable LevelChunk serverChunk
	) {
		if (!ServerVersion.isTranslated()) {
			return;
		}

		ProtocolVersion server = ServerVersion.current();
		List<String> lines = new ArrayList<>();
		lines.add(RikkaClient.NAME + " protocol: " + server.getName() + " (" + server.getVersion() + ")");
		UserConnection user = ServerConnection.user();
		if (user != null) {
			lines.add("Pipeline: " + user.getProtocolInfo().getPipeline().pipes().size() + " protocols");
			EntityTracker tracker = user.get(EntityTracker.class);
			if (tracker != null) {
				lines.add("1.7 entities: " + tracker.getTrackedEntities().size() + ", virtual holograms: " + tracker.getVirtualHolograms().size());
			}
		}

		displayer.addToGroup(ID, lines);
	}

	@Override
	public boolean isAllowed(boolean reducedDebugInfo) {
		return true;
	}
}
