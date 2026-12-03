package sh.rikka.client.mods.skinlayers;

enum ShellContext {
	BODY,
	FIRST_PERSON,
	SKULL;

	boolean includes(SkinPart part) {
		return switch (this) {
			case BODY -> true;
			case FIRST_PERSON -> part == SkinPart.LEFT_SLEEVE || part == SkinPart.RIGHT_SLEEVE;
			case SKULL -> part == SkinPart.HAT;
		};
	}
}
