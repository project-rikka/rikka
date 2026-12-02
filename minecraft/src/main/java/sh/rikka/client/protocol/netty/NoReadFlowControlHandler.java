package sh.rikka.client.protocol.netty;

import io.netty.channel.ChannelHandlerContext;
import io.netty.handler.flow.FlowControlHandler;

public final class NoReadFlowControlHandler extends FlowControlHandler {
	public static final String NAME = "rikka-flow-control";

	@Override
	public void read(ChannelHandlerContext context) throws Exception {
		if (context.channel().config().isAutoRead()) {
			super.read(context);
		}
	}
}
