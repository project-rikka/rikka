package sh.rikka.client.mods;

import sh.rikka.client.core.mod.ModManager;
import sh.rikka.client.core.mod.SimpleHudMod;
import sh.rikka.client.mods.animation.OldAnimationsMod;
import sh.rikka.client.mods.boost.BoostMod;
import sh.rikka.client.mods.camera.FreeLookMod;
import sh.rikka.client.mods.camera.TapLookMod;
import sh.rikka.client.mods.camera.ZoomMod;
import sh.rikka.client.mods.colorsaturation.ColorSaturationMod;
import sh.rikka.client.mods.hud.panel.ArmorStatusMod;
import sh.rikka.client.mods.hud.text.ClockMod;
import sh.rikka.client.mods.hud.text.ComboCounterMod;
import sh.rikka.client.mods.hud.panel.CompassMod;
import sh.rikka.client.mods.hud.text.CoordsMod;
import sh.rikka.client.mods.hud.text.CpsDisplayMod;
import sh.rikka.client.mods.hud.text.DayCounterMod;
import sh.rikka.client.mods.hud.text.FpsDisplayMod;
import sh.rikka.client.mods.hud.text.GameModeDisplayMod;
import sh.rikka.client.mods.hud.text.HealthDisplayMod;
import sh.rikka.client.mods.hud.panel.InventoryDisplayMod;
import sh.rikka.client.mods.hud.text.JumpResetIndicatorMod;
import sh.rikka.client.mods.hud.panel.KeystrokesMod;
import sh.rikka.client.mods.hud.text.MemoryUsageMod;
import sh.rikka.client.mods.hud.panel.MouseStrokesMod;
import sh.rikka.client.mods.hud.panel.MusicInfoMod;
import sh.rikka.client.mods.hud.text.NameDisplayMod;
import sh.rikka.client.mods.hud.panel.PackDisplayMod;
import sh.rikka.client.mods.hud.text.PingDisplayMod;
import sh.rikka.client.mods.hud.text.PlayerCounterMod;
import sh.rikka.client.mods.hud.text.ReachDisplayMod;
import sh.rikka.client.mods.hud.text.ServerAddressMod;
import sh.rikka.client.mods.hud.text.SpeedometerMod;
import sh.rikka.client.mods.hud.text.StopwatchMod;
import sh.rikka.client.mods.hud.panel.TargetInfoMod;
import sh.rikka.client.mods.hud.text.WeatherDisplayMod;
import sh.rikka.client.mods.item.ItemPhysicsMod;
import sh.rikka.client.mods.item.Items2DMod;
import sh.rikka.client.mods.mechanic.HitDelayFixMod;
import sh.rikka.client.mods.mechanic.NoJumpDelayMod;
import sh.rikka.client.mods.mechanic.SnapTapMod;
import sh.rikka.client.mods.minimap.MinimapMod;
import sh.rikka.client.mods.motionblur.MotionBlurMod;
import sh.rikka.client.mods.potion.PotionStatusMod;
import sh.rikka.client.mods.privacy.StreamerModeMod;
import sh.rikka.client.mods.quickswitch.QuickSwitchMod;
import sh.rikka.client.mods.rearview.RearviewMod;
import sh.rikka.client.mods.subtitles.SoundSubtitlesMod;
import sh.rikka.client.mods.translate.ChatTranslateMod;
import sh.rikka.client.mods.visual.BloodParticleMod;
import sh.rikka.client.mods.visual.ChunkBordersMod;
import sh.rikka.client.mods.visual.CrosshairMod;
import sh.rikka.client.mods.visual.ForceMainHandMod;
import sh.rikka.client.mods.visual.FullbrightMod;
import sh.rikka.client.mods.visual.HitColorMod;
import sh.rikka.client.mods.visual.ParticlesMod;
import sh.rikka.client.mods.visual.ProjectileTrailMod;
import sh.rikka.client.mods.visual.TargetIndicatorMod;
import sh.rikka.client.mods.visual.TimeChangerMod;
import sh.rikka.client.mods.visual.TntTimerMod;
import sh.rikka.client.mods.weather.WeatherChangerMod;
import sh.rikka.client.core.setting.Anchor;
import sh.rikka.client.core.setting.ScreenPosition;

public final class BuiltinMods {
	private static final double MARGIN = 4.0;
	private static final double ROW_HEIGHT = SimpleHudMod.HEIGHT + MARGIN;
	private static final double MOUSE_STROKES_LEFT = 116.0;
	private static final double TARGET_INFO_BELOW_CENTER = 64.0;
	private static final double ARMOR_STATUS_ABOVE_BOTTOM = 64.0;

	private BuiltinMods() {
	}

	public static void register(ModManager mods) {
		mods.register(new OldAnimationsMod());
		mods.register(new ForceMainHandMod());
		mods.register(new FullbrightMod());
		mods.register(new TimeChangerMod());
		mods.register(new WeatherChangerMod());
		mods.register(new ColorSaturationMod());
		mods.register(new MotionBlurMod());
		mods.register(new CrosshairMod());
		mods.register(new HitColorMod());
		mods.register(new TargetIndicatorMod());
		mods.register(new TntTimerMod());
		mods.register(new ChunkBordersMod());
		mods.register(new ItemPhysicsMod());
		mods.register(new Items2DMod());
		mods.register(new ParticlesMod());
		mods.register(new BloodParticleMod());
		mods.register(new ProjectileTrailMod());
		mods.register(new FreeLookMod());
		mods.register(new TapLookMod());
		mods.register(new ZoomMod());
		mods.register(new ChatTranslateMod());
		mods.register(new HitDelayFixMod());
		mods.register(new NoJumpDelayMod());
		mods.register(new SnapTapMod());
		mods.register(new QuickSwitchMod());
		mods.register(new StreamerModeMod());
		mods.register(new BoostMod());
		mods.register(new FpsDisplayMod(left(0)));
		mods.register(new PingDisplayMod(left(1)));
		mods.register(new CpsDisplayMod(left(2)));
		mods.register(new ReachDisplayMod(left(3)));
		mods.register(new ComboCounterMod(left(4)));
		mods.register(new SpeedometerMod(left(5)));
		mods.register(new JumpResetIndicatorMod(left(6)));
		mods.register(new CoordsMod(left(7)));
		mods.register(new ClockMod(right(0)));
		mods.register(new DayCounterMod(right(1)));
		mods.register(new WeatherDisplayMod(right(2)));
		mods.register(new PlayerCounterMod(right(3)));
		mods.register(new ServerAddressMod(right(4)));
		mods.register(new StopwatchMod(right(5)));
		mods.register(new MemoryUsageMod(right(6)));
		mods.register(new GameModeDisplayMod(right(7)));
		mods.register(new NameDisplayMod(right(8)));
		mods.register(new HealthDisplayMod(right(9)));
		mods.register(new PotionStatusMod(right(10)));
		mods.register(new MinimapMod(new ScreenPosition(Anchor.TOP_RIGHT, -MARGIN, MARGIN)));
		mods.register(new RearviewMod(new ScreenPosition(Anchor.TOP_RIGHT, -MARGIN, MARGIN)));
		mods.register(new KeystrokesMod(new ScreenPosition(Anchor.CENTER_LEFT, MARGIN, 0.0)));
		mods.register(new MouseStrokesMod(new ScreenPosition(Anchor.CENTER_LEFT, MOUSE_STROKES_LEFT, 0.0)));
		mods.register(new TargetInfoMod(new ScreenPosition(Anchor.CENTER, 0.0, TARGET_INFO_BELOW_CENTER)));
		mods.register(new InventoryDisplayMod(new ScreenPosition(Anchor.BOTTOM_RIGHT, -MARGIN, -MARGIN)));
		mods.register(new ArmorStatusMod(new ScreenPosition(Anchor.BOTTOM_LEFT, MARGIN, -ARMOR_STATUS_ABOVE_BOTTOM)));
		mods.register(new PackDisplayMod(new ScreenPosition(Anchor.BOTTOM_LEFT, MARGIN, -MARGIN)));
		mods.register(new MusicInfoMod(left(8)));
		mods.register(new CompassMod(new ScreenPosition(Anchor.TOP_CENTER, 0.0, MARGIN)));
		mods.register(new SoundSubtitlesMod(new ScreenPosition(Anchor.CENTER_RIGHT, -MARGIN, 0.0)));
	}

	private static ScreenPosition left(int row) {
		return new ScreenPosition(Anchor.TOP_LEFT, MARGIN, MARGIN + row * ROW_HEIGHT);
	}

	private static ScreenPosition right(int row) {
		return new ScreenPosition(Anchor.TOP_RIGHT, -MARGIN, MARGIN + row * ROW_HEIGHT);
	}
}
