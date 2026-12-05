package sh.rikka.client;

import java.util.List;
import net.fabricmc.api.ClientModInitializer;
import net.fabricmc.loader.api.FabricLoader;
import net.minecraft.client.Minecraft;
import org.jspecify.annotations.Nullable;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;
import sh.rikka.client.core.config.Preferences;
import sh.rikka.client.core.config.ProfileManager;
import sh.rikka.client.core.config.ServerProfiles;
import sh.rikka.client.core.event.Event;
import sh.rikka.client.core.event.EventBus;
import sh.rikka.client.fidelity.Fidelity;
import sh.rikka.client.game.combat.CombatTracker;
import sh.rikka.client.game.event.KeyPresses;
import sh.rikka.client.ui.menu.MenuKeys;
import sh.rikka.client.core.mod.Mod;
import sh.rikka.client.core.mod.ModKeybinds;
import sh.rikka.client.core.mod.ModManager;
import sh.rikka.client.mods.BuiltinMods;
import sh.rikka.client.mods.animation.LegacyServerAnimations;
import sh.rikka.client.mods.animation.OldAnimationsMod;
import sh.rikka.client.mods.preview.memory.ContainerMemory;
import sh.rikka.client.mods.vanillahud.VanillaHud;
import sh.rikka.client.protocol.ProtocolTranslator;
import sh.rikka.client.service.music.MusicKeys;
import sh.rikka.client.service.music.MusicPlayer;
import sh.rikka.client.render.skin.Skins;
import sh.rikka.client.game.combat.TargetTracker;
import sh.rikka.client.ui.hud.HudOverlays;
import sh.rikka.client.ui.RikkaUi;

public final class RikkaClient implements ClientModInitializer {
	public static final String MOD_ID = "rikka";
	public static final String NAME = "Rikka Client";
	public static final Logger LOGGER = LoggerFactory.getLogger(MOD_ID);

	private static final String MUSIC_FOLDER = "music";
	private static final String PROTOCOL_FOLDER = "protocol";
	private static final String CONTAINERS_FOLDER = "containers";
	private static final EventBus EVENTS = new EventBus(RikkaClient::onListenerFailure);
	private static final TargetTracker TARGETS = new TargetTracker();
	private static final Skins SKINS = new Skins();
	private static volatile @Nullable Services services;

	@Override
	public void onInitializeClient() {
		FabricLoader loader = FabricLoader.getInstance();
		ProtocolTranslator.start(loader.getConfigDir().resolve(MOD_ID).resolve(PROTOCOL_FOLDER));
		ModManager mods = new ModManager(EVENTS);
		ContainerMemory containers = new ContainerMemory(loader.getGameDir().resolve(MOD_ID).resolve(CONTAINERS_FOLDER), EVENTS);
		BuiltinMods.register(mods, containers);
		mods.lock();
		Preferences preferences = new Preferences();
		VanillaHud vanillaHud = new VanillaHud();
		ProfileManager profiles = ProfileManager.open(
			loader.getConfigDir().resolve(MOD_ID), mods, List.of(vanillaHud.profileSection()), preferences, EVENTS
		);
		MusicPlayer music = MusicPlayer.open(loader.getGameDir().resolve(MOD_ID).resolve(MUSIC_FOLDER), preferences, EVENTS, Minecraft.getInstance());
		EVENTS.subscribe(new ModKeybinds(mods));
		EVENTS.subscribe(new CombatTracker(EVENTS));
		EVENTS.subscribe(TARGETS);
		EVENTS.subscribe(SKINS);
		EVENTS.subscribe(new HudOverlays(mods));
		EVENTS.subscribe(new KeyPresses(new MenuKeys(preferences)));
		EVENTS.subscribe(new KeyPresses(new MusicKeys(preferences, music)));
		EVENTS.subscribe(new ServerProfiles(profiles));
		EVENTS.subscribe(new LegacyServerAnimations(mods.get(OldAnimationsMod.class)));
		Fidelity.subscribe(EVENTS);
		services = new Services(mods, preferences, profiles, music, vanillaHud, containers);
		LOGGER.info("{} initialized with profile {}", NAME, profiles.active());
	}

	public static EventBus events() {
		return EVENTS;
	}

	public static TargetTracker targets() {
		return TARGETS;
	}

	public static Skins skins() {
		return SKINS;
	}

	public static ModManager mods() {
		return requireServices().mods();
	}

	public static Preferences preferences() {
		return requireServices().preferences();
	}

	public static ProfileManager profiles() {
		return requireServices().profiles();
	}

	public static MusicPlayer music() {
		return requireServices().music();
	}

	public static VanillaHud vanillaHud() {
		return requireServices().vanillaHud();
	}

	public static void shutdown() {
		RikkaUi.shutdown();
		SKINS.close();
		Services current = services;
		if (current != null) {
			current.music().close();
			current.profiles().close();
			current.containers().close();
		}
		ProtocolTranslator.stop();
	}

	private static Services requireServices() {
		Services current = services;
		if (current == null) {
			throw new IllegalStateException(NAME + " is not initialized");
		}
		return current;
	}

	private static void onListenerFailure(Object owner, Event event, Exception failure) {
		if (!(owner instanceof Mod mod)) {
			throw new IllegalStateException("listener failed on " + event.getClass().getName(), failure);
		}
		LOGGER.error("{} failed on {} and is disabled", mod.id(), event.getClass().getName(), failure);
		Minecraft minecraft = Minecraft.getInstance();
		if (minecraft.isSameThread()) {
			mod.setEnabled(false);
		} else {
			minecraft.execute(() -> mod.setEnabled(false));
		}
	}

	private record Services(
		ModManager mods, Preferences preferences, ProfileManager profiles, MusicPlayer music, VanillaHud vanillaHud, ContainerMemory containers
	) {
	}
}
