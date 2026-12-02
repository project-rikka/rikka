package sh.rikka.client.mixin.fidelity.combat;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import com.llamalad7.mixinextras.injector.v2.WrapWithCondition;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.llamalad7.mixinextras.sugar.Local;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.util.Objects;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.client.multiplayer.MultiPlayerGameMode;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.game.ServerboundMovePlayerPacket;
import net.minecraft.network.protocol.game.ServerboundPlayerActionPacket;
import net.minecraft.network.protocol.game.ServerboundUseItemPacket;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.GameType;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.LevelEvent;
import net.minecraft.world.phys.BlockHitResult;
import net.minecraft.world.phys.Vec3;
import org.apache.commons.lang3.mutable.MutableObject;
import org.objectweb.asm.Opcodes;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.fidelity.combat.BlockBreakAcknowledgements;
import sh.rikka.client.fidelity.combat.LegacyEntityInteraction;
import sh.rikka.client.fidelity.combat.LegacyItemUseOn;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(MultiPlayerGameMode.class)
abstract class MultiPlayerGameModeMixin {
	@Shadow
	@Final
	private Minecraft minecraft;

	@Shadow
	@Final
	private ClientPacketListener connection;

	@Shadow
	private BlockPos destroyBlockPos;

	@Shadow
	private boolean isDestroying;

	@Shadow
	private GameType localPlayerMode;

	@Unique
	private boolean rikka$concludedEarly;

	@Unique
	private int rikka$useOnSequence;

	@ModifyExpressionValue(method = "stopDestroyBlock", at = @At(value = "FIELD", target = "Lnet/minecraft/client/multiplayer/MultiPlayerGameMode;isDestroying:Z", opcode = Opcodes.GETFIELD))
	private boolean rikka$resetWhenIdle(boolean destroying) {
		return destroying || ServerVersion.atMost(ProtocolVersion.v1_7_6);
	}

	@WrapWithCondition(method = "stopDestroyBlock", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/multiplayer/ClientPacketListener;send(Lnet/minecraft/network/protocol/Packet;)V"))
	private boolean rikka$abortOnlyWhileDestroying(ClientPacketListener connection, Packet<?> packet) {
		return this.isDestroying;
	}

	@WrapWithCondition(method = "stopDestroyBlock", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/LocalPlayer;resetAttackStrengthTicker()V"))
	private boolean rikka$resetStrengthOnlyWhileDestroying(LocalPlayer player) {
		return this.isDestroying;
	}

	@ModifyExpressionValue(method = {"startDestroyBlock", "stopDestroyBlock", "continueDestroyBlock"}, at = @At(value = "NEW", target = "(Lnet/minecraft/network/protocol/game/ServerboundPlayerActionPacket$Action;Lnet/minecraft/core/BlockPos;Lnet/minecraft/core/Direction;)Lnet/minecraft/network/protocol/game/ServerboundPlayerActionPacket;"))
	private ServerboundPlayerActionPacket rikka$trackDigging(ServerboundPlayerActionPacket packet) {
		if (BlockBreakAcknowledgements.isTracked()) {
			BlockBreakAcknowledgements.track(packet);
		}
		return packet;
	}

	@ModifyExpressionValue(
		method = {"lambda$startDestroyBlock$0", "lambda$startDestroyBlock$1", "lambda$continueDestroyBlock$0", "lambda$continueDestroyBlock$1"},
		at = @At(value = "NEW", target = "(Lnet/minecraft/network/protocol/game/ServerboundPlayerActionPacket$Action;Lnet/minecraft/core/BlockPos;Lnet/minecraft/core/Direction;I)Lnet/minecraft/network/protocol/game/ServerboundPlayerActionPacket;")
	)
	private ServerboundPlayerActionPacket rikka$trackPredictedDigging(ServerboundPlayerActionPacket packet) {
		if (BlockBreakAcknowledgements.isTracked()) {
			BlockBreakAcknowledgements.track(packet);
		}
		return packet;
	}

	@WrapOperation(
		method = {"lambda$startDestroyBlock$0", "lambda$continueDestroyBlock$0"},
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/multiplayer/MultiPlayerGameMode;destroyBlock(Lnet/minecraft/core/BlockPos;)Z")
	)
	private boolean rikka$extinguishBeforeDestroying(MultiPlayerGameMode gameMode, BlockPos pos, Operation<Boolean> original, @Local(argsOnly = true) Direction direction) {
		if (ServerVersion.atMost(ProtocolVersion.v1_15_2) && this.rikka$extinguishFire(pos.relative(direction))) {
			return false;
		}
		return original.call(gameMode, pos);
	}

	@WrapWithCondition(method = "lambda$startDestroyBlock$1", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/multiplayer/ClientLevel;addBreakingBlockEffects(Lnet/minecraft/core/BlockPos;Lnet/minecraft/core/Direction;Z)V"))
	private boolean rikka$breakingEffectsOnlyWhileContinuing(ClientLevel level, BlockPos pos, Direction direction, boolean playSound) {
		return !ServerVersion.isTranslated();
	}

	@Inject(method = "destroyBlock", at = @At("TAIL"))
	private void rikka$forgetDestroyedBlock(BlockPos pos, CallbackInfoReturnable<Boolean> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_14_3)) {
			this.destroyBlockPos = new BlockPos(this.destroyBlockPos.getX(), -1, this.destroyBlockPos.getZ());
		}
	}

	@WrapWithCondition(method = "attack", at = @At(value = "FIELD", target = "Lnet/minecraft/client/multiplayer/MultiPlayerGameMode;destroyDelay:I", opcode = Opcodes.PUTFIELD))
	private boolean rikka$noDestroyDelayAfterAttack(MultiPlayerGameMode gameMode, int delay) {
		return !ServerVersion.isTranslated();
	}

	@WrapWithCondition(method = "startPrediction", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/multiplayer/ClientPacketListener;send(Lnet/minecraft/network/protocol/Packet;)V"))
	private boolean rikka$sendUnlessConcluded(ClientPacketListener connection, Packet<?> packet) {
		if (this.rikka$concludedEarly) {
			this.rikka$concludedEarly = false;
			return false;
		}
		return true;
	}

	@WrapWithCondition(method = "attack", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/player/Player;attack(Lnet/minecraft/world/entity/Entity;)V"))
	private boolean rikka$spectatorsHitNothing(Player player, Entity entity) {
		return !this.rikka$spectatingLegacyServer();
	}

	@WrapWithCondition(method = "attack", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/player/Player;resetAttackStrengthTicker()V"))
	private boolean rikka$spectatorsKeepAttackStrength(Player player) {
		return !this.rikka$spectatingLegacyServer();
	}

	@Inject(method = {"attack", "spectate"}, at = @At(value = "INVOKE", target = "Lnet/minecraft/client/multiplayer/ClientPacketListener;send(Lnet/minecraft/network/protocol/Packet;)V"))
	private void rikka$secondaryActionWithAttack(CallbackInfo callback) {
		LegacyEntityInteraction.sendSecondaryActionWithAttack(this.minecraft.player);
	}

	@WrapWithCondition(method = "interact", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/multiplayer/ClientPacketListener;send(Lnet/minecraft/network/protocol/Packet;)V"))
	private boolean rikka$legacyInteractSequence(
		ClientPacketListener connection,
		Packet<?> packet,
		@Local(argsOnly = true) Player player,
		@Local(argsOnly = true) Entity entity,
		@Local(argsOnly = true) InteractionHand hand,
		@Local Vec3 location
	) {
		if (!LegacyEntityInteraction.isEmulated()) {
			return true;
		}
		LegacyEntityInteraction.send(player, entity, hand, location, this.localPlayerMode);
		return false;
	}

	@ModifyReturnValue(method = "interact", at = @At("RETURN"))
	private InteractionResult rikka$consumedAtInteractAt(
		InteractionResult result,
		@Local(argsOnly = true) Player player,
		@Local(argsOnly = true) Entity entity,
		@Local(argsOnly = true) InteractionHand hand
	) {
		if (result.consumesAction() || !ServerVersion.atMost(ProtocolVersion.v1_10) || !LegacyEntityInteraction.endsAtInteractAt(player, entity, hand, this.localPlayerMode)) {
			return result;
		}
		return InteractionResult.CONSUME;
	}

	@Inject(method = "useItem", at = @At("HEAD"), cancellable = true)
	private void rikka$noOffhandUse(Player player, InteractionHand hand, CallbackInfoReturnable<InteractionResult> callback) {
		if (hand == InteractionHand.OFF_HAND && ServerVersion.atMost(ProtocolVersion.v1_8)) {
			callback.setReturnValue(InteractionResult.PASS);
		}
	}

	@Inject(method = "useItem", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/multiplayer/MultiPlayerGameMode;ensureHasSentCarriedItem()V", shift = At.Shift.AFTER))
	private void rikka$sendPositionBeforeUse(Player player, InteractionHand hand, CallbackInfoReturnable<InteractionResult> callback) {
		if (ServerVersion.between(ProtocolVersion.v1_17, ProtocolVersion.v1_20_5)) {
			this.connection.send(new ServerboundMovePlayerPacket.PosRot(player.getX(), player.getY(), player.getZ(), player.getYRot(), player.getXRot(), player.onGround(), player.horizontalCollision));
		}
	}

	@Inject(method = "lambda$useItem$0", at = @At("HEAD"))
	private void rikka$sendUseBeforePredicting(InteractionHand hand, Player player, MutableObject<InteractionResult> result, int sequence, CallbackInfoReturnable<Packet<?>> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_18_2)) {
			this.connection.send(new ServerboundUseItemPacket(hand, sequence, player.getYRot(), player.getXRot()));
			this.rikka$concludedEarly = true;
		}
	}

	@WrapOperation(method = "lambda$useItem$0", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/item/ItemStack;use(Lnet/minecraft/world/level/Level;Lnet/minecraft/world/entity/player/Player;Lnet/minecraft/world/InteractionHand;)Lnet/minecraft/world/InteractionResult;"))
	private InteractionResult rikka$acceptOnlyChangedStacks(ItemStack stack, Level level, Player player, InteractionHand hand, Operation<InteractionResult> original) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_8)) {
			return original.call(stack, level, player, hand);
		}
		int count = stack.getCount();
		InteractionResult result = original.call(stack, level, player, hand);
		ItemStack output = result instanceof InteractionResult.Success success
			? Objects.requireNonNullElseGet(success.heldItemTransformedTo(), () -> player.getItemInHand(hand))
			: player.getItemInHand(hand);
		boolean accepted = !output.isEmpty() && (output != stack || output.getCount() != count);
		if (result.consumesAction() == accepted) {
			return result;
		}
		return accepted ? InteractionResult.SUCCESS.heldItemTransformedTo(output) : InteractionResult.PASS;
	}

	@Inject(method = "useItemOn", at = @At("HEAD"), cancellable = true)
	private void rikka$noOffhandPlacement(LocalPlayer player, InteractionHand hand, BlockHitResult hit, CallbackInfoReturnable<InteractionResult> callback) {
		if (hand == InteractionHand.OFF_HAND && ServerVersion.atMost(ProtocolVersion.v1_8)) {
			callback.setReturnValue(InteractionResult.PASS);
		}
	}

	@Inject(method = "lambda$useItemOn$0", at = @At("HEAD"))
	private void rikka$rememberUseOnSequence(MutableObject<InteractionResult> result, LocalPlayer player, InteractionHand hand, BlockHitResult hit, int sequence, CallbackInfoReturnable<Packet<?>> callback) {
		this.rikka$useOnSequence = sequence;
	}

	@Inject(method = "performUseItemOn", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/item/ItemStack;isEmpty()Z", ordinal = 2), cancellable = true)
	private void rikka$useOnAsLegacyClient(LocalPlayer player, InteractionHand hand, BlockHitResult hit, CallbackInfoReturnable<InteractionResult> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_12_2)) {
			InteractionResult result = LegacyItemUseOn.perform(this.connection, player, hand, hit, this.rikka$useOnSequence, this.localPlayerMode.isCreative());
			this.rikka$concludedEarly = true;
			callback.setReturnValue(result);
		}
	}

	@ModifyExpressionValue(method = "performUseItemOn", at = @At(value = "FIELD", target = "Lnet/minecraft/world/InteractionResult;CONSUME:Lnet/minecraft/world/InteractionResult$Success;", opcode = Opcodes.GETSTATIC))
	private InteractionResult.Success rikka$spectatorSwings(InteractionResult.Success result) {
		return ServerVersion.atMost(ProtocolVersion.v1_21) ? InteractionResult.SUCCESS : result;
	}

	@WrapWithCondition(method = "performUseItemOn", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/LocalPlayer;setItemInHand(Lnet/minecraft/world/InteractionHand;Lnet/minecraft/world/item/ItemStack;)V"))
	private boolean rikka$awaitTransformedItem(LocalPlayer player, InteractionHand hand, ItemStack stack) {
		return !ServerVersion.isTranslated();
	}

	@Unique
	private boolean rikka$spectatingLegacyServer() {
		return this.localPlayerMode == GameType.SPECTATOR && ServerVersion.atMost(ProtocolVersion.v1_21_11);
	}

	@Unique
	private boolean rikka$extinguishFire(BlockPos pos) {
		ClientLevel level = this.minecraft.level;
		if (!level.getBlockState(pos).is(Blocks.FIRE)) {
			return false;
		}
		level.levelEvent(this.minecraft.player, LevelEvent.SOUND_EXTINGUISH_FIRE, pos, 0);
		level.removeBlock(pos, false);
		return true;
	}
}
