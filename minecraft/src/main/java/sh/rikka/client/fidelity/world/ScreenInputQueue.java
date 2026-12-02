package sh.rikka.client.fidelity.world;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.util.Queue;
import java.util.concurrent.ConcurrentLinkedQueue;
import net.minecraft.client.Minecraft;
import sh.rikka.client.protocol.ServerVersion;

public final class ScreenInputQueue {
	private static final Queue<Runnable> PENDING = new ConcurrentLinkedQueue<>();

	private ScreenInputQueue() {
	}

	public static boolean offer(Minecraft minecraft, Runnable input) {
		if (minecraft.getConnection() == null || minecraft.gui.screen() == null || !ServerVersion.atMost(ProtocolVersion.v1_12_2)) {
			return false;
		}
		PENDING.add(input);
		return true;
	}

	public static void drain() {
		Runnable input;
		while ((input = PENDING.poll()) != null) {
			input.run();
		}
	}
}
