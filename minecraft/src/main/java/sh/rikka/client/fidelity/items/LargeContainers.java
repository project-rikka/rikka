package sh.rikka.client.fidelity.items;

import com.google.gson.JsonParser;
import com.mojang.serialization.JsonOps;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.screens.inventory.ContainerScreen;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.ComponentSerialization;
import net.minecraft.world.SimpleContainer;
import net.minecraft.world.inventory.ChestMenu;

public final class LargeContainers {
	private static final int CHEST_MAX_SLOTS = 54;
	private static final int ROW_SIZE = 9;

	private LargeContainers() {
	}

	public static boolean isLarge(String type, int slots) {
		return (type.equals("minecraft:container") || type.equals("minecraft:chest")) && (slots > CHEST_MAX_SLOTS || slots <= 0);
	}

	public static void open(int windowId, int slots, String titleJson) {
		Minecraft minecraft = Minecraft.getInstance();
		minecraft.execute(() -> {
			LocalPlayer player = minecraft.player;
			if (player == null) {
				return;
			}
			int rows = Math.max(0, (slots + ROW_SIZE - 1) / ROW_SIZE);
			ChestMenu menu = new ChestMenu(null, windowId, player.getInventory(), new SimpleContainer(rows * ROW_SIZE), rows);
			player.containerMenu = menu;
			minecraft.gui.setScreen(new ContainerScreen(menu, player.getInventory(), title(titleJson)));
		});
	}

	private static Component title(String json) {
		return ComponentSerialization.CODEC.parse(JsonOps.INSTANCE, JsonParser.parseString(json)).result().orElseGet(() -> Component.literal(json));
	}
}
