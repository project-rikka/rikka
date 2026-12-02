package sh.rikka.client.core.event;

@FunctionalInterface
public interface Listener<E extends Event> {
	void handle(E event);
}
