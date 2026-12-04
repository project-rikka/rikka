package sh.rikka.client.mods.visual;

import java.util.Locale;
import net.minecraft.world.entity.Avatar;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.ExperienceOrb;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.decoration.ArmorStand;
import net.minecraft.world.entity.item.ItemEntity;
import net.minecraft.world.entity.monster.Enemy;
import net.minecraft.world.entity.projectile.Projectile;

public enum HitboxKind {
	PLAYER(0xFFFFFFFF),
	HOSTILE(0xFFFF5555),
	PASSIVE(0xFF55FF77),
	ITEM(0xFFFFC14D),
	PROJECTILE(0xFF55E1FF),
	OTHER(0xFFB0B0B0);

	private final String id = name().toLowerCase(Locale.ROOT);
	private final int defaultColor;

	HitboxKind(int defaultColor) {
		this.defaultColor = defaultColor;
	}

	String id() {
		return this.id;
	}

	int defaultColor() {
		return this.defaultColor;
	}

	static HitboxKind of(Entity entity) {
		if (entity instanceof Avatar) {
			return PLAYER;
		}
		if (entity instanceof ItemEntity || entity instanceof ExperienceOrb) {
			return ITEM;
		}
		if (entity instanceof Projectile) {
			return PROJECTILE;
		}
		if (entity instanceof ArmorStand) {
			return OTHER;
		}
		if (entity instanceof Enemy) {
			return HOSTILE;
		}
		return entity instanceof LivingEntity ? PASSIVE : OTHER;
	}
}
