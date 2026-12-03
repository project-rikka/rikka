package sh.rikka.client.mods.autotext;

import net.minecraft.client.Minecraft;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.player.Player;

final class Placeholders {
	private Placeholders() {
	}

	static String resolve(String text, Minecraft minecraft, LocalPlayer player) {
		if (text.indexOf('{') < 0) {
			return text;
		}
		Entity target = minecraft.crosshairPickEntity;
		String targeted = target instanceof Player other ? other.getName().getString() : "";
		return text
			.replace("{name}", player.getName().getString())
			.replace("{x}", Integer.toString(player.getBlockX()))
			.replace("{y}", Integer.toString(player.getBlockY()))
			.replace("{z}", Integer.toString(player.getBlockZ()))
			.replace("{target}", targeted);
	}
}
