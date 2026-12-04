package sh.rikka.client.mods.vanillahud;

record GuiRect(float left, float top, float width, float height) {
	static final GuiRect EMPTY = new GuiRect(0.0F, 0.0F, 0.0F, 0.0F);

	static GuiRect ofEdges(float left, float top, float right, float bottom) {
		return new GuiRect(left, top, right - left, bottom - top);
	}
}
