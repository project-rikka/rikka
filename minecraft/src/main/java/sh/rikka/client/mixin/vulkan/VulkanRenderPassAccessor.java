package sh.rikka.client.mixin.vulkan;

import com.mojang.renderpearl.backend.vulkan.VulkanRenderPass;
import org.lwjgl.vulkan.VkCommandBuffer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.gen.Accessor;
import org.spongepowered.asm.mixin.gen.Invoker;

@Mixin(VulkanRenderPass.class)
public interface VulkanRenderPassAccessor {
	@Accessor("commandBuffer")
	VkCommandBuffer rikka$commandBuffer();

	@Invoker("pushDescriptors")
	void rikka$pushDescriptors();
}
