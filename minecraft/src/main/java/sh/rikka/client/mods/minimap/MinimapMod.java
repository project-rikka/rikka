package sh.rikka.client.mods.minimap;

import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.core.BlockPos;
import net.minecraft.core.SectionPos;
import net.minecraft.util.ARGB;
import net.minecraft.util.Mth;
import net.minecraft.world.level.LightLayer;
import os.rikka.View;
import sh.rikka.client.core.event.EventHandler;
import sh.rikka.client.core.mod.HudCanvas;
import sh.rikka.client.core.mod.OverlayHudMod;
import sh.rikka.client.core.setting.DoubleSetting;
import sh.rikka.client.core.setting.EnumSetting;
import sh.rikka.client.core.setting.IntSetting;
import sh.rikka.client.core.setting.ScreenPosition;
import sh.rikka.client.game.event.BlockUpdateEvent;
import sh.rikka.client.game.event.ChunkLoadEvent;
import sh.rikka.client.game.event.ResourceReloadEvent;
import sh.rikka.client.game.event.TickEvent;
import sh.rikka.client.render.gui.GuiMesh;
import sh.rikka.client.ui.Smoothed;
import sh.rikka.client.ui.hud.style.HudLook;

public final class MinimapMod extends OverlayHudMod {
	private static final double MIN_ZOOM = 1.0;
	private static final double MAX_ZOOM = 8.0;
	private static final float SETTLE_MILLIS = 80.0F;
	private static final float SETTLE_EPSILON = 0.001F;
	private static final int CORNER_SEGMENTS = 8;
	private static final int CAVE_HEADROOM = 2;
	private static final int CAVE_HYSTERESIS = 4;

	private final IntSetting size = integer("size", 160, 80, 320);
	private final EnumSetting<MapShape> shape = choice("shape", MapShape.WIDE);
	private final DoubleSetting zoom = number("zoom", 2.0, MIN_ZOOM, MAX_ZOOM).step(0.25);
	private final DoubleSetting opacity = number("opacity", 1.0, 0.2, 1.0).step(0.05);
	private final TerrainCache terrain = new TerrainCache();
	private final Smoothed shownZoom = new Smoothed(SETTLE_MILLIS, SETTLE_EPSILON, 1.0F);
	private final Smoothed shownAspect = new Smoothed(SETTLE_MILLIS, SETTLE_EPSILON, 1.0F);
	private float cornerRadius;
	private int caveCeiling = TerrainScanner.SURFACE;

	public MinimapMod(ScreenPosition defaultPosition) {
		super("minimap", defaultPosition, "explore");
	}

	@Override
	protected void onEnable() {
		this.shownZoom.snap((float) log2(this.zoom.get()));
		this.shownAspect.snap(this.shape.get().aspect());
		this.caveCeiling = TerrainScanner.SURFACE;
	}

	@Override
	protected void onDisable() {
		this.terrain.close();
	}

	@EventHandler
	private void onChunkLoad(ChunkLoadEvent event) {
		this.terrain.markChunk(event.chunkX(), event.chunkZ());
	}

	@EventHandler
	private void onBlockUpdate(BlockUpdateEvent event) {
		this.terrain.markBlock(event.pos());
	}

	@EventHandler
	private void onReload(ResourceReloadEvent event) {
		this.terrain.reloadColors();
	}

	@EventHandler
	private void onTick(TickEvent.Post event) {
		if (Minecraft.getInstance().level == null) {
			this.terrain.detach();
		}
	}

	@Override
	public float width() {
		return this.size.get();
	}

	@Override
	public float height() {
		return Math.round(this.size.get() * this.shape.get().aspect());
	}

	@Override
	protected void view(View view, HudLook look) {
		this.cornerRadius = look.radius();
	}

	@Override
	protected void extract(HudCanvas canvas) {
		Minecraft minecraft = Minecraft.getInstance();
		LocalPlayer player = minecraft.player;
		ClientLevel level = minecraft.level;
		if (player == null || level == null) {
			return;
		}
		float partialTick = canvas.partialTick();
		float halfWidth = this.size.get() / 2.0F;
		float halfHeight = halfWidth * this.shownAspect.update(this.shape.get().aspect());
		float zoomLevel = (float) Math.pow(2.0, this.shownZoom.update((float) log2(this.zoom.get())));
		double playerX = Mth.lerp(partialTick, player.xo, player.getX());
		double playerZ = Mth.lerp(partialTick, player.zo, player.getZ());
		float rotation = player.getViewYRot(partialTick) * Mth.DEG_TO_RAD + Mth.PI;
		MapProjection projection = new MapProjection(halfWidth, halfHeight, zoomLevel, rotation, playerX, playerZ);

		float reach = Mth.sqrt(halfWidth * halfWidth + halfHeight * halfHeight) / zoomLevel;
		int radius = Math.min(TerrainAtlas.SLOTS / 2 - 1, Mth.ceil(reach / TerrainScanner.CHUNK) + 1);
		this.terrain.refresh(
			level,
			SectionPos.blockToSectionCoord(playerX),
			SectionPos.blockToSectionCoord(playerZ),
			radius,
			ceiling(level, player)
		);

		TerrainAtlas atlas = this.terrain.atlas();
		float corner = Math.min(this.cornerRadius, Math.min(halfWidth, halfHeight));
		float[] outline = GuiMesh.roundedRectangle(halfWidth, halfHeight, halfWidth, halfHeight, corner, CORNER_SEGMENTS);
		GuiMesh.textured(canvas.graphics(), atlas.view(), atlas.sampler())
			.convex(outline, ARGB.white(this.opacity.getFloat()), canvas.pixel(), projection)
			.submit(canvas.graphics());
	}

	private int ceiling(ClientLevel level, LocalPlayer player) {
		boolean caves = level.dimensionType().hasCeiling() || level.getBrightness(LightLayer.SKY, BlockPos.containing(player.getEyePosition())) == 0;
		if (!caves) {
			this.caveCeiling = TerrainScanner.SURFACE;
			return TerrainScanner.SURFACE;
		}
		int wanted = player.getBlockY() + CAVE_HEADROOM;
		if (this.caveCeiling == TerrainScanner.SURFACE || wanted > this.caveCeiling || wanted < this.caveCeiling - CAVE_HYSTERESIS) {
			this.caveCeiling = wanted;
		}
		return this.caveCeiling;
	}

	private static double log2(double value) {
		return Math.log(value) / Math.log(2.0);
	}
}
