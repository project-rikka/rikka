package sh.rikka.client.ui.hud.editor;

import sh.rikka.client.core.mod.HudBounds;
import sh.rikka.client.core.mod.HudElement;

record HudBox(HudElement element, float left, float top, float width, float height) {
	static HudBox of(HudElement element, float screenWidth, float screenHeight) {
		HudBounds bounds = element.bounds(screenWidth, screenHeight);
		return new HudBox(element, bounds.left(), bounds.top(), bounds.width(), bounds.height());
	}

	boolean contains(float x, float y) {
		return x >= this.left && x < this.left + this.width && y >= this.top && y < this.top + this.height;
	}

	float right() {
		return this.left + this.width;
	}

	float bottom() {
		return this.top + this.height;
	}

	float centerX() {
		return this.left + this.width / 2.0F;
	}

	float centerY() {
		return this.top + this.height / 2.0F;
	}
}
