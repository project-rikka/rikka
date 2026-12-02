package sh.rikka.client.service.music;

import sh.rikka.client.core.event.Event;

public final class MusicChangeEvent implements Event {
	static final MusicChangeEvent INSTANCE = new MusicChangeEvent();

	private MusicChangeEvent() {
	}
}
