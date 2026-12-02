package sh.rikka.client.core.event;

@FunctionalInterface
public interface FailureHandler {
	void onFailure(Object owner, Event event, Exception failure);
}
