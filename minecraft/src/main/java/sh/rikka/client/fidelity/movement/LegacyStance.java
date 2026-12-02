package sh.rikka.client.fidelity.movement;

import com.viaversion.viaversion.api.protocol.packet.PacketWrapper;
import com.viaversion.viaversion.api.type.Types;

public final class LegacyStance {
	private static final int Y_INDEX = 1;
	private static final int STANCE_INDEX = 2;
	private static final float EYE_OFFSET = 1.62F;

	private static volatile float eyeDrop;

	private LegacyStance() {
	}

	public static void publish(float drop) {
		eyeDrop = drop;
	}

	public static void rewrite(PacketWrapper packet) {
		double y = packet.get(Types.DOUBLE, Y_INDEX);
		packet.set(Types.DOUBLE, STANCE_INDEX, y + EYE_OFFSET - eyeDrop);
	}
}
