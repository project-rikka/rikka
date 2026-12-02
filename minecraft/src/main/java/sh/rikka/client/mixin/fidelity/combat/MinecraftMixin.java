package sh.rikka.client.mixin.fidelity.combat;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.llamalad7.mixinextras.injector.v2.WrapWithCondition;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.client.multiplayer.MultiPlayerGameMode;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.core.BlockPos;
import net.minecraft.network.protocol.Packet;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.item.component.SwingAnimation;
import net.minecraft.world.level.border.WorldBorder;
import net.minecraft.world.phys.HitResult;
import org.jspecify.annotations.Nullable;
import org.objectweb.asm.Opcodes;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.fidelity.combat.EmulatedPackets;
import sh.rikka.client.fidelity.combat.LegacyItemPick;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(Minecraft.class)
abstract class MinecraftMixin {
	@Shadow
	public @Nullable LocalPlayer player;

	@Shadow
	public @Nullable HitResult hitResult;

	@Shadow
	protected int missTime;

	@Shadow
	public @Nullable MultiPlayerGameMode gameMode;

	@ModifyExpressionValue(method = "tick", at = @At(value = "FIELD", target = "Lnet/minecraft/client/Minecraft;missTime:I", opcode = Opcodes.GETFIELD, ordinal = 0))
	private int rikka$keepMissTimeForKeybinds(int missTime) {
		return ServerVersion.atMost(ProtocolVersion.v1_12_2) ? 0 : missTime;
	}

	@Inject(method = "tick", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/Minecraft;handleKeybinds()V"))
	private void rikka$countMissTimeBeforeKeybinds(CallbackInfo callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_12_2) && this.missTime > 0) {
			this.missTime--;
		}
	}

	@Inject(method = "startAttack", at = @At(value = "FIELD", target = "Lnet/minecraft/client/Minecraft;hitResult:Lnet/minecraft/world/phys/HitResult;", opcode = Opcodes.GETFIELD, ordinal = 0))
	private void rikka$swingBeforeAttacking(CallbackInfoReturnable<Boolean> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_8)) {
			this.player.swing(InteractionHand.MAIN_HAND, this.player.getItemInHand(InteractionHand.MAIN_HAND).getAttackAnimation(), false);
		}
	}

	@WrapOperation(method = "startAttack", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/LocalPlayer;swing(Lnet/minecraft/world/InteractionHand;Lnet/minecraft/world/item/component/SwingAnimation;Z)Z"))
	private boolean rikka$swingAfterAttacking(LocalPlayer player, InteractionHand hand, SwingAnimation animation, boolean sendToSwingingEntity, Operation<Boolean> original) {
		boolean spectatorWithoutSwing = ServerVersion.current() == ProtocolVersion.v1_21_11 && player.isSpectator();
		return !ServerVersion.atMost(ProtocolVersion.v1_8) && !spectatorWithoutSwing && original.call(player, hand, animation, sendToSwingingEntity);
	}

	@ModifyExpressionValue(method = "startAttack", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/multiplayer/MultiPlayerGameMode;isSpectator()Z"))
	private boolean rikka$spectatorsAttackLikePlayers(boolean spectator) {
		return spectator && !ServerVersion.atMost(ProtocolVersion.v1_21_11);
	}

	@ModifyExpressionValue(
		method = "startAttack",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/world/item/ItemStack;get(Lnet/minecraft/core/component/DataComponentType;)Ljava/lang/Object;", ordinal = 0)
	)
	private @Nullable Object rikka$noSpectatorStab(@Nullable Object piercingWeapon) {
		return ServerVersion.atMost(ProtocolVersion.v1_21_11) && this.gameMode.isSpectator() ? null : piercingWeapon;
	}

	@WrapWithCondition(method = "startAttack", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/multiplayer/MultiPlayerGameMode;spectatorNoAction()V"))
	private boolean rikka$noSpectatorMissPacket(MultiPlayerGameMode gameMode) {
		return !ServerVersion.atMost(ProtocolVersion.v26_1);
	}

	@WrapWithCondition(method = "startAttack", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/multiplayer/ClientPacketListener;send(Lnet/minecraft/network/protocol/Packet;)V"))
	private boolean rikka$punchOnlyNatively(ClientPacketListener connection, Packet<?> packet) {
		return !ServerVersion.isTranslated();
	}

	@ModifyExpressionValue(method = {"startAttack", "startUseItem"}, at = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/LocalPlayer;isHandsBusy()Z"))
	private boolean rikka$handsFreeWhileRowing(boolean busy) {
		return busy && !ServerVersion.atMost(ProtocolVersion.v1_8);
	}

	@WrapOperation(method = "startAttack", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/multiplayer/MultiPlayerGameMode;hasMissTime()Z", ordinal = 1))
	private boolean rikka$missPenaltyOnlyOnAir(MultiPlayerGameMode gameMode, Operation<Boolean> original) {
		if (ServerVersion.atMost(ProtocolVersion.v1_7_6) && this.hitResult.getType() != HitResult.Type.BLOCK) {
			return false;
		}
		return original.call(gameMode);
	}

	@ModifyExpressionValue(method = "continueAttack", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/LocalPlayer;isUsingItem()Z"))
	private boolean rikka$mineWhileUsing(boolean using) {
		return using && !ServerVersion.atMost(ProtocolVersion.v1_7_6);
	}

	@WrapOperation(method = "continueAttack", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/LocalPlayer;swing(Lnet/minecraft/world/InteractionHand;Lnet/minecraft/world/item/component/SwingAnimation;Z)Z"))
	private boolean rikka$swingWithPunch(LocalPlayer player, InteractionHand hand, SwingAnimation animation, boolean sendToSwingingEntity, Operation<Boolean> original) {
		return EmulatedPackets.withoutSwing(() -> original.call(player, hand, animation, sendToSwingingEntity));
	}

	@ModifyExpressionValue(method = "startUseItem", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/multiplayer/MultiPlayerGameMode;isDestroying()Z"))
	private boolean rikka$useWhileMining(boolean destroying) {
		return destroying && !ServerVersion.atMost(ProtocolVersion.v1_7_6);
	}

	@WrapOperation(method = "startUseItem", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/LocalPlayer;isWithinEntityInteractionRange(Lnet/minecraft/world/entity/Entity;D)Z"))
	private boolean rikka$interactWithPickedEntity(LocalPlayer player, Entity entity, double buffer, Operation<Boolean> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_21_9) || original.call(player, entity, buffer);
	}

	@WrapOperation(method = "startUseItem", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/level/border/WorldBorder;isWithinBounds(Lnet/minecraft/core/BlockPos;)Z"))
	private boolean rikka$interactBeyondWorldBorder(WorldBorder border, BlockPos pos, Operation<Boolean> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_17_1) || original.call(border, pos);
	}

	@ModifyExpressionValue(method = "startUseItem", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/InteractionResult$Success;swingSource()Lnet/minecraft/world/InteractionResult$SwingSource;", ordinal = 0))
	private InteractionResult.SwingSource rikka$noSwingOnEntityUse(InteractionResult.SwingSource source) {
		return ServerVersion.atMost(ProtocolVersion.v1_14_4) ? InteractionResult.SwingSource.NONE : source;
	}

	@ModifyExpressionValue(method = "startUseItem", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/InteractionResult$Success;swingSource()Lnet/minecraft/world/InteractionResult$SwingSource;", ordinal = 2))
	private InteractionResult.SwingSource rikka$noSwingOnItemUse(InteractionResult.SwingSource source) {
		return ServerVersion.atMost(ProtocolVersion.v1_14_4) ? InteractionResult.SwingSource.NONE : source;
	}

	@Inject(method = "handleKeybinds", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/tutorial/Tutorial;onOpenInventory()V", shift = At.Shift.AFTER))
	private void rikka$announceInventory(CallbackInfo callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_8)) {
			EmulatedPackets.openInventoryAchievement();
		}
	}

	@Inject(method = "handleKeybinds", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/multiplayer/MultiPlayerGameMode;isServerControlledInventory()Z"))
	private void rikka$announceInventoryEvenOnHorse(CallbackInfo callback) {
		if (ServerVersion.between(ProtocolVersion.v1_9, ProtocolVersion.v1_11_1)) {
			EmulatedPackets.openInventoryAchievement();
		}
	}

	@Inject(method = "pickBlockOrEntity", at = @At("HEAD"), cancellable = true)
	private void rikka$pickOnClient(CallbackInfo callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_21_2)) {
			LegacyItemPick.pick((Minecraft) (Object) this);
			callback.cancel();
		}
	}

	@WrapWithCondition(method = "pauseGame", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/multiplayer/MultiPlayerGameMode;stopDestroyBlock()V"))
	private boolean rikka$keepDestroyingWhilePaused(MultiPlayerGameMode gameMode) {
		return !ServerVersion.isTranslated();
	}
}
