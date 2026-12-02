package sh.rikka.client.mixin.fidelity.movement;

import com.llamalad7.mixinextras.expression.Definition;
import com.llamalad7.mixinextras.expression.Expression;
import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.llamalad7.mixinextras.sugar.Local;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.util.OptionalInt;
import net.minecraft.client.ClientRecipeBook;
import net.minecraft.client.Minecraft;
import net.minecraft.client.player.ItemActivation;
import net.minecraft.stats.StatsCounter;
import net.minecraft.client.multiplayer.ClientCommonPacketListenerImpl;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.client.multiplayer.CommonListenerCookie;
import net.minecraft.client.multiplayer.MultiPlayerGameMode;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.core.BlockPos;
import net.minecraft.network.Connection;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.game.ClientboundOpenSignEditorPacket;
import net.minecraft.network.protocol.game.ClientboundPlayerPositionPacket;
import net.minecraft.network.protocol.game.ClientboundTeleportEntityPacket;
import net.minecraft.network.protocol.game.ServerboundAcceptTeleportationPacket;
import net.minecraft.network.protocol.game.ServerboundMovePlayerPacket;
import net.minecraft.network.protocol.game.VecDeltaCodec;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.LinearInterpolationHandler;
import net.minecraft.world.entity.PositionPath;
import net.minecraft.world.entity.ai.attributes.AttributeMap;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.entity.vehicle.boat.AbstractBoat;
import net.minecraft.world.level.block.entity.SignBlockEntity;
import net.minecraft.world.phys.Vec3;
import org.jspecify.annotations.Nullable;
import org.slf4j.Logger;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.fidelity.movement.LegacyBoat;
import sh.rikka.client.fidelity.movement.LegacyInputPackets;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(ClientPacketListener.class)
abstract class ClientPacketListenerMixin extends ClientCommonPacketListenerImpl {
	@Unique
	private static final double TINY_TELEPORT_HORIZONTAL = 0.03125;
	@Unique
	private static final double TINY_TELEPORT_VERTICAL = 0.015625;

	@Shadow
	private ClientLevel level;

	@Unique
	private @Nullable ServerboundAcceptTeleportationPacket rikka$deferredTeleportConfirmation;

	protected ClientPacketListenerMixin(Minecraft minecraft, Connection connection, CommonListenerCookie cookie) {
		super(minecraft, connection, cookie);
	}

	@Inject(method = "hasClientLoaded", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyAlwaysLoaded(CallbackInfoReturnable<Boolean> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_21_2)) {
			callback.setReturnValue(true);
		}
	}

	@WrapOperation(
		method = "handleEntityPositionSync",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/Entity;moveOrInterpolateTo(Lnet/minecraft/world/entity/PositionPath;FF)V")
	)
	private void rikka$legacyBoatTeleport(Entity entity, PositionPath position, float yRot, float xRot, Operation<Void> original) {
		if (entity instanceof LegacyBoat boat && ServerVersion.atMost(ProtocolVersion.v1_8)) {
			boat.rikka$teleportTo(position.endPosition(), yRot, xRot);
		} else {
			original.call(entity, position, yRot, xRot);
		}
	}

	@WrapOperation(
		method = "setValuesFromPositionPacket",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/Entity;moveOrInterpolateTo(Lnet/minecraft/world/phys/Vec3;FF)V")
	)
	private static void rikka$ignoreLegacyTinyTeleports(Entity entity, Vec3 position, float yRot, float xRot, Operation<Void> original) {
		boolean tiny = Math.abs(entity.getX() - position.x) < TINY_TELEPORT_HORIZONTAL
			&& Math.abs(entity.getY() - position.y) < TINY_TELEPORT_VERTICAL
			&& Math.abs(entity.getZ() - position.z) < TINY_TELEPORT_HORIZONTAL;
		if (!tiny || !ServerVersion.atMost(ProtocolVersion.v1_16_1)) {
			original.call(entity, position, yRot, xRot);
			return;
		}
		if (ServerVersion.atMost(ProtocolVersion.v1_15_2) && entity.getInterpolation() instanceof LinearInterpolationHandler interpolation) {
			interpolation.setInterpolationLength(0);
		}
		original.call(entity, entity.position(), yRot, xRot);
	}

	@Definition(id = "AbstractBoat", type = AbstractBoat.class)
	@Expression("? instanceof AbstractBoat")
	@ModifyExpressionValue(method = "handleSetEntityPassengersPacket", at = @At("MIXINEXTRAS:EXPRESSION"))
	private boolean rikka$noLegacyBoatFacingOnMount(boolean boat) {
		return boat && ServerVersion.newerThan(ProtocolVersion.v1_18);
	}

	@WrapOperation(method = "handleTeleportEntity", at = @At(value = "INVOKE", target = "Ljava/util/OptionalInt;isPresent()Z"))
	private boolean rikka$noLegacyRemovedVehicleTeleport(OptionalInt vehicleId, Operation<Boolean> original) {
		return ServerVersion.newerThan(ProtocolVersion.v1_21) && original.call(vehicleId);
	}

	@Inject(
		method = "handleTeleportEntity",
		at = @At(
			value = "INVOKE",
			target = "Lnet/minecraft/client/multiplayer/ClientPacketListener;setValuesFromPositionPacket(Lnet/minecraft/world/entity/PositionMoveRotation;Ljava/util/Set;Lnet/minecraft/world/entity/Entity;Z)Z",
			shift = At.Shift.AFTER,
			ordinal = 0
		)
	)
	private void rikka$confirmRemovedVehicleTeleport(ClientboundTeleportEntityPacket packet, CallbackInfo callback) {
		if (ServerVersion.atMost(ProtocolVersion.v26_2)) {
			LocalPlayer player = this.minecraft.player;
			this.send(new ServerboundMovePlayerPacket.PosRot(player.getX(), player.getY(), player.getZ(), player.getYRot(), player.getXRot(), false, false));
		}
	}

	@WrapOperation(method = "handleMovePlayer", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/player/Player;isPassenger()Z"))
	private boolean rikka$legacyTeleportWhileRiding(Player player, Operation<Boolean> original) {
		return ServerVersion.newerThan(ProtocolVersion.v1_21) && original.call(player);
	}

	@WrapOperation(method = "handleMovePlayer", at = @At(value = "INVOKE", target = "Lnet/minecraft/network/Connection;send(Lnet/minecraft/network/protocol/Packet;)V", ordinal = 0))
	private void rikka$deferTeleportConfirmation(Connection connection, Packet<?> packet, Operation<Void> original) {
		if (ServerVersion.current() == ProtocolVersion.v1_21_2 && packet instanceof ServerboundAcceptTeleportationPacket confirmation) {
			this.rikka$deferredTeleportConfirmation = confirmation;
		} else {
			original.call(connection, packet);
		}
	}

	@Inject(method = "handleMovePlayer", at = @At("RETURN"))
	private void rikka$sendDeferredTeleportConfirmation(ClientboundPlayerPositionPacket packet, CallbackInfo callback) {
		ServerboundAcceptTeleportationPacket confirmation = this.rikka$deferredTeleportConfirmation;
		if (confirmation == null) {
			return;
		}
		this.rikka$deferredTeleportConfirmation = null;
		this.connection.send(
			new ServerboundMovePlayerPacket.PosRot(confirmation.x(), confirmation.y(), confirmation.z(), confirmation.yRot(), confirmation.xRot(), false, false)
		);
		LegacyInputPackets.sendTeleportConfirmation(confirmation.id());
	}

	@WrapOperation(method = "handleMovePlayer", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/multiplayer/MultiPlayerGameMode;stopDestroyBlock()V"))
	private void rikka$keepLegacyDestroyingOnTeleport(MultiPlayerGameMode gameMode, Operation<Void> original) {
		if (ServerVersion.atLeast(ProtocolVersion.v26_3)) {
			original.call(gameMode);
		}
	}

	@WrapOperation(
		method = "handleOpenSignEditor",
		at = @At(value = "INVOKE", target = "Lorg/slf4j/Logger;warn(Ljava/lang/String;Ljava/lang/Object;Ljava/lang/Object;)V", remap = false)
	)
	private void rikka$legacyEmptySignEditor(
		Logger logger,
		String format,
		Object blockEntity,
		Object position,
		Operation<Void> original,
		@Local(argsOnly = true) ClientboundOpenSignEditorPacket packet
	) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_21)) {
			original.call(logger, format, blockEntity, position);
			return;
		}
		BlockPos pos = packet.pos();
		SignBlockEntity sign = new SignBlockEntity(pos, this.level.getBlockState(pos));
		sign.setLevel(this.level);
		this.minecraft.player.openTextEdit(sign, packet.slot());
	}

	@WrapOperation(
		method = "handleRespawn",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/ai/attributes/AttributeMap;assignBaseValues(Lnet/minecraft/world/entity/ai/attributes/AttributeMap;)V")
	)
	private void rikka$noLegacyAttributeCarryOver(AttributeMap attributes, AttributeMap previous, Operation<Void> original) {
		if (ServerVersion.atLeast(ProtocolVersion.v1_21)) {
			original.call(attributes, previous);
		}
	}

	@WrapOperation(
		method = "handleRespawn",
		at = @At(
			value = "INVOKE",
			target = "Lnet/minecraft/client/multiplayer/MultiPlayerGameMode;createPlayer(Lnet/minecraft/client/multiplayer/ClientLevel;Lnet/minecraft/stats/StatsCounter;Lnet/minecraft/client/ClientRecipeBook;Lnet/minecraft/client/player/ItemActivation;)Lnet/minecraft/client/player/LocalPlayer;"
		)
	)
	private LocalPlayer rikka$legacyRespawnKeepsActions(
		MultiPlayerGameMode gameMode,
		ClientLevel level,
		StatsCounter stats,
		ClientRecipeBook recipeBook,
		ItemActivation itemActivation,
		Operation<LocalPlayer> original,
		@Local(name = "oldPlayer") LocalPlayer oldPlayer
	) {
		if (ServerVersion.between(ProtocolVersion.v1_14, ProtocolVersion.v1_16_4)) {
			return gameMode.createPlayer(level, stats, recipeBook, oldPlayer.getLastSentInput(), oldPlayer.isSprinting(), itemActivation);
		}
		return original.call(gameMode, level, stats, recipeBook, itemActivation);
	}

	@WrapOperation(method = "handleMoveVehicle", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/phys/Vec3;distanceTo(Lnet/minecraft/world/phys/Vec3;)D"))
	private double rikka$legacyAlwaysSnapVehicle(Vec3 target, Vec3 current, Operation<Double> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_21_2) ? Double.MAX_VALUE : original.call(target, current);
	}

	@WrapOperation(
		method = "handleMoveEntity",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/network/protocol/game/VecDeltaCodec;setBase(Lnet/minecraft/world/phys/Vec3;)V", ordinal = 0)
	)
	private void rikka$noLegacyLocalEntityBase(VecDeltaCodec codec, Vec3 base, Operation<Void> original) {
		if (ServerVersion.atLeast(ProtocolVersion.v1_21_2)) {
			original.call(codec, base);
		}
	}
}
