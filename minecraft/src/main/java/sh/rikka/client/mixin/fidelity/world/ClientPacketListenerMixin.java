package sh.rikka.client.mixin.fidelity.world;

import com.llamalad7.mixinextras.injector.v2.WrapWithCondition;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.llamalad7.mixinextras.sugar.Local;
import com.mojang.brigadier.ParseResults;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.time.Instant;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.screens.LevelLoadingScreen;
import net.minecraft.client.gui.screens.inventory.BookViewScreen;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.client.multiplayer.CommonListenerCookie;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.commands.arguments.ArgumentSignatures;
import net.minecraft.network.Connection;
import net.minecraft.network.chat.LastSeenMessagesTracker;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.game.ClientboundSetChunkCacheRadiusPacket;
import net.minecraft.network.protocol.game.ClientboundSetSimulationDistancePacket;
import net.minecraft.network.protocol.game.ServerboundChatCommandSignedPacket;
import net.minecraft.client.multiplayer.PlayerInfo;
import net.minecraft.resources.ResourceKey;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import net.minecraft.world.level.GameType;
import net.minecraft.world.level.Level;
import org.jspecify.annotations.Nullable;
import org.slf4j.Logger;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Mutable;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.fidelity.world.EntityAuthority;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(ClientPacketListener.class)
abstract class ClientPacketListenerMixin {
	private static final long UNSALTED = 0L;

	@Shadow
	@Final
	@Mutable
	private Set<PlayerInfo> listedPlayers;

	@Shadow
	private LastSeenMessagesTracker lastSeenMessages;

	@Shadow
	public abstract void handleSetSimulationDistance(ClientboundSetSimulationDistancePacket packet);

	@Inject(method = "<init>", at = @At("RETURN"))
	private void rikka$keepPlayerListOrder(Minecraft minecraft, Connection connection, CommonListenerCookie cookie, CallbackInfo callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_19_1)) {
			this.listedPlayers = new LinkedHashSet<>();
		}
	}

	@WrapOperation(
		method = "handleLogin",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/multiplayer/ClientPacketListener;enforcesSecureChat()Z")
	)
	private boolean rikka$skipSecureChatWarning(ClientPacketListener listener, Operation<Boolean> original) {
		return original.call(listener) || ServerVersion.atMost(ProtocolVersion.v1_19);
	}

	@Inject(method = "handleSetChunkCacheRadius", at = @At("RETURN"))
	private void rikka$emulateSimulationDistance(ClientboundSetChunkCacheRadiusPacket packet, CallbackInfo callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_17_1)) {
			this.handleSetSimulationDistance(new ClientboundSetSimulationDistancePacket(packet.getRadius()));
		}
	}

	@WrapWithCondition(
		method = "handlePlayerInfoUpdate",
		at = @At(value = "INVOKE", target = "Lorg/slf4j/Logger;warn(Ljava/lang/String;Ljava/lang/Object;Ljava/lang/Object;)V")
	)
	private boolean rikka$silenceUnknownPlayerEntry(Logger logger, String message, Object profileId, Object actions) {
		return ServerVersion.atLeast(ProtocolVersion.v1_19_3);
	}

	@WrapWithCondition(method = "initializeChatSession", at = @At(value = "INVOKE", target = "Lorg/slf4j/Logger;warn(Ljava/lang/String;Ljava/lang/Object;)V"))
	private boolean rikka$silenceMissingServicesKey(Logger logger, String message, Object name) {
		return ServerVersion.atLeast(ProtocolVersion.v1_19_4);
	}

	@WrapWithCondition(method = "handlePlayerChat", at = @At(value = "INVOKE", target = "Lorg/slf4j/Logger;error(Ljava/lang/String;Ljava/lang/Object;)V"))
	private boolean rikka$silenceUnknownChatSender(Logger logger, String message, Object argument) {
		return ServerVersion.atLeast(ProtocolVersion.v1_20_2);
	}

	@WrapWithCondition(
		method = "applyPlayerInfoUpdate",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/LocalPlayer;onGameModeChanged(Lnet/minecraft/world/level/GameType;)V")
	)
	private boolean rikka$keepVelocityOnGameModeChange(LocalPlayer player, GameType gameType) {
		return ServerVersion.atLeast(ProtocolVersion.v1_20);
	}

	@WrapOperation(
		method = {"handleEntityPositionSync", "handleMoveEntity"},
		at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/Entity;isLocalInstanceAuthoritative()Z")
	)
	private boolean rikka$letServerMoveEntities(Entity entity, Operation<Boolean> original) {
		return ServerVersion.isTranslated() ? EntityAuthority.isLocallyControlled(entity) : original.call(entity);
	}

	@WrapWithCondition(
		method = "handleRespawn",
		at = @At(
			value = "INVOKE",
			target = "Lnet/minecraft/client/multiplayer/ClientPacketListener;startWaitingForNewLevel(Lnet/minecraft/client/player/LocalPlayer;Lnet/minecraft/client/multiplayer/ClientLevel;Lnet/minecraft/client/gui/screens/LevelLoadingScreen$Reason;)V"
		)
	)
	private boolean rikka$waitOnlyOnDimensionChange(
		ClientPacketListener listener,
		LocalPlayer player,
		ClientLevel level,
		LevelLoadingScreen.Reason reason,
		@Local(ordinal = 0) ResourceKey<Level> dimension
	) {
		return ServerVersion.atLeast(ProtocolVersion.v1_20_3) || dimension != Minecraft.getInstance().player.level().dimension();
	}

	@WrapWithCondition(
		method = "handleConfigurationStart",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/multiplayer/ClientPacketListener;sendChatAcknowledgement()V")
	)
	private boolean rikka$acknowledgeChatOnReconfigure(ClientPacketListener listener) {
		return ServerVersion.atLeast(ProtocolVersion.v1_20_5);
	}

	@WrapOperation(
		method = "handleOpenBook",
		at = @At(
			value = "INVOKE",
			target = "Lnet/minecraft/client/gui/screens/inventory/BookViewScreen$BookAccess;fromItem(Lnet/minecraft/world/item/ItemStack;)Lnet/minecraft/client/gui/screens/inventory/BookViewScreen$BookAccess;"
		)
	)
	private BookViewScreen.@Nullable BookAccess rikka$openOnlyWrittenBooks(ItemStack stack, Operation<BookViewScreen.BookAccess> original) {
		return ServerVersion.atLeast(ProtocolVersion.v1_20_5) || stack.is(Items.WRITTEN_BOOK) ? original.call(stack) : null;
	}

	@WrapOperation(method = "sendCommand", at = @At(value = "INVOKE", target = "Ljava/util/List;isEmpty()Z"))
	private boolean rikka$alwaysSignCommands(List<?> arguments, Operation<Boolean> original) {
		return ServerVersion.newerThan(ProtocolVersion.v1_20_3) && original.call(arguments);
	}

	@WrapOperation(
		method = "sendUnattendedCommand",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/multiplayer/ClientPacketListener;send(Lnet/minecraft/network/protocol/Packet;)V")
	)
	private void rikka$signUnattendedCommand(
		ClientPacketListener listener, Packet<?> packet, Operation<Void> original, @Local(argsOnly = true) String command
	) {
		if (ServerVersion.atMost(ProtocolVersion.v1_20_3)) {
			listener.send(
				new ServerboundChatCommandSignedPacket(
					command, Instant.now(), UNSALTED, ArgumentSignatures.EMPTY, this.lastSeenMessages.generateAndApplyUpdate().update()
				)
			);
		} else {
			original.call(listener, packet);
		}
	}

	@WrapOperation(method = "verifyCommand", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/multiplayer/ClientPacketListener;isValidCommand(Lcom/mojang/brigadier/ParseResults;)Z"))
	private boolean rikka$neverConfirmCommands(ParseResults<?> parse, Operation<Boolean> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_21_5) || original.call(parse);
	}
}
