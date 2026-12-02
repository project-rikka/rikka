package sh.rikka.client.protocol.via;

import java.util.logging.Handler;
import java.util.logging.Level;
import java.util.logging.LogRecord;
import java.util.logging.Logger;
import org.slf4j.LoggerFactory;

final class JulBridge extends Handler {
	private final org.slf4j.Logger target;

	private JulBridge(org.slf4j.Logger target) {
		this.target = target;
	}

	static Logger logger(String name) {
		Logger logger = Logger.getLogger("rikka." + name);
		logger.setUseParentHandlers(false);
		for (Handler handler : logger.getHandlers()) {
			logger.removeHandler(handler);
		}
		logger.addHandler(new JulBridge(LoggerFactory.getLogger(name)));
		return logger;
	}

	@Override
	public void publish(LogRecord record) {
		String message = record.getParameters() == null
			? record.getMessage()
			: java.text.MessageFormat.format(record.getMessage(), record.getParameters());
		Throwable thrown = record.getThrown();
		int level = record.getLevel().intValue();
		if (level >= Level.SEVERE.intValue()) {
			this.target.error(message, thrown);
		} else if (level >= Level.WARNING.intValue()) {
			this.target.warn(message, thrown);
		} else if (level >= Level.INFO.intValue()) {
			this.target.info(message, thrown);
		} else {
			this.target.debug(message, thrown);
		}
	}

	@Override
	public void flush() {
	}

	@Override
	public void close() {
	}
}
