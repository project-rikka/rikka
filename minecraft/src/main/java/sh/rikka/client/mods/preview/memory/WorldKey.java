package sh.rikka.client.mods.preview.memory;

import java.nio.file.Path;
import java.util.Locale;
import java.util.regex.Pattern;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.client.server.IntegratedServer;
import net.minecraft.world.level.storage.LevelResource;
import org.jspecify.annotations.Nullable;

record WorldKey(Kind kind, String name) {
	private static final Pattern UNSAFE = Pattern.compile("[^a-z0-9._-]");
	private static final int MAX_STEM = 48;
	private static final String EXTENSION = ".dat";

	static @Nullable WorldKey of(Minecraft minecraft) {
		IntegratedServer server = minecraft.getSingleplayerServer();
		if (server != null) {
			Path root = server.getWorldPath(LevelResource.ROOT).toAbsolutePath().normalize().getFileName();
			return root == null ? null : new WorldKey(Kind.SINGLEPLAYER, root.toString());
		}
		ServerData data = minecraft.getCurrentServer();
		return data == null ? null : new WorldKey(Kind.MULTIPLAYER, data.ip.toLowerCase(Locale.ROOT));
	}

	Path resolve(Path folder) {
		String stem = UNSAFE.matcher(this.name.toLowerCase(Locale.ROOT)).replaceAll("_");
		if (stem.length() > MAX_STEM) {
			stem = stem.substring(0, MAX_STEM);
		}
		return folder.resolve(this.kind.folder).resolve(stem + "-" + Integer.toHexString(this.name.hashCode()) + EXTENSION);
	}

	enum Kind {
		SINGLEPLAYER("singleplayer"),
		MULTIPLAYER("multiplayer");

		private final String folder;

		Kind(String folder) {
			this.folder = folder;
		}
	}
}
