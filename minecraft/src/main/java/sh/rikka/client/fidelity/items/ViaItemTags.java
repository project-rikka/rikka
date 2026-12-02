package sh.rikka.client.fidelity.items;

import com.viaversion.viaversion.protocols.v1_10to1_11.Protocol1_10To1_11;
import com.viaversion.viaversion.protocols.v1_21_4to1_21_5.Protocol1_21_4To1_21_5;
import net.minecraft.core.component.DataComponents;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.component.CustomData;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.protocol.ServerVersion;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;

public final class ViaItemTags {
	private static final String HIDE_ADDITIONAL_TOOLTIP = "hide_additional_tooltip";

	private ViaItemTags() {
	}

	public static @Nullable CompoundTag customData(ItemStack stack) {
		CustomData data = stack.get(DataComponents.CUSTOM_DATA);
		return data == null ? null : data.copyTag();
	}

	public static String name(Class<?> protocol) {
		return "VV|" + protocol.getSimpleName();
	}

	public static String name(Class<?> protocol, String key) {
		return name(protocol) + "|" + key;
	}

	public static int legacyCount(ItemStack stack) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_10)) {
			return stack.getCount();
		}
		CompoundTag tag = customData(stack);
		return tag == null ? stack.getCount() : tag.getIntOr(name(Protocol1_10To1_11.class), stack.getCount());
	}

	public static boolean hidesAdditionalTooltip(ItemStack stack) {
		CompoundTag tag = customData(stack);
		if (tag == null) {
			return false;
		}
		CompoundTag backup = tag.getCompoundOrEmpty(name(Protocol1_21_4To1_21_5.class, "backup"));
		return backup.contains(HIDE_ADDITIONAL_TOOLTIP);
	}
}
