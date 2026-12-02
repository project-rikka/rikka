package sh.rikka.client.fidelity.combat;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.BlockPos;
import net.minecraft.core.registries.Registries;
import net.minecraft.tags.FluidTags;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.entity.vehicle.boat.AbstractBoat;
import net.minecraft.world.item.enchantment.EnchantmentHelper;
import net.minecraft.world.item.enchantment.Enchantments;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.material.FlowingFluid;
import net.minecraft.world.level.material.FluidState;
import net.minecraft.world.phys.AABB;
import sh.rikka.client.protocol.ServerVersion;

public final class MiningSubmersion {
	private static final float SUBMERGED_DIVISOR = 5.0F;
	private static final float EYE_FLUID_OFFSET = 0.11111111F;
	private static final float LEVELS_PER_BLOCK = 9.0F;
	private static final int FLOWING_LEVELS = 8;
	private static final EquipmentSlot[] ARMOR = {EquipmentSlot.HEAD, EquipmentSlot.CHEST, EquipmentSlot.LEGS, EquipmentSlot.FEET};

	private MiningSubmersion() {
	}

	public static boolean usesEnchantmentRule() {
		return ServerVersion.atMost(ProtocolVersion.v1_20_5);
	}

	public static float applyEnchantmentRule(Player player, float speed) {
		return eyeInWater(player) && !hasAquaAffinity(player) ? speed / SUBMERGED_DIVISOR : speed;
	}

	public static boolean eyeInWater(Player player) {
		if (ServerVersion.atMost(ProtocolVersion.v1_12_2)) {
			return insideWater1_8(player);
		}
		if (ServerVersion.atMost(ProtocolVersion.v1_15_2)) {
			return underWater1_13(player);
		}
		if (ServerVersion.atMost(ProtocolVersion.v1_20_3)) {
			return fluidOnEyes(player, EYE_FLUID_OFFSET);
		}
		if (ServerVersion.atMost(ProtocolVersion.v1_21_11)) {
			return fluidOnEyes(player, 0.0F);
		}
		return trackedEyes26_1(player);
	}

	private static boolean hasAquaAffinity(Player player) {
		var aquaAffinity = player.level().registryAccess().lookupOrThrow(Registries.ENCHANTMENT).getOrThrow(Enchantments.AQUA_AFFINITY);
		for (EquipmentSlot slot : ARMOR) {
			if (EnchantmentHelper.getItemEnchantmentLevel(aquaAffinity, player.getItemBySlot(slot)) > 0) {
				return true;
			}
		}
		return false;
	}

	private static boolean insideWater1_8(Player player) {
		if (ServerVersion.newerThan(ProtocolVersion.v1_8) && player.getVehicle() instanceof AbstractBoat) {
			return false;
		}
		double eyeY = player.getY() + player.getEyeHeight();
		BlockPos pos = BlockPos.containing(player.getX(), eyeY, player.getZ());
		FluidState fluid = player.level().getFluidState(pos);
		if (!fluid.is(FluidTags.WATER)) {
			return false;
		}
		float surface = liquidHeightPercent(fluid) - EYE_FLUID_OFFSET;
		float top = pos.getY() + 1 - surface;
		return eyeY < top;
	}

	private static float liquidHeightPercent(FluidState fluid) {
		boolean falling = !fluid.isSource() && fluid.getValue(FlowingFluid.FALLING);
		int meta = fluid.isSource() || falling ? 0 : FLOWING_LEVELS - fluid.getAmount();
		return (meta + 1) / LEVELS_PER_BLOCK;
	}

	private static boolean underWater1_13(Player player) {
		if (player.getVehicle() instanceof AbstractBoat) {
			return false;
		}
		Level level = player.level();
		double eyeY = player.getY() + player.getEyeHeight();
		BlockPos pos = BlockPos.containing(player.getX(), eyeY, player.getZ());
		FluidState fluid = level.getFluidState(pos);
		float height = ServerVersion.atMost(ProtocolVersion.v1_13_2) ? fluid.getOwnHeight() : fluid.getHeight(level, pos);
		return fluid.is(FluidTags.WATER) && eyeY < pos.getY() + (height + EYE_FLUID_OFFSET);
	}

	private static boolean fluidOnEyes(Player player, float offset) {
		double eyeY = player.yo + player.getEyeHeight() - offset;
		if (player.getVehicle() instanceof AbstractBoat boat && !boat.isUnderWater()) {
			AABB box = boat.getBoundingBox();
			if (box.maxY >= eyeY && box.minY <= eyeY) {
				return false;
			}
		}
		Level level = player.level();
		BlockPos pos = BlockPos.containing(player.xo, eyeY, player.zo);
		FluidState fluid = level.getFluidState(pos);
		return fluid.is(FluidTags.WATER) && pos.getY() + fluid.getHeight(level, pos) > eyeY;
	}

	private static boolean trackedEyes26_1(Player player) {
		Level level = player.level();
		double eyeY = player.yo + player.getEyeHeight();
		BlockPos eye = BlockPos.containing(player.xo, eyeY, player.zo);
		for (BlockPos pos : new BlockPos[] {eye.below(), eye}) {
			FluidState fluid = level.getFluidState(pos);
			if (fluid.is(FluidTags.WATER) && eyeY >= pos.getY() && eyeY <= pos.getY() + fluid.getHeight(level, pos)) {
				return true;
			}
		}
		return false;
	}
}
