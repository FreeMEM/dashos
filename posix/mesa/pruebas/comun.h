/* SPDX-License-Identifier: MPL-2.0 */
/* Lo que comparten las pruebas de Vulkan (vulkan.c y ventana.c, docs/GPU_NATIVA_LOOP.md): abrir la GPU, pedir memoria e
   imágenes, y el cubo. El controlador va dentro del programa (estático): no hay cargador de Vulkan, se entra por
   vk_icdGetInstanceProcAddr. */
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#define VK_NO_PROTOTYPES
#include <vulkan/vulkan.h>
#include "cubo_vert.h"
#include "cubo_frag.h"

PFN_vkVoidFunction vk_icdGetInstanceProcAddr(VkInstance instancia, const char *nombre);

static VkInstance inst;
static VkPhysicalDevice fis;
static VkDevice dev;
static VkQueue cola;
static VkCommandPool ordenes;
static uint32_t familia;
static int fallos;

#define DE_INSTANCIA(f) ((PFN_##f)vk_icdGetInstanceProcAddr(inst, #f))
#define F(f) ((PFN_##f)dispositivo(#f))

static PFN_vkVoidFunction dispositivo(const char *nombre)
{
	static PFN_vkGetDeviceProcAddr dar;
	if (dar == NULL)
		dar = DE_INSTANCIA(vkGetDeviceProcAddr);
	PFN_vkVoidFunction f = dar(dev, nombre);
	if (f == NULL) {
		printf("vulkan: falta %s\n", nombre);
		exit(1);
	}
	return f;
}

static void decir(const char *que, int bien)
{
	printf("vulkan: %s %s\n", que, bien ? "bien" : "MAL");
	if (!bien)
		fallos++;
}

static void vale(const char *que, VkResult r)
{
	if (r != VK_SUCCESS) {
		printf("vulkan: %s MAL, da %d\n", que, r);
		exit(1);
	}
}

static double ahora_ms(void)
{
	struct timespec t;
	clock_gettime(CLOCK_MONOTONIC, &t);
	return t.tv_sec * 1e3 + t.tv_nsec / 1e6;
}

static VkDeviceMemory memoria(VkMemoryRequirements r)
{
	VkPhysicalDeviceMemoryProperties p;
	DE_INSTANCIA(vkGetPhysicalDeviceMemoryProperties)(fis, &p);
	uint32_t tipo = 0;
	while (tipo < p.memoryTypeCount && !(r.memoryTypeBits >> tipo & 1))
		tipo++;
	VkMemoryAllocateInfo i = { VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, NULL, r.size, tipo };
	VkDeviceMemory m;
	vale("pedir memoria", F(vkAllocateMemory)(dev, &i, NULL, &m));
	return m;
}

/* Un búfer que ven la CPU y la GPU. */
static VkBuffer bufer(VkDeviceSize n, VkBufferUsageFlags uso, VkDeviceMemory *m, void **v)
{
	VkBufferCreateInfo i = { VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .size = n, .usage = uso };
	VkBuffer b;
	VkMemoryRequirements r;
	vale("crear un búfer", F(vkCreateBuffer)(dev, &i, NULL, &b));
	F(vkGetBufferMemoryRequirements)(dev, b, &r);
	*m = memoria(r);
	vale("unir el búfer", F(vkBindBufferMemory)(dev, b, *m, 0));
	vale("ver el búfer", F(vkMapMemory)(dev, *m, 0, VK_WHOLE_SIZE, 0, v));
	return b;
}

static VkImageView imagen(VkFormat formato, uint32_t ancho, uint32_t alto, VkImageUsageFlags uso, VkImageAspectFlags aspecto,
    VkImage *im, VkDeviceMemory *m)
{
	VkImageCreateInfo i = { VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO, .imageType = VK_IMAGE_TYPE_2D, .format = formato,
		.extent = { ancho, alto, 1 }, .mipLevels = 1, .arrayLayers = 1, .samples = VK_SAMPLE_COUNT_1_BIT,
		.tiling = VK_IMAGE_TILING_OPTIMAL, .usage = uso };
	VkMemoryRequirements r;
	vale("crear una imagen", F(vkCreateImage)(dev, &i, NULL, im));
	F(vkGetImageMemoryRequirements)(dev, *im, &r);
	*m = memoria(r);
	vale("unir la imagen", F(vkBindImageMemory)(dev, *im, *m, 0));
	VkImageViewCreateInfo vi = { VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO, .image = *im, .viewType = VK_IMAGE_VIEW_TYPE_2D,
		.format = formato, .subresourceRange = { aspecto, 0, 1, 0, 1 } };
	VkImageView v;
	vale("ver la imagen", F(vkCreateImageView)(dev, &vi, NULL, &v));
	return v;
}

static VkShaderModule modulo(const uint32_t *codigo, size_t n)
{
	VkShaderModuleCreateInfo i = { VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, .codeSize = n, .pCode = codigo };
	VkShaderModule m;
	vale("leer un shader", F(vkCreateShaderModule)(dev, &i, NULL, &m));
	return m;
}

static VkCommandBuffer empezar(void)
{
	VkCommandBufferAllocateInfo i = { VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, NULL, ordenes, VK_COMMAND_BUFFER_LEVEL_PRIMARY, 1 };
	VkCommandBuffer c;
	vale("pedir órdenes", F(vkAllocateCommandBuffers)(dev, &i, &c));
	VkCommandBufferBeginInfo b = { VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO };
	vale("empezar las órdenes", F(vkBeginCommandBuffer)(c, &b));
	return c;
}

/* Manda las órdenes y espera a la GPU, 10 s como mucho. */
static void mandar(VkCommandBuffer c, const char *que)
{
	vale("acabar las órdenes", F(vkEndCommandBuffer)(c));
	VkFenceCreateInfo fi = { VK_STRUCTURE_TYPE_FENCE_CREATE_INFO };
	VkFence valla;
	vale("crear la valla", F(vkCreateFence)(dev, &fi, NULL, &valla));
	VkSubmitInfo s = { VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &c };
	vale(que, F(vkQueueSubmit)(cola, 1, &s, valla));
	vale(que, F(vkWaitForFences)(dev, 1, &valla, VK_TRUE, 10000000000ull));
	F(vkDestroyFence)(dev, valla, NULL);
	F(vkFreeCommandBuffers)(dev, ordenes, 1, &c);
}

/* Los avisos de Mesa, a la consola: dicen qué falló cuando una función da error. */
static VKAPI_ATTR VkBool32 VKAPI_CALL aviso(VkDebugUtilsMessageSeverityFlagBitsEXT g, VkDebugUtilsMessageTypeFlagsEXT t,
    const VkDebugUtilsMessengerCallbackDataEXT *d, void *yo)
{
	printf("vulkan: aviso de Mesa: %s: %s\n", d->pMessageIdName ? d->pMessageIdName : "", d->pMessage);
	return VK_FALSE;
}

/* Abre la GPU. `de_instancia` es la extensión para las ventanas (o NULL), y con ella, la GPU se abre para presentar. */
static void gpu(const char *de_instancia)
{
	VkApplicationInfo app = { VK_STRUCTURE_TYPE_APPLICATION_INFO, .pApplicationName = "prueba de DashOS", .apiVersion = VK_API_VERSION_1_3 };
	const char *extensiones[3] = { VK_EXT_DEBUG_UTILS_EXTENSION_NAME, VK_KHR_SURFACE_EXTENSION_NAME, de_instancia };
	VkDebugUtilsMessengerCreateInfoEXT ai = { VK_STRUCTURE_TYPE_DEBUG_UTILS_MESSENGER_CREATE_INFO_EXT,
		.messageSeverity = VK_DEBUG_UTILS_MESSAGE_SEVERITY_WARNING_BIT_EXT | VK_DEBUG_UTILS_MESSAGE_SEVERITY_ERROR_BIT_EXT,
		.messageType = VK_DEBUG_UTILS_MESSAGE_TYPE_GENERAL_BIT_EXT | VK_DEBUG_UTILS_MESSAGE_TYPE_VALIDATION_BIT_EXT,
		.pfnUserCallback = aviso };
	VkInstanceCreateInfo i = { VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, &ai, .pApplicationInfo = &app,
		.enabledExtensionCount = de_instancia ? 3 : 1, .ppEnabledExtensionNames = extensiones };
	vale("crear la instancia", ((PFN_vkCreateInstance)vk_icdGetInstanceProcAddr(NULL, "vkCreateInstance"))(&i, NULL, &inst));
	VkDebugUtilsMessengerEXT m;
	vale("pedir los avisos", DE_INSTANCIA(vkCreateDebugUtilsMessengerEXT)(inst, &ai, NULL, &m));
	uint32_t n = 1;
	VkResult r = DE_INSTANCIA(vkEnumeratePhysicalDevices)(inst, &n, &fis);
	if (r != VK_SUCCESS || n == 0) {
		printf("vulkan: no hay GPU (da %d, %u aparatos) MAL\n", r, n);
		exit(1);
	}
	VkPhysicalDeviceDriverProperties c = { VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DRIVER_PROPERTIES };
	VkPhysicalDeviceProperties2 p = { VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PROPERTIES_2, &c };
	DE_INSTANCIA(vkGetPhysicalDeviceProperties2)(fis, &p);
	uint32_t v = p.properties.apiVersion;
	printf("vulkan: %s, Vulkan %u.%u.%u, %s (%s)\n", p.properties.deviceName, VK_API_VERSION_MAJOR(v), VK_API_VERSION_MINOR(v),
	    VK_API_VERSION_PATCH(v), c.driverName, c.driverInfo);
	VkPhysicalDeviceMemoryProperties mem;
	DE_INSTANCIA(vkGetPhysicalDeviceMemoryProperties)(fis, &mem);
	printf("vulkan: %llu MB de memoria para la GPU\n", (unsigned long long)mem.memoryHeaps[0].size >> 20);
	VkQueueFamilyProperties q[8];
	n = 8;
	DE_INSTANCIA(vkGetPhysicalDeviceQueueFamilyProperties)(fis, &n, q);
	const VkQueueFlags quiero = VK_QUEUE_GRAPHICS_BIT | VK_QUEUE_COMPUTE_BIT;
	while (familia < n && (q[familia].queueFlags & quiero) != quiero)
		familia++;
	float prioridad = 1;
	VkDeviceQueueCreateInfo qi = { VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, .queueFamilyIndex = familia, .queueCount = 1, .pQueuePriorities = &prioridad };
	VkPhysicalDeviceVulkan13Features f13 = { VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_3_FEATURES, .dynamicRendering = VK_TRUE };
	const char *cadena = VK_KHR_SWAPCHAIN_EXTENSION_NAME;
	VkDeviceCreateInfo di = { VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, &f13, .queueCreateInfoCount = 1, .pQueueCreateInfos = &qi,
		.enabledExtensionCount = de_instancia ? 1 : 0, .ppEnabledExtensionNames = &cadena };
	vale("abrir la GPU", DE_INSTANCIA(vkCreateDevice)(fis, &di, NULL, &dev));
	F(vkGetDeviceQueue)(dev, familia, 0, &cola);
	VkCommandPoolCreateInfo pi = { VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, .queueFamilyIndex = familia };
	vale("crear las órdenes", F(vkCreateCommandPool)(dev, &pi, NULL, &ordenes));
	decir("instancia, GPU y cola", 1);
}

typedef struct { float m[16]; } M4;   /* por columnas, como en GLSL */

static M4 por(M4 a, M4 b)
{
	M4 r;
	for (int c = 0; c < 4; c++)
		for (int f = 0; f < 4; f++)
			r.m[c * 4 + f] = a.m[f] * b.m[c * 4] + a.m[4 + f] * b.m[c * 4 + 1] + a.m[8 + f] * b.m[c * 4 + 2] + a.m[12 + f] * b.m[c * 4 + 3];
	return r;
}

/* El cubo de cubo.vert: su tubería, para una imagen de color `fc` y una profundidad D32. El tamaño se pone al pintar. */
struct cubo { VkPipelineLayout dis; VkPipeline p; double compilar; };

static struct cubo cubo_nuevo(VkFormat fc)
{
	struct cubo q;
	VkPushConstantRange pr = { VK_SHADER_STAGE_VERTEX_BIT, 0, 2 * sizeof(M4) };
	VkPipelineLayoutCreateInfo pl = { VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, .pushConstantRangeCount = 1, .pPushConstantRanges = &pr };
	vale("describir el dibujo", F(vkCreatePipelineLayout)(dev, &pl, NULL, &q.dis));
	VkPipelineShaderStageCreateInfo et[2] = {
		{ VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, .stage = VK_SHADER_STAGE_VERTEX_BIT, .module = modulo(cubo_vert, sizeof(cubo_vert)), .pName = "main" },
		{ VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, .stage = VK_SHADER_STAGE_FRAGMENT_BIT, .module = modulo(cubo_frag, sizeof(cubo_frag)), .pName = "main" },
	};
	VkPipelineVertexInputStateCreateInfo vi = { VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO };
	VkPipelineInputAssemblyStateCreateInfo ia = { VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO, .topology = VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST };
	VkPipelineViewportStateCreateInfo vs = { VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO, .viewportCount = 1, .scissorCount = 1 };
	VkDynamicState al_pintar[2] = { VK_DYNAMIC_STATE_VIEWPORT, VK_DYNAMIC_STATE_SCISSOR };
	VkPipelineDynamicStateCreateInfo dy = { VK_STRUCTURE_TYPE_PIPELINE_DYNAMIC_STATE_CREATE_INFO, .dynamicStateCount = 2, .pDynamicStates = al_pintar };
	VkPipelineRasterizationStateCreateInfo rs = { VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO, .lineWidth = 1 };
	VkPipelineMultisampleStateCreateInfo ms = { VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO, .rasterizationSamples = VK_SAMPLE_COUNT_1_BIT };
	VkPipelineDepthStencilStateCreateInfo ds = { VK_STRUCTURE_TYPE_PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO, .depthTestEnable = VK_TRUE,
		.depthWriteEnable = VK_TRUE, .depthCompareOp = VK_COMPARE_OP_LESS };
	VkPipelineColorBlendAttachmentState ba = { .colorWriteMask = 15 };
	VkPipelineColorBlendStateCreateInfo cb = { VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO, .attachmentCount = 1, .pAttachments = &ba };
	VkPipelineRenderingCreateInfo ri = { VK_STRUCTURE_TYPE_PIPELINE_RENDERING_CREATE_INFO, .colorAttachmentCount = 1, .pColorAttachmentFormats = &fc,
		.depthAttachmentFormat = VK_FORMAT_D32_SFLOAT };
	VkGraphicsPipelineCreateInfo gi = { VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO, &ri, .stageCount = 2, .pStages = et, .pVertexInputState = &vi,
		.pInputAssemblyState = &ia, .pViewportState = &vs, .pRasterizationState = &rs, .pMultisampleState = &ms, .pDepthStencilState = &ds,
		.pColorBlendState = &cb, .pDynamicState = &dy, .layout = q.dis };
	double t = ahora_ms();
	vale("compilar el dibujo", F(vkCreateGraphicsPipelines)(dev, VK_NULL_HANDLE, 1, &gi, NULL, &q.p));
	q.compilar = ahora_ms() - t;
	return q;
}

/* Pone en `c` las órdenes para pintar el cubo girado `a` y `e` radianes, en `color` (que queda para pintar) y `fondo`. */
static void cubo_pintar(VkCommandBuffer c, const struct cubo *q, uint32_t ancho, uint32_t alto, VkImage color, VkImageView vc, VkImage fondo,
    VkImageView vf, float a, float e)
{
	M4 datos[2];
	M4 gy = { { cosf(a), 0, -sinf(a), 0, 0, 1, 0, 0, sinf(a), 0, cosf(a), 0, 0, 0, 0, 1 } };
	M4 gx = { { 1, 0, 0, 0, 0, cosf(e), sinf(e), 0, 0, -sinf(e), cosf(e), 0, 0, 0, 0, 1 } };
	M4 lejos = { { 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, -5, 1 } };
	float f = 1 / tanf(0.4f), cerca = 1, fin = 20;
	/* La Y de Vulkan va hacia abajo y la profundidad, de 0 a 1. */
	M4 proy = { { f * alto / ancho, 0, 0, 0, 0, -f, 0, 0, 0, 0, fin / (cerca - fin), -1, 0, 0, cerca * fin / (cerca - fin), 0 } };
	datos[1] = por(gx, gy);
	datos[0] = por(proy, por(lejos, datos[1]));

	VkImageMemoryBarrier antes[2] = {
		{ VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER, .dstAccessMask = VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT, .newLayout = VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL,
		  .image = color, .subresourceRange = { VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1 } },
		{ VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER, .srcAccessMask = VK_ACCESS_DEPTH_STENCIL_ATTACHMENT_WRITE_BIT, .dstAccessMask = VK_ACCESS_DEPTH_STENCIL_ATTACHMENT_WRITE_BIT,
		  .newLayout = VK_IMAGE_LAYOUT_DEPTH_ATTACHMENT_OPTIMAL, .image = fondo, .subresourceRange = { VK_IMAGE_ASPECT_DEPTH_BIT, 0, 1, 0, 1 } },
	};
	VkPipelineStageFlags cuando = VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT | VK_PIPELINE_STAGE_EARLY_FRAGMENT_TESTS_BIT | VK_PIPELINE_STAGE_LATE_FRAGMENT_TESTS_BIT;
	F(vkCmdPipelineBarrier)(c, cuando, cuando, 0, 0, NULL, 0, NULL, 2, antes);
	VkRenderingAttachmentInfo rc = { VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO, .imageView = vc, .imageLayout = VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL,
		.loadOp = VK_ATTACHMENT_LOAD_OP_CLEAR, .storeOp = VK_ATTACHMENT_STORE_OP_STORE, .clearValue.color.float32 = { 0.10f, 0.12f, 0.20f, 1 } };
	VkRenderingAttachmentInfo rf = { VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO, .imageView = vf, .imageLayout = VK_IMAGE_LAYOUT_DEPTH_ATTACHMENT_OPTIMAL,
		.loadOp = VK_ATTACHMENT_LOAD_OP_CLEAR, .storeOp = VK_ATTACHMENT_STORE_OP_DONT_CARE, .clearValue.depthStencil.depth = 1 };
	VkViewport vista = { 0, 0, ancho, alto, 0, 1 };
	VkRect2D todo = { { 0, 0 }, { ancho, alto } };
	VkRenderingInfo rn = { VK_STRUCTURE_TYPE_RENDERING_INFO, .renderArea = todo, .layerCount = 1, .colorAttachmentCount = 1, .pColorAttachments = &rc, .pDepthAttachment = &rf };
	F(vkCmdBeginRendering)(c, &rn);
	F(vkCmdBindPipeline)(c, VK_PIPELINE_BIND_POINT_GRAPHICS, q->p);
	F(vkCmdSetViewport)(c, 0, 1, &vista);
	F(vkCmdSetScissor)(c, 0, 1, &todo);
	F(vkCmdPushConstants)(c, q->dis, VK_SHADER_STAGE_VERTEX_BIT, 0, sizeof(datos), datos);
	F(vkCmdDraw)(c, 36, 1, 0, 0);
	F(vkCmdEndRendering)(c);
}
