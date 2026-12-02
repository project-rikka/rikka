package sh.rikka.client.fidelity.visual;

import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.math.Axis;
import net.minecraft.client.model.EntityModel;
import net.minecraft.client.renderer.SubmitNodeCollector;
import net.minecraft.client.renderer.entity.AbstractBoatRenderer;
import net.minecraft.client.renderer.entity.EntityRendererProvider;
import net.minecraft.client.renderer.entity.state.BoatRenderState;
import net.minecraft.client.renderer.state.level.CameraRenderState;
import net.minecraft.client.renderer.texture.OverlayTexture;
import net.minecraft.resources.Identifier;
import net.minecraft.util.Mth;
import sh.rikka.client.RikkaClient;

public final class LegacyBoatRenderer extends AbstractBoatRenderer {
	private static final Identifier TEXTURE = Identifier.fromNamespaceAndPath(RikkaClient.MOD_ID, "textures/entity/legacy_boat.png");
	private static final float SHADOW_RADIUS = 0.5F;
	private static final float RAISE = 0.25F;
	private static final float HURT_DIVISOR = 10.0F;

	private final LegacyBoatModel model;

	public LegacyBoatRenderer(EntityRendererProvider.Context context) {
		super(context, TEXTURE);
		this.shadowRadius = SHADOW_RADIUS;
		this.model = new LegacyBoatModel(context.bakeLayer(LegacyBoatModel.LAYER));
	}

	@Override
	protected EntityModel<BoatRenderState> model() {
		return this.model;
	}

	@Override
	public void submit(BoatRenderState state, PoseStack poseStack, SubmitNodeCollector collector, CameraRenderState camera) {
		poseStack.pushPose();
		poseStack.translate(0.0F, RAISE, 0.0F);
		poseStack.rotateDegrees(Axis.YP, 180.0F - state.yRot);
		if (state.hurtTime > 0.0F) {
			poseStack.rotateDegrees(Axis.XP, Mth.sin(state.hurtTime) * state.hurtTime * state.damageTime / HURT_DIVISOR * state.hurtDir);
		}

		poseStack.scale(-1.0F, -1.0F, 1.0F);
		this.model.setupAnim(state);
		collector.submitModel(this.model, state, poseStack, this.texture, state.lightCoords, OverlayTexture.NO_OVERLAY, state.outlineColor);
		poseStack.popPose();
		this.submitNameDisplay(state, poseStack, collector, camera);
	}
}
