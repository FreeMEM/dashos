/* SPDX-License-Identifier: MPL-2.0 */
/* G7 (docs/GPU_NATIVA_LOOP.md): lo que pinta la GPU, en una ventana del escritorio de DashOS. Un cubo que gira, con Vulkan
   (v3dv de Mesa) y Wayland, como en Linux: VK_KHR_wayland_surface y una cadena de imágenes en modo FIFO. Se le puede
   cambiar el tamaño a la ventana. Cada cinco segundos dice cuántos cuadros por segundo hace y en qué se le va el tiempo.

     ventana [SEGUNDOS]     los que dura (60 si no se dice; con 0, hasta que se cierre la ventana)

   Sale con 44 si pintó bien (kernel, banco::fin). */
#include <stdbool.h>
#include <wayland-client.h>
#include "xdg-shell-client-protocol.h"
#include "xdg-decoration-client-protocol.h"
#define VK_USE_PLATFORM_WAYLAND_KHR
#include "comun.h"

#define CUADROS 2           /* los que la GPU puede tener a medias */
#define IMAGENES 8          /* las de la cadena, como mucho */

static struct wl_compositor *compositor;
static struct xdg_wm_base *base;
static struct zxdg_decoration_manager_v1 *marcos;
static uint32_t ancho = 960, alto = 540, pedido_ancho, pedido_alto;
static bool lista, cerrada;

static void global(void *yo, struct wl_registry *r, uint32_t n, const char *que, uint32_t version)
{
	if (strcmp(que, wl_compositor_interface.name) == 0)
		compositor = wl_registry_bind(r, n, &wl_compositor_interface, 4);
	else if (strcmp(que, xdg_wm_base_interface.name) == 0)
		base = wl_registry_bind(r, n, &xdg_wm_base_interface, 1);
	else if (strcmp(que, zxdg_decoration_manager_v1_interface.name) == 0)
		marcos = wl_registry_bind(r, n, &zxdg_decoration_manager_v1_interface, 1);
}
static void global_fuera(void *yo, struct wl_registry *r, uint32_t n) { }
static const struct wl_registry_listener de_registro = { global, global_fuera };

static void toque(void *yo, struct xdg_wm_base *b, uint32_t serie) { xdg_wm_base_pong(b, serie); }
static const struct xdg_wm_base_listener de_base = { toque };

static void configurar(void *yo, struct xdg_surface *s, uint32_t serie)
{
	xdg_surface_ack_configure(s, serie);
	lista = true;
}
static const struct xdg_surface_listener de_superficie = { configurar };

static void medidas(void *yo, struct xdg_toplevel *t, int32_t an, int32_t al, struct wl_array *estados)
{
	pedido_ancho = an > 0 ? an : 0;
	pedido_alto = al > 0 ? al : 0;
}
static void cerrar(void *yo, struct xdg_toplevel *t) { cerrada = true; }
static const struct xdg_toplevel_listener de_ventana = { medidas, cerrar };

/* La cadena de imágenes de la ventana, con su profundidad. */
static VkSurfaceKHR sup;
static VkSwapchainKHR cadena;
static VkFormat formato;
static VkImage im[IMAGENES], fondo;
static VkImageView vis[IMAGENES], vf;
static VkDeviceMemory mf;
static VkSemaphore pintada[IMAGENES];
static uint32_t cuantas;

static void cadena_quitar(void)
{
	vale("esperar a la GPU", F(vkDeviceWaitIdle)(dev));
	for (uint32_t i = 0; i < cuantas; i++) {
		F(vkDestroyImageView)(dev, vis[i], NULL);
		F(vkDestroySemaphore)(dev, pintada[i], NULL);
	}
	F(vkDestroyImageView)(dev, vf, NULL);
	F(vkDestroyImage)(dev, fondo, NULL);
	F(vkFreeMemory)(dev, mf, NULL);
}

static void cadena_nueva(void)
{
	VkSurfaceCapabilitiesKHR cap;
	vale("medir la ventana", DE_INSTANCIA(vkGetPhysicalDeviceSurfaceCapabilitiesKHR)(fis, sup, &cap));
	VkSwapchainKHR vieja = cadena;
	VkSwapchainCreateInfoKHR ci = { VK_STRUCTURE_TYPE_SWAPCHAIN_CREATE_INFO_KHR, .surface = sup, .minImageCount = cap.minImageCount > 3 ? cap.minImageCount : 3,
		.imageFormat = formato, .imageColorSpace = VK_COLOR_SPACE_SRGB_NONLINEAR_KHR, .imageExtent = { ancho, alto }, .imageArrayLayers = 1,
		.imageUsage = VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT, .preTransform = VK_SURFACE_TRANSFORM_IDENTITY_BIT_KHR,
		.compositeAlpha = VK_COMPOSITE_ALPHA_OPAQUE_BIT_KHR, .presentMode = VK_PRESENT_MODE_FIFO_KHR, .clipped = VK_TRUE, .oldSwapchain = vieja };
	vale("crear la cadena", F(vkCreateSwapchainKHR)(dev, &ci, NULL, &cadena));
	if (vieja)
		F(vkDestroySwapchainKHR)(dev, vieja, NULL);
	cuantas = IMAGENES;
	vale("sus imágenes", F(vkGetSwapchainImagesKHR)(dev, cadena, &cuantas, im));
	VkSemaphoreCreateInfo si = { VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO };
	for (uint32_t i = 0; i < cuantas; i++) {
		VkImageViewCreateInfo vi = { VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO, .image = im[i], .viewType = VK_IMAGE_VIEW_TYPE_2D,
			.format = formato, .subresourceRange = { VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1 } };
		vale("ver una imagen", F(vkCreateImageView)(dev, &vi, NULL, &vis[i]));
		vale("crear un semáforo", F(vkCreateSemaphore)(dev, &si, NULL, &pintada[i]));
	}
	vf = imagen(VK_FORMAT_D32_SFLOAT, ancho, alto, VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT, VK_IMAGE_ASPECT_DEPTH_BIT, &fondo, &mf);
}

int main(int n, char **v)
{
	setvbuf(stdout, NULL, _IOLBF, 0);
	double dura = n > 1 ? atof(v[1]) : 60;

	struct wl_display *d = wl_display_connect(NULL);
	if (d == NULL) {
		printf("vulkan: no hay escritorio MAL\n");
		return 1;
	}
	struct wl_registry *r = wl_display_get_registry(d);
	wl_registry_add_listener(r, &de_registro, NULL);
	wl_display_roundtrip(d);
	if (compositor == NULL || base == NULL) {
		printf("vulkan: el escritorio no da ventanas MAL\n");
		return 1;
	}
	xdg_wm_base_add_listener(base, &de_base, NULL);
	struct wl_surface *s = wl_compositor_create_surface(compositor);
	struct xdg_surface *xs = xdg_wm_base_get_xdg_surface(base, s);
	xdg_surface_add_listener(xs, &de_superficie, NULL);
	struct xdg_toplevel *t = xdg_surface_get_toplevel(xs);
	xdg_toplevel_add_listener(t, &de_ventana, NULL);
	xdg_toplevel_set_title(t, "Vulkan");
	xdg_toplevel_set_app_id(t, "dashos.prueba-vulkan");
	if (marcos)
		zxdg_toplevel_decoration_v1_set_mode(zxdg_decoration_manager_v1_get_toplevel_decoration(marcos, t), ZXDG_TOPLEVEL_DECORATION_V1_MODE_SERVER_SIDE);
	wl_surface_commit(s);
	while (!lista && wl_display_dispatch(d) >= 0)
		;
	decir("el escritorio da una ventana", lista);

	gpu(VK_KHR_WAYLAND_SURFACE_EXTENSION_NAME);
	VkWaylandSurfaceCreateInfoKHR wi = { VK_STRUCTURE_TYPE_WAYLAND_SURFACE_CREATE_INFO_KHR, .display = d, .surface = s };
	vale("la ventana para la GPU", DE_INSTANCIA(vkCreateWaylandSurfaceKHR)(inst, &wi, NULL, &sup));
	VkBool32 puede = VK_FALSE;
	vale("si puede presentar", DE_INSTANCIA(vkGetPhysicalDeviceSurfaceSupportKHR)(fis, familia, sup, &puede));
	decir("la GPU puede pintar en la ventana", puede);
	VkSurfaceFormatKHR sf[32];
	uint32_t k = 32;
	VkResult x = DE_INSTANCIA(vkGetPhysicalDeviceSurfaceFormatsKHR)(fis, sup, &k, sf);
	if (x != VK_INCOMPLETE)
		vale("los formatos de la ventana", x);
	formato = sf[0].format;
	for (uint32_t i = 0; i < k; i++)
		if (sf[i].format == VK_FORMAT_B8G8R8A8_UNORM)
			formato = sf[i].format;
	if (pedido_ancho && pedido_alto)
		ancho = pedido_ancho, alto = pedido_alto;
	cadena_nueva();
	printf("vulkan: ventana de %ux%u, %u imágenes, formato %d\n", ancho, alto, cuantas, formato);

	struct cubo q = cubo_nuevo(formato);
	VkFence valla[CUADROS];
	VkSemaphore libre[CUADROS];
	VkCommandBuffer c[CUADROS];
	VkFenceCreateInfo fi = { VK_STRUCTURE_TYPE_FENCE_CREATE_INFO, .flags = VK_FENCE_CREATE_SIGNALED_BIT };
	VkSemaphoreCreateInfo si = { VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO };
	VkCommandBufferAllocateInfo ai = { VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, NULL, ordenes, VK_COMMAND_BUFFER_LEVEL_PRIMARY, CUADROS };
	vale("pedir órdenes", F(vkAllocateCommandBuffers)(dev, &ai, c));
	for (int i = 0; i < CUADROS; i++) {
		vale("crear una valla", F(vkCreateFence)(dev, &fi, NULL, &valla[i]));
		vale("crear un semáforo", F(vkCreateSemaphore)(dev, &si, NULL, &libre[i]));
	}

	double empece = ahora_ms(), desde = empece, t_espera = 0, t_ordenes = 0, t_presenta = 0, peor = 0, ultimo = empece;
	int total = 0, tramo = 0;
	while (!cerrada && (dura == 0 || ahora_ms() - empece < dura * 1000)) {
		if (wl_display_dispatch_pending(d) < 0)
			break;
		if (pedido_ancho && pedido_alto && (pedido_ancho != ancho || pedido_alto != alto)) {
			ancho = pedido_ancho, alto = pedido_alto;
			cadena_quitar();
			cadena_nueva();
			printf("vulkan: la ventana pasa a %ux%u\n", ancho, alto);
		}
		int i = total % CUADROS;
		uint32_t cual;
		double t0 = ahora_ms();
		vale("esperar a la GPU", F(vkWaitForFences)(dev, 1, &valla[i], VK_TRUE, 5000000000ull));
		x = F(vkAcquireNextImageKHR)(dev, cadena, 5000000000ull, libre[i], VK_NULL_HANDLE, &cual);
		if (x != VK_SUBOPTIMAL_KHR)
			vale("pedir una imagen", x);
		double t1 = ahora_ms();
		vale("soltar la valla", F(vkResetFences)(dev, 1, &valla[i]));
		VkCommandBufferBeginInfo bi = { VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO };
		vale("vaciar las órdenes", F(vkResetCommandBuffer)(c[i], 0));
		vale("empezar las órdenes", F(vkBeginCommandBuffer)(c[i], &bi));
		float a = (t1 - empece) / 1000;
		cubo_pintar(c[i], &q, ancho, alto, im[cual], vis[cual], fondo, vf, a, 0.5f + 0.3f * sinf(a * 0.7f));
		VkImageMemoryBarrier a_ver = { VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER, .srcAccessMask = VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT,
			.oldLayout = VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL, .newLayout = VK_IMAGE_LAYOUT_PRESENT_SRC_KHR, .image = im[cual],
			.subresourceRange = { VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1 } };
		F(vkCmdPipelineBarrier)(c[i], VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT, VK_PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT, 0, 0, NULL, 0, NULL, 1, &a_ver);
		vale("acabar las órdenes", F(vkEndCommandBuffer)(c[i]));
		VkPipelineStageFlags en = VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT;
		VkSubmitInfo su = { VK_STRUCTURE_TYPE_SUBMIT_INFO, .waitSemaphoreCount = 1, .pWaitSemaphores = &libre[i], .pWaitDstStageMask = &en,
			.commandBufferCount = 1, .pCommandBuffers = &c[i], .signalSemaphoreCount = 1, .pSignalSemaphores = &pintada[cual] };
		vale("pintar", F(vkQueueSubmit)(cola, 1, &su, valla[i]));
		double t2 = ahora_ms();
		VkPresentInfoKHR pi = { VK_STRUCTURE_TYPE_PRESENT_INFO_KHR, .waitSemaphoreCount = 1, .pWaitSemaphores = &pintada[cual], .swapchainCount = 1,
			.pSwapchains = &cadena, .pImageIndices = &cual };
		x = F(vkQueuePresentKHR)(cola, &pi);
		if (x != VK_SUBOPTIMAL_KHR)
			vale("presentar", x);
		double t3 = ahora_ms();
		t_espera += t1 - t0, t_ordenes += t2 - t1, t_presenta += t3 - t2;
		if (t3 - ultimo > peor)
			peor = t3 - ultimo;
		ultimo = t3;
		total++, tramo++;
		if (t3 - desde >= 5000) {
			printf("vulkan: %.1f cuadros por segundo a %ux%u; por cuadro, esperar %.2f ms, preparar %.2f ms, presentar %.2f ms; el peor, %.1f ms\n",
			    tramo * 1000 / (t3 - desde), ancho, alto, t_espera / tramo, t_ordenes / tramo, t_presenta / tramo, peor);
			desde = t3, tramo = 0, t_espera = t_ordenes = t_presenta = peor = 0;
		}
	}
	double seg = (ahora_ms() - empece) / 1000;
	printf("vulkan: %d cuadros en %.1f s: %.1f por segundo\n", total, seg, total / seg);
	cadena_quitar();
	F(vkDestroySwapchainKHR)(dev, cadena, NULL);
	decir("un cubo que gira en una ventana", total > 10);
	return fallos == 0 ? 44 : 1;
}
