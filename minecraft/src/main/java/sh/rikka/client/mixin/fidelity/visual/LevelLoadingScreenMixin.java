package sh.rikka.client.mixin.fidelity.visual;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.LevelLoadingScreen;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.core.BlockPos;
import net.minecraft.network.chat.Component;
import net.minecraft.network.protocol.common.ServerboundKeepAlivePacket;
import net.minecraft.util.Util;
import net.minecraft.client.player.LocalPlayer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.fidelity.visual.LegacyDirtBackground;
import sh.rikka.client.fidelity.visual.LoadingScreenReady;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(LevelLoadingScreen.class)
abstract class LevelLoadingScreenMixin extends Screen implements LoadingScreenReady {
	private static final long TIMEOUT_MILLIS = 30000L;
	private static final long SETTLE_MILLIS = 2000L;
	private static final int KEEP_ALIVE_INTERVAL_TICKS = 20;
	private static final long KEEP_ALIVE_ID = 0L;

	@Unique
	private final long rikka$startedAt = Util.getMillis();

	@Unique
	private int rikka$ticks;

	@Unique
	private boolean rikka$ready;

	@Unique
	private boolean rikka$closeOnNextTick;

	private LevelLoadingScreenMixin(Component title) {
		super(title);
	}

	@Inject(method = "tick", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyClose(CallbackInfo callback) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_20_2)) {
			return;
		}

		callback.cancel();
		if (ServerVersion.atMost(ProtocolVersion.v1_18)) {
			this.rikka$closeWhenPositioned();
		} else {
			this.rikka$closeWhenChunkVisible();
		}
	}

	@Inject(method = "extractBackground", at = @At("HEAD"), cancellable = true)
	private void rikka$dirtBackground(GuiGraphicsExtractor graphics, int mouseX, int mouseY, float partialTick, CallbackInfo callback) {
		if (LegacyDirtBackground.applies()) {
			LegacyDirtBackground.extract(graphics, this.width, this.height);
			callback.cancel();
		}
	}

	@Override
	public void rikka$setReady() {
		this.rikka$ready = true;
	}

	@Unique
	private void rikka$closeWhenPositioned() {
		if (this.rikka$ready) {
			this.onClose();
		}

		if (ServerVersion.atMost(ProtocolVersion.v1_12_1)) {
			this.rikka$ticks++;
			if (this.rikka$ticks % KEEP_ALIVE_INTERVAL_TICKS == 0 && this.minecraft.getConnection() != null) {
				this.minecraft.getConnection().send(new ServerboundKeepAlivePacket(KEEP_ALIVE_ID));
			}
		}
	}

	@Unique
	private void rikka$closeWhenChunkVisible() {
		long now = Util.getMillis();
		if (now > this.rikka$startedAt + TIMEOUT_MILLIS) {
			this.onClose();
		} else if (this.rikka$closeOnNextTick) {
			LocalPlayer player = this.minecraft.player;
			if (player == null) {
				return;
			}

			BlockPos position = player.blockPosition();
			boolean outsideLevel = this.minecraft.level != null && this.minecraft.level.isOutsideBuildHeight(position.getY());
			long fadeMillis = Util.toMillis(this.minecraft.options.chunkSectionFadeInTime().get());
			if (outsideLevel
				|| this.minecraft.levelRenderer.isSectionCompiledAndVisible(position, fadeMillis)
				|| player.isSpectator()
				|| !player.isAlive()) {
				this.onClose();
			}
		} else if (ServerVersion.atMost(ProtocolVersion.v1_19_1)) {
			this.rikka$closeOnNextTick = this.rikka$ready || now > this.rikka$startedAt + SETTLE_MILLIS;
		} else {
			this.rikka$closeOnNextTick = this.rikka$ready;
		}
	}
}
