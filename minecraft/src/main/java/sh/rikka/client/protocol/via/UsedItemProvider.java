package sh.rikka.client.protocol.via;

import com.viaversion.viaversion.api.connection.UserConnection;
import com.viaversion.viaversion.api.minecraft.item.Item;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import com.viaversion.viaversion.protocols.v1_8to1_9.provider.HandItemProvider;
import net.minecraft.world.item.ItemStack;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.protocol.ItemTranslator;

public final class UsedItemProvider extends HandItemProvider {
	private static volatile ItemStack used = ItemStack.EMPTY;

	public static void used(ItemStack stack) {
		used = stack.copy();
	}

	@Override
	public @Nullable Item getHandItem(UserConnection connection) {
		ItemStack stack = used;
		return stack.isEmpty() ? null : ItemTranslator.toServer(stack, ProtocolVersion.v1_8);
	}
}
