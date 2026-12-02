package sh.rikka.client.fidelity.movement;

public final class LegacyCinematicCamera {
	private static final float FILTER_SPEED = 0.05F;
	private static final float LAG = 0.5F;
	private static final int MAX_TICKS_PER_FRAME = 20;

	private static final Filter YAW = new Filter();
	private static final Filter PITCH = new Filter();

	private static float smoothedYaw;
	private static float smoothedPitch;
	private static float pendingYawInput;
	private static float pendingPitchInput;
	private static float lastPartialTicks;
	private static int lastTick;
	private static boolean armed;
	private static float yawDelta;
	private static float pitchDelta;
	private static double reportedYaw;
	private static double reportedPitch;

	private LegacyCinematicCamera() {
	}

	public static void frame(double mouseX, double mouseY, float gain, double modernGain, int tick, float partialTicks) {
		int elapsed = Math.min(tick - lastTick, MAX_TICKS_PER_FRAME);
		lastTick = tick;
		for (int i = 0; i < elapsed; i++) {
			smoothedYaw = YAW.smooth(pendingYawInput, FILTER_SPEED * gain);
			smoothedPitch = PITCH.smooth(pendingPitchInput, FILTER_SPEED * gain);
			lastPartialTicks = 0.0F;
			pendingYawInput = 0.0F;
			pendingPitchInput = 0.0F;
		}
		pendingYawInput += (float) mouseX * gain;
		pendingPitchInput += (float) mouseY * gain;
		float frameTicks = partialTicks - lastPartialTicks;
		lastPartialTicks = partialTicks;
		yawDelta = smoothedYaw * frameTicks;
		pitchDelta = smoothedPitch * frameTicks;
		reportedYaw = yawDelta / (double) gain * modernGain;
		reportedPitch = pitchDelta / (double) gain * modernGain;
		armed = true;
	}

	public static double reportedYaw() {
		return reportedYaw;
	}

	public static double reportedPitch() {
		return reportedPitch;
	}

	public static boolean consume() {
		boolean wasArmed = armed;
		armed = false;
		return wasArmed;
	}

	public static float yaw(double xo) {
		return xo == reportedYaw ? yawDelta : (float) (yawDelta * (xo / reportedYaw));
	}

	public static float pitch(double yo) {
		if (yo == reportedPitch) {
			return pitchDelta;
		}
		return yo == -reportedPitch ? -pitchDelta : (float) (pitchDelta * (yo / reportedPitch));
	}

	public static void reset(int tick) {
		YAW.reset();
		PITCH.reset();
		smoothedYaw = 0.0F;
		smoothedPitch = 0.0F;
		pendingYawInput = 0.0F;
		pendingPitchInput = 0.0F;
		lastPartialTicks = 0.0F;
		lastTick = tick;
		armed = false;
	}

	private static final class Filter {
		private float target;
		private float applied;
		private float lastAmount;

		private float smooth(float input, float speed) {
			this.target += input;
			float amount = (this.target - this.applied) * speed;
			this.lastAmount = this.lastAmount + (amount - this.lastAmount) * LAG;
			if (amount > 0.0F && amount > this.lastAmount || amount < 0.0F && amount < this.lastAmount) {
				amount = this.lastAmount;
			}
			this.applied += amount;
			return amount;
		}

		private void reset() {
			this.target = 0.0F;
			this.applied = 0.0F;
			this.lastAmount = 0.0F;
		}
	}
}
