package sh.rikka.client.fidelity.movement;

import net.minecraft.world.phys.Vec3;

public interface LegacyBoat {
	void rikka$setInterpolationSteps(int steps);

	boolean rikka$isDriftingEmpty();

	void rikka$teleportTo(Vec3 position, float yRot, float xRot);

	Vec3 rikka$serverVelocity();

	void rikka$setServerVelocity(Vec3 velocity);
}
