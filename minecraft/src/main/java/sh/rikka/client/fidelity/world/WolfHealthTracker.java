package sh.rikka.client.fidelity.world;

import com.viaversion.viaversion.api.connection.StorableObject;
import com.viaversion.viaversion.api.connection.UserConnection;
import it.unimi.dsi.fastutil.ints.Int2FloatMap;
import it.unimi.dsi.fastutil.ints.Int2FloatOpenHashMap;
import net.minecraft.world.entity.LivingEntity;
import sh.rikka.client.protocol.ServerConnection;

public final class WolfHealthTracker implements StorableObject {
	private final Int2FloatMap health = new Int2FloatOpenHashMap();

	public static float healthOf(LivingEntity wolf) {
		UserConnection user = ServerConnection.user();
		WolfHealthTracker tracker = user == null ? null : user.get(WolfHealthTracker.class);
		return tracker == null ? wolf.getHealth() : tracker.healthOf(wolf.getId(), wolf.getHealth());
	}

	public synchronized float healthOf(int entityId, float fallback) {
		return this.health.getOrDefault(entityId, fallback);
	}

	public synchronized void update(int entityId, float value) {
		this.health.put(entityId, value);
	}
}
