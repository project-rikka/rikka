package sh.rikka.client.mods.skinlayers;

import java.util.Locale;
import net.minecraft.client.model.geom.ModelPart;
import net.minecraft.client.model.player.PlayerModel;
import net.minecraft.client.renderer.entity.state.AvatarRenderState;

enum SkinPart {
	HAT("head", "hat", 32, 0, new Box(-4, -8, -4, 8, 8, 8), new Box(-4, -8, -4, 8, 8, 8), Group.HEAD),
	JACKET("body", "jacket", 16, 32, new Box(-4, 0, -2, 8, 12, 4), new Box(-4, 0, -2, 8, 12, 4), Group.TORSO),
	LEFT_SLEEVE("left_arm", "left_sleeve", 48, 48, new Box(-1, -2, -2, 4, 12, 4), new Box(-1, -2, -2, 3, 12, 4), Group.LIMB),
	RIGHT_SLEEVE("right_arm", "right_sleeve", 40, 32, new Box(-3, -2, -2, 4, 12, 4), new Box(-2, -2, -2, 3, 12, 4), Group.LIMB),
	LEFT_PANTS("left_leg", "left_pants", 0, 48, new Box(-2, 0, -2, 4, 12, 4), new Box(-2, 0, -2, 4, 12, 4), Group.LIMB),
	RIGHT_PANTS("right_leg", "right_pants", 0, 32, new Box(-2, 0, -2, 4, 12, 4), new Box(-2, 0, -2, 4, 12, 4), Group.LIMB);

	enum Group {
		HEAD,
		TORSO,
		LIMB
	}

	record Box(int x, int y, int z, int width, int height, int depth) {
	}

	private final String bone;
	private final String modelName;
	private final int textureU;
	private final int textureV;
	private final Box wide;
	private final Box slim;
	private final Group group;

	SkinPart(String bone, String modelName, int textureU, int textureV, Box wide, Box slim, Group group) {
		this.bone = bone;
		this.modelName = modelName;
		this.textureU = textureU;
		this.textureV = textureV;
		this.wide = wide;
		this.slim = slim;
		this.group = group;
	}

	String id() {
		return name().toLowerCase(Locale.ROOT);
	}

	String bone() {
		return this.bone;
	}

	String modelName() {
		return this.modelName;
	}

	int textureU() {
		return this.textureU;
	}

	int textureV() {
		return this.textureV;
	}

	Group group() {
		return this.group;
	}

	Box box(boolean isSlim) {
		return isSlim ? this.slim : this.wide;
	}

	int bit() {
		return 1 << ordinal();
	}

	boolean in(int parts) {
		return (parts & bit()) != 0;
	}

	boolean isShown(AvatarRenderState state) {
		return switch (this) {
			case HAT -> state.showHat;
			case JACKET -> state.showJacket;
			case LEFT_SLEEVE -> state.showLeftSleeve;
			case RIGHT_SLEEVE -> state.showRightSleeve;
			case LEFT_PANTS -> state.showLeftPants;
			case RIGHT_PANTS -> state.showRightPants;
		};
	}

	ModelPart on(PlayerModel model) {
		return switch (this) {
			case HAT -> model.hat;
			case JACKET -> model.jacket;
			case LEFT_SLEEVE -> model.leftSleeve;
			case RIGHT_SLEEVE -> model.rightSleeve;
			case LEFT_PANTS -> model.leftPants;
			case RIGHT_PANTS -> model.rightPants;
		};
	}
}
