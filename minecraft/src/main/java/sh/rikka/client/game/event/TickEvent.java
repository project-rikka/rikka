package sh.rikka.client.game.event;

import sh.rikka.client.core.event.Event;

public final class TickEvent {
	private TickEvent() {
	}

	public static final class Pre implements Event {
		static final Pre INSTANCE = new Pre();

		private Pre() {
		}
	}

	public static final class Post implements Event {
		static final Post INSTANCE = new Post();

		private Post() {
		}
	}
}
