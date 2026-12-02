package sh.rikka.client.fidelity.movement;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.Minecraft;
import net.minecraft.util.Mth;
import net.minecraft.world.entity.Entity;
import sh.rikka.client.protocol.ServerVersion;

public final class LegacyTurn {
	private static final double DEGREES_PER_UNIT = 0.15;
	private static final float SENSITIVITY_SCALE = 0.6F;
	private static final float SENSITIVITY_BASE = 0.2F;
	private static final float SENSITIVITY_GAIN = 8.0F;
	private static final float MAX_PITCH = 90.0F;

	private LegacyTurn() {
	}

	public static boolean appliesTo() {
		return ServerVersion.atMost(ProtocolVersion.v1_16_4);
	}

	public static float legacyGain() {
		float base = (float) slider() * SENSITIVITY_SCALE + SENSITIVITY_BASE;
		return base * base * base * SENSITIVITY_GAIN;
	}

	public static double modernGain() {
		double base = slider() * SENSITIVITY_SCALE + SENSITIVITY_BASE;
		return base * base * base * SENSITIVITY_GAIN;
	}

	public static void turn(Entity entity, double xo, double yo) {
		if (ServerVersion.atMost(ProtocolVersion.v1_12_2)) {
			float yaw;
			float pitch;
			boolean cinematic = Minecraft.getInstance().options.smoothCamera;
			if (cinematic && LegacyCinematicCamera.consume()) {
				yaw = LegacyCinematicCamera.yaw(xo);
				pitch = LegacyCinematicCamera.pitch(yo);
			} else {
				if (!cinematic) {
					LegacyCinematicCamera.reset(entity.tickCount);
				}
				double modernGain = modernGain();
				float gain = legacyGain();
				yaw = (float) (xo / modernGain) * gain;
				pitch = (float) (yo / modernGain) * gain;
			}
			float oldYRot = entity.getYRot();
			float oldXRot = entity.getXRot();
			entity.setYRot((float) (oldYRot + yaw * DEGREES_PER_UNIT));
			entity.setXRot(Mth.clamp((float) (oldXRot + pitch * DEGREES_PER_UNIT), -MAX_PITCH, MAX_PITCH));
			entity.xRotO += entity.getXRot() - oldXRot;
			entity.yRotO += entity.getYRot() - oldYRot;
		} else {
			double yaw = xo * DEGREES_PER_UNIT;
			double pitch = yo * DEGREES_PER_UNIT;
			entity.setXRot(Mth.clamp((float) (entity.getXRot() + pitch), -MAX_PITCH, MAX_PITCH));
			entity.setYRot((float) (entity.getYRot() + yaw));
			entity.xRotO = Mth.clamp((float) (entity.xRotO + pitch), -MAX_PITCH, MAX_PITCH);
			entity.yRotO = (float) (entity.yRotO + yaw);
		}
		if (ServerVersion.newerThan(ProtocolVersion.v1_8) && entity.getVehicle() != null) {
			entity.getVehicle().onPassengerTurned(entity);
		}
	}

	private static double slider() {
		return LegacyMouseSensitivity.sliderValue(Minecraft.getInstance().options.sensitivity().get());
	}
}
