package sh.rikka.client.fidelity.movement;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.util.IdentityHashMap;
import java.util.List;
import java.util.Map;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.EntityTypes;
import sh.rikka.client.protocol.ServerVersion;

public final class LegacyEntityDimensions {
	private static final Map<EntityType<?>, List<Era>> ERAS = new IdentityHashMap<>();

	static {
		eras(EntityTypes.WITHER, new Era(ProtocolVersion.v1_7_6, 0.9F, 4.0F, 2.9750001F, false), new Era(ProtocolVersion.v1_8, 0.9F, 3.5F, 2.9750001F, false));
		eras(EntityTypes.SILVERFISH, new Era(ProtocolVersion.v1_7_6, 0.3F, 0.7F, 0.13F, false), new Era(ProtocolVersion.v1_8, 0.4F, 0.3F, 0.13F, false));
		eras(EntityTypes.SNOW_GOLEM, new Era(ProtocolVersion.v1_7_6, 0.4F, 1.8F, 1.7F, false), new Era(ProtocolVersion.v1_8, 0.7F, 1.9F, 1.7F, false));
		eras(
			EntityTypes.ZOMBIE,
			new Era(ProtocolVersion.v1_7_6, 0.6F, 1.8F, 1.74F, false),
			new Era(ProtocolVersion.v1_8, 0.6F, 1.95F, 1.74F, true),
			new Era(ProtocolVersion.v1_9, 0.6F, 1.95F, 1.74F, false)
		);
		eras(EntityTypes.CHICKEN, new Era(ProtocolVersion.v1_7_6, 0.3F, 0.7F, 0.644F, false), new Era(ProtocolVersion.v1_8, 0.4F, 0.7F, 0.644F, false));
		eras(EntityTypes.OCELOT, new Era(ProtocolVersion.v1_7_6, 0.6F, 0.8F, 0.595F, false), new Era(ProtocolVersion.v1_8, 0.6F, 0.7F, 0.595F, false));
		eras(EntityTypes.OAK_BOAT, new Era(ProtocolVersion.v1_8, 1.5F, 0.6F, 0.5625F, false), new Era(ProtocolVersion.v1_9, 1.375F, 0.5625F, 0.5625F, false));
		eras(EntityTypes.CREEPER, new Era(ProtocolVersion.v1_8, 0.6F, 1.8F, 1.445F, false), new Era(ProtocolVersion.v1_9, 0.6F, 1.7F, 1.445F, false));
		eras(EntityTypes.IRON_GOLEM, new Era(ProtocolVersion.v1_8, 1.4F, 2.9F, 2.295F, false), new Era(ProtocolVersion.v1_9, 1.4F, 2.7F, 2.295F, false));
		eras(
			EntityTypes.SKELETON,
			new Era(ProtocolVersion.v1_7_6, 0.6F, 1.8F, 1.74F, false),
			new Era(ProtocolVersion.v1_8, 0.6F, 1.95F, 1.74F, false),
			new Era(ProtocolVersion.v1_9, 0.6F, 1.99F, 1.74F, false)
		);
		eras(
			EntityTypes.WITHER_SKELETON,
			new Era(ProtocolVersion.v1_7_6, 0.72F, 2.34F, 2.1F, false),
			new Era(ProtocolVersion.v1_8, 0.72F, 2.535F, 2.1F, false),
			new Era(ProtocolVersion.v1_9, 0.7F, 2.4F, 2.1F, false)
		);
		eras(EntityTypes.COW, new Era(ProtocolVersion.v1_8, 0.9F, 1.3F, 1.3F, false), new Era(ProtocolVersion.v1_9, 0.9F, 1.4F, 1.3F, false));
		eras(EntityTypes.HORSE, new Era(ProtocolVersion.v1_8, 1.4F, 1.6F, 1.52F, false), new Era(ProtocolVersion.v1_9, 1.3964844F, 1.6F, 1.52F, false));
		eras(EntityTypes.MOOSHROOM, new Era(ProtocolVersion.v1_8, 0.9F, 1.3F, 1.3F, false), new Era(ProtocolVersion.v1_9, 0.9F, 1.4F, 1.3F, false));
		eras(
			EntityTypes.RABBIT,
			new Era(ProtocolVersion.v1_8, 0.6F, 0.7F, 0.425F, false),
			new Era(ProtocolVersion.v1_9, 0.4F, 0.5F, 0.425F, false),
			new Era(ProtocolVersion.v26_1, 0.49F, 0.6F, 0.59F, false)
		);
		eras(EntityTypes.SQUID, new Era(ProtocolVersion.v1_8, 0.95F, 0.95F, 0.4F, false), new Era(ProtocolVersion.v1_9, 0.8F, 0.8F, 0.4F, false));
		eras(EntityTypes.VILLAGER, new Era(ProtocolVersion.v1_8, 0.6F, 1.8F, 1.62F, false), new Era(ProtocolVersion.v1_9, 0.6F, 1.95F, 1.62F, false));
		eras(EntityTypes.WOLF, new Era(ProtocolVersion.v1_8, 0.6F, 0.8F, 0.68F, false), new Era(ProtocolVersion.v1_9, 0.6F, 0.85F, 0.68F, false));
		eras(EntityTypes.DRAGON_FIREBALL, new Era(ProtocolVersion.v1_10, 0.3125F, 0.3125F, 0.85F, false), new Era(ProtocolVersion.v1_11, 1.0F, 1.0F, 0.85F, false));
		eras(EntityTypes.LEASH_KNOT, new Era(ProtocolVersion.v1_16_4, 0.5F, 0.5F, 0.0625F, false), new Era(ProtocolVersion.v1_17, 0.375F, 0.5F, 0.0625F, false));
		eras(
			EntityTypes.SLIME,
			new Era(ProtocolVersion.v1_13_2, 0.51F, 0.51F, 0.325F, false),
			new Era(ProtocolVersion.v1_14, 0.52019995F, 0.52019995F, 0.325F, false),
			new Era(ProtocolVersion.v1_20_5, 0.52F, 0.52F, 0.325F, false)
		);
		eras(
			EntityTypes.MAGMA_CUBE,
			new Era(ProtocolVersion.v1_13_2, 0.51F, 0.51F, 0.325F, false),
			new Era(ProtocolVersion.v1_14, 0.52019995F, 0.52019995F, 0.325F, false),
			new Era(ProtocolVersion.v1_20_5, 0.52F, 0.52F, 0.325F, false)
		);
		eras(EntityTypes.BEE, new Era(ProtocolVersion.v26_1, 0.7F, 0.6F, 0.3F, false), new Era(ProtocolVersion.v26_2, 0.55F, 0.5F, 0.3F, false));
	}

	private LegacyEntityDimensions() {
	}

	public static EntityDimensions of(EntityType<?> type, EntityDimensions current) {
		List<Era> eras = ERAS.get(type);
		if (eras == null) {
			return current;
		}
		for (Era era : eras) {
			if (ServerVersion.atMost(era.lastVersion())) {
				return new EntityDimensions(era.width(), era.height(), era.eyeHeight(), current.attachments(), era.fixed());
			}
		}
		return current;
	}

	private static void eras(EntityType<?> type, Era... eras) {
		ERAS.put(type, List.of(eras));
	}

	private record Era(ProtocolVersion lastVersion, float width, float height, float eyeHeight, boolean fixed) {
	}
}
