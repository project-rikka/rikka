package sh.rikka.client.fidelity.items;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.lang.invoke.MethodHandle;
import java.lang.invoke.MethodHandles;
import java.lang.invoke.MethodType;
import java.lang.reflect.Proxy;
import java.util.ArrayList;
import java.util.Collection;
import java.util.IdentityHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.core.HolderLookup;
import net.minecraft.network.chat.Component;
import net.minecraft.world.item.CreativeModeTab;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.ItemStackLinkedSet;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.RikkaClient;
import sh.rikka.client.protocol.ServerVersion;

public final class LegacyCreativeTabs {
	private static final String TITLE_KEY = "rikka.fidelity.creative.";
	private static final MethodHandle ACCEPT = acceptHandle();
	private static final Object LOCK = new Object();
	private static @Nullable Built built;

	public record Placement(CreativeModeTab.Row row, int column, boolean alignedRight) {
	}

	private record Built(ProtocolVersion version, HolderLookup.Provider registries, List<CreativeModeTab> tabs, Map<CreativeModeTab, Placement> placements) {
	}

	private LegacyCreativeTabs() {
	}

	public static boolean active() {
		ClientPacketListener connection = Minecraft.getInstance().getConnection();
		return connection != null && ServerVersion.isTranslated() && CreativeLayouts.fileFor(ServerVersion.current()) != null;
	}

	public static List<CreativeModeTab> tabs(List<CreativeModeTab> vanilla) {
		return current(vanilla).tabs();
	}

	public static @Nullable Placement placement(CreativeModeTab tab) {
		Built current = built;
		return current == null || !active() ? null : current.placements().get(tab);
	}

	private static Built current(List<CreativeModeTab> vanilla) {
		ClientPacketListener connection = Minecraft.getInstance().getConnection();
		ProtocolVersion version = ServerVersion.current();
		HolderLookup.Provider registries = connection.registryAccess();
		synchronized (LOCK) {
			Built current = built;
			if (current == null || current.version() != version || current.registries() != registries) {
				current = build(version, registries, vanilla);
				built = current;
			}
			return current;
		}
	}

	private static Built build(ProtocolVersion version, HolderLookup.Provider registries, List<CreativeModeTab> vanilla) {
		CreativeLayout layout = CreativeLayout.load("creative-" + CreativeLayouts.fileFor(version) + ".json");
		CreativeStacks stacks = new CreativeStacks(version, registries);
		List<CreativeModeTab> tabs = new ArrayList<>();
		Map<CreativeModeTab, Placement> placements = new IdentityHashMap<>();
		for (CreativeLayout.Tab tab : layout.tabs()) {
			CreativeModeTab.Row row = tab.top() ? CreativeModeTab.Row.TOP : CreativeModeTab.Row.BOTTOM;
			if (tab.special()) {
				CreativeModeTab.Type type = switch (tab.key()) {
					case "search" -> CreativeModeTab.Type.SEARCH;
					case "inventory" -> CreativeModeTab.Type.INVENTORY;
					default -> CreativeModeTab.Type.HOTBAR;
				};
				for (CreativeModeTab candidate : vanilla) {
					if (candidate.getType() == type) {
						tabs.add(candidate);
						placements.put(candidate, new Placement(row, tab.column() + 1, true));
						break;
					}
				}
			} else {
				tabs.add(category(tab, row, stacks));
			}
		}
		RikkaClient.LOGGER.info("creative tabs of {}: {}", version.getName(), tabs.size());
		return new Built(version, registries, List.copyOf(tabs), placements);
	}

	private static CreativeModeTab category(CreativeLayout.Tab tab, CreativeModeTab.Row row, CreativeStacks stacks) {
		Set<ItemStack> unique = ItemStackLinkedSet.createTypeAndComponentsSet();
		for (CreativeLayout.Entry entry : tab.items()) {
			ItemStack stack = stacks.resolve(entry);
			if (stack != null) {
				unique.add(stack);
			}
		}
		Collection<ItemStack> contents = List.copyOf(unique);
		ItemStack icon = stacks.resolve(tab.icon());
		ItemStack shown = icon != null ? icon : contents.isEmpty() ? ItemStack.EMPTY : contents.iterator().next();
		return CreativeModeTab.builder(row, tab.column())
			.title(Component.translatableWithFallback(TITLE_KEY + tab.key(), tab.title()))
			.icon(shown::copy)
				.displayItems(generator(contents))
			.build();
	}

	private static CreativeModeTab.DisplayItemsGenerator generator(Collection<ItemStack> contents) {
		return (CreativeModeTab.DisplayItemsGenerator) Proxy.newProxyInstance(
			CreativeModeTab.DisplayItemsGenerator.class.getClassLoader(),
			new Class<?>[]{CreativeModeTab.DisplayItemsGenerator.class},
			(proxy, method, arguments) -> {
				for (ItemStack stack : contents) {
					accept(arguments[1], stack.copy());
				}
				return null;
			}
		);
	}

	private static void accept(Object output, ItemStack stack) {
		try {
			ACCEPT.invoke(output, stack);
		} catch (Throwable failure) {
			throw new IllegalStateException("failed to add a creative entry", failure);
		}
	}

	private static MethodHandle acceptHandle() {
		try {
			Class<?> output = Class.forName("net.minecraft.world.item.CreativeModeTab$Output");
			return MethodHandles.publicLookup().findVirtual(output, "accept", MethodType.methodType(void.class, ItemStack.class))
				.asType(MethodType.methodType(void.class, Object.class, ItemStack.class));
		} catch (ReflectiveOperationException failure) {
			throw new ExceptionInInitializerError(failure);
		}
	}
}
