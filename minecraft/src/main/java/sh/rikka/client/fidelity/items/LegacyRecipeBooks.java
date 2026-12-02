package sh.rikka.client.fidelity.items;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.inventory.RecipeBookType;
import sh.rikka.client.protocol.ServerVersion;

public final class LegacyRecipeBooks {
	private LegacyRecipeBooks() {
	}

	public static boolean exists(RecipeBookType type) {
		return switch (type) {
			case CRAFTING -> ServerVersion.atLeast(ProtocolVersion.v1_12);
			case FURNACE -> ServerVersion.atLeast(ProtocolVersion.v1_13);
			case BLAST_FURNACE, SMOKER -> ServerVersion.atLeast(ProtocolVersion.v1_14);
		};
	}
}
