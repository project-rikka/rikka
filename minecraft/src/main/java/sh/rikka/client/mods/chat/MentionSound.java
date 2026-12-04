package sh.rikka.client.mods.chat;

import net.minecraft.client.Minecraft;
import net.minecraft.client.resources.sounds.SimpleSoundInstance;
import net.minecraft.sounds.SoundEvents;

public enum MentionSound {
	NONE,
	PLING,
	CHIME,
	BELL,
	ORB;

	private static final float PITCH = 1.0F;

	void play() {
		SimpleSoundInstance sound = switch (this) {
			case NONE -> null;
			case PLING -> SimpleSoundInstance.forUI(SoundEvents.NOTE_BLOCK_PLING, PITCH);
			case CHIME -> SimpleSoundInstance.forUI(SoundEvents.NOTE_BLOCK_CHIME, PITCH);
			case BELL -> SimpleSoundInstance.forUI(SoundEvents.NOTE_BLOCK_BELL, PITCH);
			case ORB -> SimpleSoundInstance.forUI(SoundEvents.EXPERIENCE_ORB_PICKUP, PITCH);
		};
		if (sound != null) {
			Minecraft.getInstance().getSoundManager().play(sound);
		}
	}
}
