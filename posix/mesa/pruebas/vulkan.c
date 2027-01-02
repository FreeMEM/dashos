/* SPDX-License-Identifier: MPL-2.0 */
/* G6 (docs/GPU_NATIVA_LOOP.md): Vulkan con v3dv de Mesa en un programa de DashOS. Dice qué GPU hay, hace una cuenta con un
   shader de cómputo y pinta un cubo en una imagen, con su profundidad. Comprueba los números y los píxeles, y saca el cubo
   por la consola en texto (líneas "cubo:"), para verlo desde fuera: tools/cubo_png.py lo vuelve a hacer imagen. */
#include "comun.h"
#include "cuentas_comp.h"

#define ANCHO 480
#define ALTO 270
#define NUMEROS 4096

static void cuentas(void)
{
	VkDeviceMemory m;
	uint32_t *v;
	VkBuffer b = bufer(NUMEROS * 4, VK_BUFFER_USAGE_STORAGE_BUFFER_BIT, &m, (void **)&v);
	for (uint32_t i = 0; i < NUMEROS; i++)
		v[i] = i;
	VkDescriptorSetLayoutBinding lb = { 0, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1, VK_SHADER_STAGE_COMPUTE_BIT };
	VkDescriptorSetLayoutCreateInfo li = { VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, .bindingCount = 1, .pBindings = &lb };
	VkDescriptorSetLayout l;
	vale("describir los datos", F(vkCreateDescriptorSetLayout)(dev, &li, NULL, &l));
	VkPipelineLayoutCreateInfo pl = { VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, .setLayoutCount = 1, .pSetLayouts = &l };
	VkPipelineLayout dis;
	vale("describir la cuenta", F(vkCreatePipelineLayout)(dev, &pl, NULL, &dis));
	VkComputePipelineCreateInfo ci = { VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO, .layout = dis, .stage = {
		VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, .stage = VK_SHADER_STAGE_COMPUTE_BIT,
		.module = modulo(cuentas_comp, sizeof(cuentas_comp)), .pName = "main" } };
	VkPipeline p;
	double t = ahora_ms();
	vale("compilar la cuenta", F(vkCreateComputePipelines)(dev, VK_NULL_HANDLE, 1, &ci, NULL, &p));
	double compilar = ahora_ms() - t;
	VkDescriptorPoolSize ps = { VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1 };
	VkDescriptorPoolCreateInfo dp = { VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO, .maxSets = 1, .poolSizeCount = 1, .pPoolSizes = &ps };
	VkDescriptorPool dpool;
	vale("pedir descriptores", F(vkCreateDescriptorPool)(dev, &dp, NULL, &dpool));
	VkDescriptorSetAllocateInfo da = { VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO, NULL, dpool, 1, &l };
	VkDescriptorSet s;
	vale("pedir descriptores", F(vkAllocateDescriptorSets)(dev, &da, &s));
	VkDescriptorBufferInfo bi = { b, 0, VK_WHOLE_SIZE };
	VkWriteDescriptorSet w = { VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstSet = s, .descriptorCount = 1,
		.descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, .pBufferInfo = &bi };
	F(vkUpdateDescriptorSets)(dev, 1, &w, 0, NULL);
	VkCommandBuffer c = empezar();
	F(vkCmdBindPipeline)(c, VK_PIPELINE_BIND_POINT_COMPUTE, p);
	F(vkCmdBindDescriptorSets)(c, VK_PIPELINE_BIND_POINT_COMPUTE, dis, 0, 1, &s, 0, NULL);
	F(vkCmdDispatch)(c, NUMEROS / 64, 1, 1);
	t = ahora_ms();
	mandar(c, "hacer la cuenta");
	int malos = 0;
	for (uint32_t i = 0; i < NUMEROS; i++)
		malos += v[i] != i * i + 7;
	printf("vulkan: cuenta de %d números: %d malos; compilar, %.1f ms; hacerla, %.2f ms\n", NUMEROS, malos, compilar, ahora_ms() - t);
	decir("un shader de cómputo", malos == 0);
}

static void sacar(const uint8_t *px)
{
	/* Cada línea, por tramos del mismo color: "RRGGBB*n". Cabe de sobra en el cable serie. */
	printf("cubo: %d %d\n", ANCHO, ALTO);
	for (int y = 0; y < ALTO; y++) {
		printf("cubo:");
		for (int x = 0; x < ANCHO;) {
			const uint8_t *p = px + (y * ANCHO + x) * 4;
			int n = 1;
			while (x + n < ANCHO && memcmp(p, p + n * 4, 3) == 0)
				n++;
			printf(" %02x%02x%02x*%d", p[0], p[1], p[2], n);
			x += n;
		}
		printf("\n");
	}
	printf("cubo: fin\n");
}

static void cubo(void)
{
	VkImage color, fondo;
	VkDeviceMemory m, mc, mf;
	VkFormat fc = VK_FORMAT_R8G8B8A8_UNORM;
	VkImageView vc = imagen(fc, ANCHO, ALTO, VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT | VK_IMAGE_USAGE_TRANSFER_SRC_BIT, VK_IMAGE_ASPECT_COLOR_BIT, &color, &mc);
	VkImageView vf = imagen(VK_FORMAT_D32_SFLOAT, ANCHO, ALTO, VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT, VK_IMAGE_ASPECT_DEPTH_BIT, &fondo, &mf);
	uint8_t *px;
	VkBuffer b = bufer(ANCHO * ALTO * 4, VK_BUFFER_USAGE_TRANSFER_DST_BIT, &m, (void **)&px);
	memset(px, 0xee, ANCHO * ALTO * 4);
	struct cubo q = cubo_nuevo(fc);
	VkCommandBuffer c = empezar();
	cubo_pintar(c, &q, ANCHO, ALTO, color, vc, fondo, vf, 0.7f, 0.5f);
	VkImageMemoryBarrier despues = { VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER, .srcAccessMask = VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT, .dstAccessMask = VK_ACCESS_TRANSFER_READ_BIT,
		.oldLayout = VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL, .newLayout = VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL, .image = color,
		.subresourceRange = { VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1 } };
	F(vkCmdPipelineBarrier)(c, VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT, 0, 0, NULL, 0, NULL, 1, &despues);
	VkBufferImageCopy co = { .imageSubresource = { VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1 }, .imageExtent = { ANCHO, ALTO, 1 } };
	F(vkCmdCopyImageToBuffer)(c, color, VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL, b, 1, &co);
	double t = ahora_ms();
	mandar(c, "pintar el cubo");
	t = ahora_ms() - t;

	/* Las esquinas son el fondo; el centro, no; y se ven tres caras, cada una de un color liso. */
	const uint8_t fondo_rgb[3] = { 26, 31, 51 };
	uint32_t vistos[16];
	int colores = 0, del_cubo = 0, sin_pintar = 0;
	for (int i = 0; i < ANCHO * ALTO; i++) {
		const uint8_t *q = px + i * 4;
		if (q[0] == 0xee && q[3] == 0xee)
			sin_pintar++;
		if (abs(q[0] - fondo_rgb[0]) <= 1 && abs(q[1] - fondo_rgb[1]) <= 1 && abs(q[2] - fondo_rgb[2]) <= 1)
			continue;
		del_cubo++;
		uint32_t x = q[0] | q[1] << 8 | q[2] << 16;
		int k = 0;
		while (k < colores && vistos[k] != x)
			k++;
		if (k == colores && colores < 16)
			vistos[colores++] = x;
	}
	printf("vulkan: cubo de %dx%d: %d píxeles, %d colores, %d sin pintar; compilar, %.1f ms; pintar, %.2f ms\n", ANCHO, ALTO, del_cubo, colores,
	    sin_pintar, q.compilar, t);
	decir("un cubo con tres caras a la vista", colores == 3 && sin_pintar == 0 && del_cubo > ANCHO * ALTO / 10 && del_cubo < ANCHO * ALTO / 2);
	sacar(px);
}

int main(void)
{
	setvbuf(stdout, NULL, _IOLBF, 0);
	gpu(NULL);
	cuentas();
	cubo();
	F(vkDeviceWaitIdle)(dev);
	F(vkDestroyCommandPool)(dev, ordenes, NULL);
	printf("vulkan: prueba entera %s\n", fallos == 0 ? "bien" : "MAL");
	return fallos == 0 ? 44 : 1;    /* 44: el banco de la Pi 5 sabe que acabó bien (kernel, banco::fin) */
}
