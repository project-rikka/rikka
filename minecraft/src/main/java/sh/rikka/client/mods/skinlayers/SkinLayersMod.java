package sh.rikka.client.mods.skinlayers;

import java.util.EnumMap;
import net.minecraft.client.Minecraft;
import net.minecraft.client.renderer.entity.state.AvatarRenderState;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.core.event.EventHandler;
import sh.rikka.client.core.mod.Category;
import sh.rikka.client.core.mod.Mod;
import sh.rikka.client.core.setting.BoolSetting;
import sh.rikka.client.core.setting.DoubleSetting;
import sh.rikka.client.core.setting.IntSetting;
import sh.rikka.client.game.event.ResourceReloadEvent;
import sh.rikka.client.game.event.TickEvent;

public final class SkinLayersMod extends Mod {
	private static volatile @Nullable SkinLayersMod active;

	private final EnumMap<SkinPart, BoolSetting> layers = layerSettings();
	private final BoolSetting others = bool("others", true);
	private final IntSetting renderDistance = integer("render_distance", 14, 5, 40);
	private final DoubleSetting headSize = number("head_size", 1.18, 1.01, 1.25).step(0.01);
	private final DoubleSetting bodySize = number("body_size", 1.15, 1.01, 1.4).step(0.01);
	private final DoubleSetting torsoWidthSize = number("torso_width_size", 1.05, 1.01, 1.4).step(0.01);
	private final BoolSetting firstPerson = bool("first_person", true);
	private final DoubleSetting firstPersonSize = number("first_person_size", 1.1, 1.01, 1.3).step(0.01).visibleWhen(this.firstPerson::get);
	private final BoolSetting skulls = bool("skulls", true);
	private final BoolSetting skullItems = bool("skull_items", true);
	private final DoubleSetting skullSize = number("skull_size", 1.1, 1.01, 1.2).step(0.01).visibleWhen(() -> this.skulls.get() || this.skullItems.get());
	private final VoxelSkins skins = new VoxelSkins();

	public SkinLayersMod() {
		super("skin_layers", Category.VISUAL, "view_in_ar");
	}

	static @Nullable SkinLayersMod active() {
		return active;
	}

	VoxelSkins skins() {
		return this.skins;
	}

	boolean isFirstPersonEnabled() {
		return this.firstPerson.get();
	}

	boolean isSkullEnabled(SkullKind kind) {
		return kind == SkullKind.ITEM ? this.skullItems.get() : this.skulls.get();
	}

	double renderDistanceSquared() {
		double distance = this.renderDistance.get();
		return distance * distance;
	}

	ShellSize size(ShellContext context) {
		return switch (context) {
			case BODY -> new ShellSize(this.headSize.getFloat(), this.bodySize.getFloat(), this.torsoWidthSize.getFloat());
			case FIRST_PERSON -> new ShellSize(0.0F, this.firstPersonSize.getFloat(), 0.0F);
			case SKULL -> new ShellSize(this.skullSize.getFloat(), 0.0F, 0.0F);
		};
	}

	boolean isEnabled(SkinPart part) {
		return this.layers.get(part).get();
	}

	int avatarParts(AvatarRenderState state) {
		if (state.isInvisible || state.isSpectator) {
			return 0;
		}
		if (!this.others.get() && !isLocalPlayer(state)) {
			return 0;
		}
		if (state.distanceToCameraSq > renderDistanceSquared()) {
			return 0;
		}
		int parts = 0;
		for (SkinPart part : SkinPart.values()) {
			if (isEnabled(part) && part.isShown(state)) {
				parts |= part.bit();
			}
		}
		return parts;
	}

	private static boolean isLocalPlayer(AvatarRenderState state) {
		Minecraft minecraft = Minecraft.getInstance();
		return minecraft.player != null && minecraft.player.getId() == state.id;
	}

	private EnumMap<SkinPart, BoolSetting> layerSettings() {
		EnumMap<SkinPart, BoolSetting> settings = new EnumMap<>(SkinPart.class);
		for (SkinPart part : SkinPart.values()) {
			settings.put(part, bool(part.id(), true));
		}
		return settings;
	}

	@EventHandler
	private void onTick(TickEvent.Post event) {
		this.skins.tick();
	}

	@EventHandler
	private void onResourceReload(ResourceReloadEvent event) {
		this.skins.clear();
	}

	@Override
	protected void onEnable() {
		active = this;
	}

	@Override
	protected void onDisable() {
		active = null;
		this.skins.clear();
	}
}
