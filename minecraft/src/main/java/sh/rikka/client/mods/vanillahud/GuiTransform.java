package sh.rikka.client.mods.vanillahud;

import org.joml.Matrix3x2f;

public record GuiTransform(float dx, float dy, float scale) {
	public void apply(Matrix3x2f pose) {
		pose.translate(this.dx, this.dy);
		pose.scale(this.scale, this.scale);
	}
}
