package sh.rikka.client.fidelity.world;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.util.Queue;
import java.util.concurrent.ConcurrentLinkedQueue;
import net.minecraft.client.Minecraft;
import net.minecraft.client.MouseHandler;
import sh.rikka.client.mixin.fidelity.world.MouseHandlerAccessor;
import sh.rikka.client.protocol.ServerVersion;

public final class ScreenInputQueue {
	private static final Queue<Runnable> PENDING = new ConcurrentLinkedQueue<>();

	private ScreenInputQueue() {
	}

	public static boolean offer(Minecraft minecraft, Runnable input) {
		if (!defers(minecraft)) {
			return false;
		}
		PENDING.add(input);
		return true;
	}

	public static boolean offerAtCursor(Minecraft minecraft, Runnable input) {
		if (!defers(minecraft)) {
			return false;
		}
		MouseHandler mouse = minecraft.mouseHandler;
		double eventX = mouse.xpos();
		double eventY = mouse.ypos();
		PENDING.add(() -> {
			double currentX = mouse.xpos();
			double currentY = mouse.ypos();
			MouseHandlerAccessor cursor = (MouseHandlerAccessor) mouse;
			cursor.rikka$setXpos(eventX);
			cursor.rikka$setYpos(eventY);
			try {
				input.run();
			} finally {
				cursor.rikka$setXpos(currentX);
				cursor.rikka$setYpos(currentY);
			}
		});
		return true;
	}

	public static void drain() {
		Runnable input;
		while ((input = PENDING.poll()) != null) {
			input.run();
		}
	}

	private static boolean defers(Minecraft minecraft) {
		return minecraft.getConnection() != null && minecraft.gui.screen() != null && ServerVersion.atMost(ProtocolVersion.v1_12_2);
	}
}
