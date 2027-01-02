/* SPDX-License-Identifier: MPL-2.0 */
/* DashOS: lo que Mesa y libdrm usan de la libc y relibc no tiene todavía (docs/GPU_NATIVA_LOOP.md, G6). Lo declaran las
   cabeceras de cabeceras/, que van por delante de las de relibc y las completan. Algunas las da también posix/rust/compat.c, para
   los programas de Rust: cada programa lleva una de las dos. */
#include <dlfcn.h>
#include <elf.h>
#include <errno.h>
#include <link.h>
#include <pthread.h>
#include <sched.h>
#include <stdio.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/syscall.h>
#include <time.h>
#include <unistd.h>

#define NR_CLOCK_NANOSLEEP 115   /* AArch64 */
#define NR_MEMFD_CREATE 279

/* Un FILE sobre memoria. El de relibc no se puede hacer desde fuera: Mesa solo lo usa para escribir sus trazas y el texto
   de los shaders, y si no lo hay sigue sin ellas. */
FILE *open_memstream(char **texto, size_t *largo)
{
	(void)texto, (void)largo;
	errno = ENOSYS;
	return NULL;
}

/* Da el error, no -1. */
int clock_nanosleep(clockid_t reloj, int banderas, const struct timespec *pedido, struct timespec *resto)
{
	return syscall(NR_CLOCK_NANOSLEEP, reloj, banderas, pedido, resto) == 0 ? 0 : errno;
}

/* La memoria de las ventanas (`wl_shm`): sin ella, Mesa la pide a un fichero de $XDG_RUNTIME_DIR. */
int memfd_create(const char *nombre, unsigned banderas)
{
	return syscall(NR_MEMFD_CREATE, nombre, banderas);
}

/* Los hilos de DashOS no tienen nombre. */
int pthread_setname_np(pthread_t hilo, const char *nombre)
{
	(void)hilo, (void)nombre;
	return 0;
}

/* Sin saberse: Mesa lo trata como un sistema que no lo dice. */
int sched_getcpu(void)
{
	return -1;
}

/* El programa, sin desplazar (no es PIE), con sus cabeceras a partir de la del ELF (la pone ld.lld). */
extern const unsigned char __ehdr_start[];

int dashos_dl_iterate_phdr(int (*llamar)(struct dl_phdr_info *, size_t, void *), void *dato)
{
	const Elf64_Ehdr *e = (const Elf64_Ehdr *)__ehdr_start;
	struct dl_phdr_info i;
	memset(&i, 0, sizeof(i));
	i.dlpi_name = "";
	i.dlpi_phdr = (const void *)(__ehdr_start + e->e_phoff);
	i.dlpi_phnum = e->e_phnum;
	return llamar(&i, sizeof(i), dato);
}

int dashos_dladdr(const void *dir, Dl_info *info)
{
	(void)dir;
	memset(info, 0, sizeof(*info));
	info->dli_fname = "";
	info->dli_fbase = (void *)__ehdr_start;
	return 1;
}
