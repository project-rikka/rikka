package sh.rikka.client.fidelity.visual;

import com.viaversion.viaversion.api.protocol.remapper.PacketHandler;
import com.viaversion.viaversion.api.type.Types;
import net.minecraft.client.Camera;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.particle.SingleQuadParticle;
import net.minecraft.client.renderer.state.level.QuadParticleRenderState;
import net.minecraft.data.AtlasIds;
import net.minecraft.resources.Identifier;
import net.minecraft.util.Mth;
import net.minecraft.util.RandomSource;
import org.joml.Quaternionf;
import sh.rikka.client.RikkaClient;

public final class FootstepParticle extends SingleQuadParticle {
	private static final int PARTICLE_ID = 28;
	private static final Identifier SPRITE = Identifier.fromNamespaceAndPath(RikkaClient.MOD_ID, "footprint");
	private static final float QUAD_SIZE = 0.125F;
	private static final int EXPIRY_TICKS = 200;
	private static final float PEAK_ALPHA = 0.2F;

	private FootstepParticle(ClientLevel level, double x, double y, double z) {
		super(level, x, y, z, Minecraft.getInstance().getAtlasManager().getAtlasOrThrow(AtlasIds.PARTICLES).getSprite(SPRITE));
		this.quadSize = QUAD_SIZE;
		this.setLifetime(EXPIRY_TICKS - 1);
	}

	public static PacketHandler intercept(PacketHandler parent) {
		return wrapper -> {
			int particleId = wrapper.passthrough(Types.INT);
			wrapper.rewindReader(1);
			if (particleId != PARTICLE_ID) {
				parent.handle(wrapper);
				return;
			}

			wrapper.cancel();
			wrapper.read(Types.INT);
			wrapper.read(Types.BOOLEAN);
			float x = wrapper.read(Types.FLOAT);
			float y = wrapper.read(Types.FLOAT);
			float z = wrapper.read(Types.FLOAT);
			float offsetX = wrapper.read(Types.FLOAT);
			float offsetY = wrapper.read(Types.FLOAT);
			float offsetZ = wrapper.read(Types.FLOAT);
			wrapper.read(Types.FLOAT);
			int count = wrapper.read(Types.INT);
			Minecraft.getInstance().execute(() -> spawn(x, y, z, offsetX, offsetY, offsetZ, count));
		};
	}

	private static void spawn(double x, double y, double z, double offsetX, double offsetY, double offsetZ, int count) {
		Minecraft minecraft = Minecraft.getInstance();
		ClientLevel level = minecraft.level;
		if (level == null) {
			return;
		}

		if (count == 0) {
			minecraft.particleEngine.add(new FootstepParticle(level, x, y, z));
			return;
		}

		RandomSource random = level.getRandom();
		for (int i = 0; i < count; i++) {
			minecraft.particleEngine.add(
				new FootstepParticle(level, x + random.nextGaussian() * offsetX, y + random.nextGaussian() * offsetY, z + random.nextGaussian() * offsetZ)
			);
		}
	}

	@Override
	protected Layer getLayer() {
		return Layer.TRANSLUCENT;
	}

	@Override
	protected void extractRotatedQuad(QuadParticleRenderState state, Camera camera, Quaternionf rotation, float partialTickTime) {
		float strength = (this.age + partialTickTime) / EXPIRY_TICKS;
		this.alpha = 2.0F - strength * strength * 2.0F;
		if (this.alpha > 1.0F) {
			this.alpha = PEAK_ALPHA;
		} else {
			this.alpha *= PEAK_ALPHA;
		}

		super.extractRotatedQuad(state, camera, new Quaternionf().rotateX(-Mth.HALF_PI), partialTickTime);
	}
}
