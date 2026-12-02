package sh.rikka.client.mods.minimap;

import net.minecraft.util.Mth;
import sh.rikka.client.render.gui.GuiMesh;

record MapProjection(float centerX, float centerY, float zoom, float rotation, double playerX, double playerZ) implements GuiMesh.UvMap {
	@Override
	public float u(float x, float y) {
		float sx = x - this.centerX;
		float sy = y - this.centerY;
		double dx = (Mth.cos(this.rotation) * sx - Mth.sin(this.rotation) * sy) / this.zoom;
		return (float) ((wrapped(this.playerX) + dx) / TerrainAtlas.SIZE);
	}

	@Override
	public float v(float x, float y) {
		float sx = x - this.centerX;
		float sy = y - this.centerY;
		double dz = (Mth.sin(this.rotation) * sx + Mth.cos(this.rotation) * sy) / this.zoom;
		return (float) ((wrapped(this.playerZ) + dz) / TerrainAtlas.SIZE);
	}

	private static double wrapped(double coordinate) {
		return coordinate - Math.floor(coordinate / TerrainAtlas.SIZE) * TerrainAtlas.SIZE;
	}
}
