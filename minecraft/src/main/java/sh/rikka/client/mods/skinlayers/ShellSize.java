package sh.rikka.client.mods.skinlayers;

record ShellSize(float head, float body, float torso) {
	private static final float HEAD_EXTENT = 8.0F;
	private static final float TORSO_EXTENT = 8.0F;
	private static final float DEPTH_EXTENT = 4.0F;
	private static final float VERTICAL_GROWTH = 0.25F;

	record Thickness(float x, float y, float z) {
	}

	Thickness thickness(SkinPart part) {
		return switch (part.group()) {
			case HEAD -> {
				float all = outward(HEAD_EXTENT, this.head);
				yield new Thickness(all, all, all);
			}
			case TORSO -> new Thickness(outward(TORSO_EXTENT, this.torso), VERTICAL_GROWTH, outward(DEPTH_EXTENT, this.body));
			case LIMB -> {
				float side = outward(DEPTH_EXTENT, this.body);
				yield new Thickness(side, VERTICAL_GROWTH, side);
			}
		};
	}

	private static float outward(float extent, float scale) {
		return extent * (scale - 1.0F) * 0.5F;
	}
}
