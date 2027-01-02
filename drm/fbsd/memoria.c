/* SPDX-License-Identifier: MPL-2.0 */
/*
    DashOS, gráficas nativas (docs/GPU_NATIVA_LOOP.md): la memoria del FreeBSD mínimo. Escrito desde las páginas de
    manual (malloc(9), uma(9), contigmalloc(9), vm_page_alloc(9), pmap(9)) y las cabeceras.

    - Memoria normal (con caché), de PLAT_NORMAL_BASE en adelante: el montón (malloc(9), uma(9) y fbsd_normal), las
      pilas y las vistas de vmap. Bloques pequeños en losas de 64 KB por tamaños (de 16 a 2048 bytes); los grandes,
      cada uno con su proyección.
    - La "RAM física" son trozos de memoria DMA (plat_trozo), vistos en DMAP_MIN_ADDRESS + su dirección de bus, con un
      struct vm_page por página. Las páginas se reparten de los trozos con un mapa de bits; un trozo nuevo cuando no
      caben.
    - Una vista seguida de varias páginas (pmap_qenter, de vmap) solo se puede hacer con trozos enteros: DashOS
      proyecta un trozo de DMA de una vez (memoria_vista no vale para DMA). drm_gem_get_pages (drm/drm_extra.c) da
      los objetos en trozos enteros para que así sea.
*/
#include <sys/param.h>
#include <sys/systm.h>
#include <sys/kernel.h>
#include <sys/lock.h>
#include <sys/mutex.h>
#include <sys/malloc.h>
#include <sys/domainset.h>
#include <sys/rwlock.h>
#include <sys/refcount.h>
#include <vm/vm.h>
#include <vm/vm_param.h>
#include <vm/vm_page.h>
#include <vm/vm_object.h>
#include <vm/vm_extern.h>
#include <vm/vm_kern.h>
#include <vm/pmap.h>
#include <vm/uma.h>
#include "../plataforma.h"
#include "fbsd.h"

/* --- Un cerrojo que no necesita curthread (el montón se usa antes de que haya hilos) --- */

static void cerrar(volatile uint32_t *c)
{
	uint32_t v = 0;
	if (__atomic_compare_exchange_n(c, &v, 1, 0, __ATOMIC_ACQUIRE, __ATOMIC_RELAXED))
		return;
	for (;;) {
		if (__atomic_exchange_n(c, 2, __ATOMIC_ACQUIRE) == 0)
			return;
		plat_esperar(c, 2, 0);
	}
}

static void abrir(volatile uint32_t *c)
{
	if (__atomic_exchange_n(c, 0, __ATOMIC_RELEASE) == 2)
		plat_despertar(c, 1);
}

/* --- El montón --- */

#define LOSA        0x10000UL
#define MAGIA_LOSA  0x4c4f5341u   /* "LOSA" */
#define MAGIA_GRAN  0x4752414eu   /* "GRAN" */
#define CLASES      8             /* 16, 32... 2048 */

struct cabeza {               /* al principio de cada losa o bloque grande (alineados a LOSA) */
	uint32_t magia;
	uint32_t clase;           /* tamaño de los bloques de la losa */
	size_t largo;             /* en un bloque grande: bytes proyectados */
};

static volatile uint32_t cerrojo_monton;
static uintptr_t monton_siguiente = PLAT_NORMAL_BASE;
static void *libres[CLASES];
static uintptr_t losa_actual[CLASES], losa_hueco[CLASES];

/* Reserva y proyecta `largo` bytes (múltiplo de 4 KB) alineados a LOSA. Con el cerrojo del montón tomado. */
static uintptr_t proyectar(size_t largo)
{
	uintptr_t va = monton_siguiente;
	if (va + largo > PLAT_NORMAL_FIN)
		return 0;
	if (plat_memoria(va, largo) != 0)
		return 0;
	monton_siguiente = roundup2(va + largo, LOSA);
	return va;
}

/* Proyecta `largo` bytes en una zona propia (sin el montón): para kva_alloc. */
static uintptr_t reservar_va(size_t largo)
{
	cerrar(&cerrojo_monton);
	uintptr_t va = monton_siguiente;
	if (va + largo > PLAT_NORMAL_FIN)
		va = 0;
	else
		monton_siguiente = roundup2(va + largo, LOSA);
	abrir(&cerrojo_monton);
	return va;
}

static int clase_de(size_t largo)
{
	int c = 0;
	while ((16UL << c) < largo)
		c++;
	return c;
}

void *fbsd_normal(size_t largo, size_t alin)
{
	if (largo == 0)
		largo = 1;
	if (alin < 16)
		alin = 16;
	size_t pedido = largo > alin ? largo : alin;
	if (pedido <= (16UL << (CLASES - 1)) && alin <= (16UL << (CLASES - 1))) {
		int c = clase_de(pedido);
		size_t t = 16UL << c;
		cerrar(&cerrojo_monton);
		void *p = libres[c];
		if (p) {
			libres[c] = *(void **)p;
		} else {
			if (losa_actual[c] == 0 || losa_hueco[c] + t > LOSA) {
				uintptr_t l = proyectar(LOSA);
				if (l == 0) {
					abrir(&cerrojo_monton);
					return NULL;
				}
				struct cabeza *k = (void *)l;
				k->magia = MAGIA_LOSA;
				k->clase = t;
				losa_actual[c] = l;
				losa_hueco[c] = roundup2(sizeof(struct cabeza), t);
			}
			p = (void *)(losa_actual[c] + losa_hueco[c]);
			losa_hueco[c] += t;
		}
		abrir(&cerrojo_monton);
		__builtin_memset(p, 0, t);
		return p;
	}
	if (alin > PAGE_SIZE)
		fbsd_panico("fbsd_normal: alineación de %zu", alin);
	size_t total = round_page(largo) + PAGE_SIZE;
	cerrar(&cerrojo_monton);
	uintptr_t l = proyectar(total);
	abrir(&cerrojo_monton);
	if (l == 0)
		return NULL;
	struct cabeza *k = (void *)l;
	k->magia = MAGIA_GRAN;
	k->largo = total;
	return (void *)(l + PAGE_SIZE);
}

static struct cabeza *cabeza_de(const void *p)
{
	struct cabeza *k = (void *)((uintptr_t)p & ~(LOSA - 1));
	if (k->magia != MAGIA_LOSA && k->magia != MAGIA_GRAN)
		fbsd_panico("free: %p no es del montón", p);
	return k;
}

static size_t util(const void *p)
{
	struct cabeza *k = cabeza_de(p);
	return k->magia == MAGIA_LOSA ? k->clase : k->largo - PAGE_SIZE;
}

void fbsd_normal_soltar(void *p)
{
	if (p == NULL)
		return;
	struct cabeza *k = cabeza_de(p);
	if (k->magia == MAGIA_GRAN) {
		plat_quitar((uintptr_t)k);
		return;
	}
	int c = clase_de(k->clase);
	cerrar(&cerrojo_monton);
	*(void **)p = libres[c];
	libres[c] = p;
	abrir(&cerrojo_monton);
}

/* --- malloc(9) --- */

struct malloc_type M_DEVBUF[1] = { { .ks_version = M_VERSION, .ks_shortdesc = "devbuf" } };
struct malloc_type M_TEMP[1] = { { .ks_version = M_VERSION, .ks_shortdesc = "temp" } };

void malloc_init(void *data) { }
void malloc_uninit(void *data) { }

void *(malloc)(size_t size, struct malloc_type *type, int flags)
{
	void *p = fbsd_normal(size, 16);
	if (p == NULL && (flags & M_WAITOK))
		fbsd_panico("malloc(%zu, %s): no queda memoria", size, type ? type->ks_shortdesc : "?");
	/* fbsd_normal ya da la memoria a cero (M_ZERO). */
	return p;
}

void *malloc_domainset(size_t size, struct malloc_type *type, struct domainset *ds, int flags)
{
	return malloc(size, type, flags);
}

void *mallocarray(size_t nmemb, size_t size, struct malloc_type *type, int flags)
{
	if (size && nmemb > SIZE_MAX / size)
		return NULL;
	return malloc(nmemb * size, type, flags);
}

void free(void *addr, struct malloc_type *type)
{
	fbsd_normal_soltar(addr);
}

void zfree(void *addr, struct malloc_type *type)
{
	if (addr)
		__builtin_memset(addr, 0, util(addr));
	fbsd_normal_soltar(addr);
}

void *realloc(void *addr, size_t size, struct malloc_type *type, int flags)
{
	if (addr == NULL)
		return malloc(size, type, flags);
	size_t antes = util(addr);
	if (size <= antes)
		return addr;
	void *n = malloc(size, type, flags);
	if (n == NULL)
		return NULL;
	__builtin_memcpy(n, addr, antes);
	fbsd_normal_soltar(addr);
	return n;
}

void *reallocf(void *addr, size_t size, struct malloc_type *type, int flags)
{
	void *n = realloc(addr, size, type, flags);
	if (n == NULL)
		free(addr, type);
	return n;
}

size_t malloc_usable_size(const void *addr) { return addr ? util(addr) : 0; }

size_t malloc_size(size_t size)
{
	if (size <= (16UL << (CLASES - 1)))
		return 16UL << clase_de(size < 16 ? 16 : size);
	return round_page(size);
}

/* --- uma(9): cada objeto, un malloc; sin cachés --- */

struct uma_zone {
	const char *nombre;
	size_t largo;
	size_t alin;
	uma_ctor ctor;
	uma_dtor dtor;
	uma_init init;
	uma_fini fini;
};

uma_zone_t uma_zcreate(const char *name, size_t size, uma_ctor ctor, uma_dtor dtor, uma_init uminit,
    uma_fini fini, int align, uint32_t flags)
{
	struct uma_zone *z = fbsd_normal(sizeof(*z), 16);
	z->nombre = name;
	z->largo = size;
	z->alin = (size_t)align + 1 > 16 ? (size_t)align + 1 : 16;   /* uma: align es una máscara */
	z->ctor = ctor;
	z->dtor = dtor;
	z->init = uminit;
	z->fini = fini;
	return z;
}

void uma_zdestroy(uma_zone_t z) { fbsd_normal_soltar(z); }

void *uma_zalloc_arg(uma_zone_t z, void *arg, int flags)
{
	void *p = fbsd_normal(z->largo, z->alin);
	if (p == NULL) {
		if (flags & M_WAITOK)
			fbsd_panico("uma_zalloc %s: no queda memoria", z->nombre);
		return NULL;
	}
	if (z->init && z->init(p, z->largo, flags) != 0)
		goto mal;
	if (z->ctor && z->ctor(p, z->largo, arg, flags) != 0) {
		if (z->fini)
			z->fini(p, z->largo);
		goto mal;
	}
	return p;
mal:
	fbsd_normal_soltar(p);
	return NULL;
}

void uma_zfree_arg(uma_zone_t z, void *item, void *arg)
{
	if (item == NULL)
		return;
	if (z->dtor)
		z->dtor(item, z->largo, arg);
	if (z->fini)
		z->fini(item, z->largo);
	fbsd_normal_soltar(item);
}

void uma_zone_reserve(uma_zone_t z, int items) { }
void uma_prealloc(uma_zone_t z, int itemcnt) { }
unsigned int uma_get_cache_align_mask(void) { return 63; }

/* --- La "RAM física": trozos de DMA y sus páginas --- */

#define TROZOS_MAX 4096
#define PAGINAS_TROZO (PLAT_TROZO_MAX / PAGE_SIZE)

struct trozo {
	long numero;              /* de plat_trozo */
	vm_paddr_t bus;
	size_t paginas;
	size_t libres;
	int entero;               /* de un solo dueño: al soltar todas sus páginas, vuelve al sistema */
	struct vm_page *vm;       /* una por página */
	uint64_t ocupadas[PAGINAS_TROZO / 64];
};

static struct trozo *trozos[TROZOS_MAX];
static int num_trozos;
static volatile uint32_t cerrojo_fisica;

vm_paddr_t dmap_phys_base = 0;
vm_paddr_t dmap_phys_max = DMAP_MAX_ADDRESS - DMAP_MIN_ADDRESS;
vm_offset_t dmap_max_addr = DMAP_MAX_ADDRESS;
long physmem;
struct vm_object kernel_object_store;

static struct trozo *trozo_nuevo(size_t largo)
{
	if (num_trozos >= TROZOS_MAX)
		return NULL;
	uint64_t bus;
	long n = plat_trozo(largo, &bus);
	if (n < 0)
		return NULL;
	struct trozo *t = fbsd_normal(sizeof(*t), 16);
	t->numero = n;
	t->bus = bus;
	t->paginas = largo / PAGE_SIZE;
	t->libres = t->paginas;
	t->entero = 0;
	__builtin_memset(t->ocupadas, 0, sizeof(t->ocupadas));
	t->vm = fbsd_normal(sizeof(struct vm_page) * t->paginas, 64);
	for (size_t i = 0; i < t->paginas; i++) {
		t->vm[i].phys_addr = bus + i * PAGE_SIZE;
		t->vm[i].oflags = VPO_UNMANAGED;
		t->vm[i].md.pv_memattr = VM_MEMATTR_WRITE_COMBINING;
	}
	/* Ordenados por dirección de bus, para buscar con bisección. */
	int i = num_trozos;
	while (i > 0 && trozos[i - 1]->bus > bus) {
		trozos[i] = trozos[i - 1];
		i--;
	}
	trozos[i] = t;
	num_trozos++;
	physmem += t->paginas;
	return t;
}

static struct trozo *trozo_de(vm_paddr_t pa)
{
	int a = 0, b = num_trozos;
	while (a < b) {
		int m = (a + b) / 2;
		struct trozo *t = trozos[m];
		if (pa < t->bus)
			b = m;
		else if (pa >= t->bus + t->paginas * PAGE_SIZE)
			a = m + 1;
		else
			return t;
	}
	return NULL;
}

/* Como trozo_de, sin el cerrojo tomado: la lista cambia cuando un objeto GEM se crea o se suelta. */
static struct trozo *buscar_trozo(vm_paddr_t pa)
{
	cerrar(&cerrojo_fisica);
	struct trozo *t = trozo_de(pa);
	abrir(&cerrojo_fisica);
	return t;
}

vm_page_t PHYS_TO_VM_PAGE(vm_paddr_t pa)
{
	struct trozo *t = buscar_trozo(pa);
	return t ? &t->vm[(pa - t->bus) / PAGE_SIZE] : NULL;
}

static int ocupada(struct trozo *t, size_t i) { return (t->ocupadas[i / 64] >> (i % 64)) & 1; }

static void marcar(struct trozo *t, size_t i, size_t n, int ocupar)
{
	for (size_t k = i; k < i + n; k++) {
		if (ocupar)
			t->ocupadas[k / 64] |= 1ULL << (k % 64);
		else
			t->ocupadas[k / 64] &= ~(1ULL << (k % 64));
	}
	if (ocupar)
		t->libres -= n;
	else
		t->libres += n;
}

/* `n` páginas seguidas, con la alineación `alin` (en bytes) y sin cruzar `frontera` (0: sin límite) ni pasar de
   `alta`. NULL si no hay. */
static vm_page_t paginas_seguidas(size_t n, vm_paddr_t alta, size_t alin, vm_paddr_t frontera, int cero)
{
	if (n == 0 || n > PAGINAS_TROZO)
		return NULL;
	if (alin < PAGE_SIZE)
		alin = PAGE_SIZE;
	cerrar(&cerrojo_fisica);
	for (int vuelta = 0; vuelta < 2; vuelta++) {
		for (int j = 0; j < num_trozos; j++) {
			struct trozo *t = trozos[j];
			if (t->libres < n || t->entero)
				continue;
			for (size_t i = 0; i + n <= t->paginas; i++) {
				vm_paddr_t pa = t->bus + i * PAGE_SIZE;
				if ((pa & (alin - 1)) != 0)
					continue;
				if (pa + n * PAGE_SIZE - 1 > alta)
					break;
				if (frontera && (pa / frontera) != ((pa + n * PAGE_SIZE - 1) / frontera))
					continue;
				size_t k = 0;
				while (k < n && !ocupada(t, i + k))
					k++;
				if (k < n) {
					i += k;
					continue;
				}
				marcar(t, i, n, 1);
				abrir(&cerrojo_fisica);
				vm_page_t m = &t->vm[i];
				for (size_t q = 0; q < n; q++) {
					m[q].ref_count = 1;
					m[q].object = NULL;
					if (cero)
						__builtin_memset(PHYS_TO_DMAP(m[q].phys_addr), 0, PAGE_SIZE);
				}
				return m;
			}
		}
		if (vuelta == 0) {
			size_t largo = n * PAGE_SIZE > alin ? n * PAGE_SIZE : alin;
			largo = largo < PLAT_TROZO_MAX ? PLAT_TROZO_MAX : largo;
			if (trozo_nuevo(largo) == NULL && trozo_nuevo(round_page(n * PAGE_SIZE)) == NULL)
				break;
		}
	}
	abrir(&cerrojo_fisica);
	return NULL;
}

/* Un trozo entero de `largo` bytes para un solo dueño (objetos de GEM): sus páginas. NULL si no hay. */
vm_page_t fbsd_trozo_entero(size_t largo)
{
	cerrar(&cerrojo_fisica);
	struct trozo *t = trozo_nuevo(round_page(largo));
	if (t) {
		marcar(t, 0, t->paginas, 1);
		t->entero = 1;
	}
	abrir(&cerrojo_fisica);
	if (t == NULL)
		return NULL;
	for (size_t q = 0; q < t->paginas; q++)
		t->vm[q].ref_count = 1;
	return t->vm;
}

static void soltar_paginas(vm_page_t m, size_t n)
{
	cerrar(&cerrojo_fisica);
	struct trozo *t = trozo_de(m->phys_addr);
	if (t == NULL)
		fbsd_panico("soltar páginas: %#lx no es de ningún trozo", (unsigned long)m->phys_addr);
	marcar(t, (m->phys_addr - t->bus) / PAGE_SIZE, n, 0);
	/* Un trozo entero (un objeto GEM) se devuelve al sistema al soltar su última página, y no se reparte otra vez: un
	   programa puede tenerlo aún proyectado (mmap), y entonces vería lo del siguiente dueño. */
	int devolver = t->entero && t->libres == t->paginas;
	if (devolver) {
		int i = 0;
		while (trozos[i] != t)
			i++;
		num_trozos--;
		for (; i < num_trozos; i++)
			trozos[i] = trozos[i + 1];
		physmem -= t->paginas;
	}
	abrir(&cerrojo_fisica);
	if (devolver) {
		plat_trozo_soltar(t->numero, t->bus);
		fbsd_normal_soltar(t->vm);
		fbsd_normal_soltar(t);
	}
}

long fbsd_trozo_numero(vm_page_t m, size_t *paginas)
{
	cerrar(&cerrojo_fisica);
	struct trozo *t = trozo_de(m->phys_addr);
	long n = t ? t->numero : -1;
	if (t)
		*paginas = t->paginas;
	abrir(&cerrojo_fisica);
	return n;
}

vm_page_t vm_page_alloc_noobj(int req)
{
	return paginas_seguidas(1, ~(vm_paddr_t)0, PAGE_SIZE, 0, req & VM_ALLOC_ZERO);
}

vm_page_t vm_page_alloc_noobj_contig(int req, u_long npages, vm_paddr_t low, vm_paddr_t high, u_long alignment,
    vm_paddr_t boundary, vm_memattr_t memattr)
{
	return paginas_seguidas(npages, high, alignment, boundary, req & VM_ALLOC_ZERO);
}

vm_page_t vm_page_alloc_noobj_contig_domain(int domain, int req, u_long npages, vm_paddr_t low, vm_paddr_t high,
    u_long alignment, vm_paddr_t boundary, vm_memattr_t memattr)
{
	return paginas_seguidas(npages, high, alignment, boundary, req & VM_ALLOC_ZERO);
}

int vm_page_reclaim_contig(int req, u_long npages, vm_paddr_t low, vm_paddr_t high, u_long alignment,
    vm_paddr_t boundary)
{
	return ENOMEM;
}

void vm_wait(vm_object_t obj) { plat_dormir_us(1000); }
u_int vm_free_count(void) { return 65536; }

void vm_page_free(vm_page_t m)
{
	m->ref_count = 0;
	soltar_paginas(m, 1);
}

bool vm_page_unwire_noq(vm_page_t m)
{
	u_int antes = __atomic_fetch_sub(&m->ref_count, 1, __ATOMIC_ACQ_REL);
	if (VPRC_WIRE_COUNT(antes) == 0)
		fbsd_panico("vm_page_unwire_noq: página %#lx sin atar", (unsigned long)m->phys_addr);
	return VPRC_WIRE_COUNT(antes) == 1;
}

void vm_page_unwire(vm_page_t m, uint8_t queue)
{
	if (vm_page_unwire_noq(m))
		vm_page_free(m);
}

void pmap_page_set_memattr(vm_page_t m, vm_memattr_t ma) { m->md.pv_memattr = ma; }
bool pmap_page_is_mapped(vm_page_t m) { return false; }
void pmap_remove_all(vm_page_t m) { }

/* --- kmem y contigmalloc: páginas seguidas vistas por la DMAP --- */

void *kmem_alloc_contig(vm_size_t size, int flags, vm_paddr_t low, vm_paddr_t high, u_long alignment,
    vm_paddr_t boundary, vm_memattr_t memattr)
{
	vm_page_t m = paginas_seguidas(atop(round_page(size)), high, alignment, boundary, 1);
	return m ? PHYS_TO_DMAP(m->phys_addr) : NULL;
}

void kmem_free(void *addr, vm_size_t size)
{
	if (addr == NULL)
		return;
	vm_page_t m = PHYS_TO_VM_PAGE(DMAP_TO_PHYS((vm_offset_t)addr));
	if (m == NULL)
		fbsd_panico("kmem_free: %p no es de la DMAP", addr);
	for (size_t i = 0; i < atop(round_page(size)); i++)
		m[i].ref_count = 0;
	soltar_paginas(m, atop(round_page(size)));
}

/*
    El kmalloc de la LinuxKPI (linux_slab.c) pide con contigmalloc lo que pasa de una página, solo para que sea seguido
    en la memoria física, y lo suelta con free. Aquí no hace falta: va al montón, con caché. Si fuera a los trozos de
    DMA, que DashOS proyecta sin caché, los cerrojos de dentro (las estructuras grandes de DRM y de v3d los llevan)
    fallarían en la Pi 5: las instrucciones exclusivas (LDAXR/STXR) en memoria sin caché dan un aborto externo
    (medido en la placa, G3). Y free no sabría soltarlo.
*/
extern struct malloc_type M_KMALLOC[1];

static void *kmalloc_grande(unsigned long size, int flags)
{
	void *p = fbsd_normal(size, PAGE_SIZE);
	if (p == NULL && (flags & M_WAITOK))
		fbsd_panico("kmalloc(%lu): no queda memoria", size);
	return p;
}

void *contigmalloc(unsigned long size, struct malloc_type *type, int flags, vm_paddr_t low, vm_paddr_t high,
    unsigned long alignment, vm_paddr_t boundary)
{
	if (type == M_KMALLOC && alignment <= PAGE_SIZE)
		return kmalloc_grande(size, flags);
	return kmem_alloc_contig(size, flags, low, high, alignment, boundary, VM_MEMATTR_DEFAULT);
}

void *contigmalloc_domainset(unsigned long size, struct malloc_type *type, struct domainset *ds, int flags,
    vm_paddr_t low, vm_paddr_t high, unsigned long alignment, vm_paddr_t boundary)
{
	return contigmalloc(size, type, flags, low, high, alignment, boundary);
}

void contigfree(void *addr, unsigned long size, struct malloc_type *type)
{
	if (type == M_KMALLOC && addr != NULL && (uintptr_t)addr >= PLAT_NORMAL_BASE)
		fbsd_normal_soltar(addr);
	else
		kmem_free(addr, size);
}

/*
    --- Objetos de memoria virtual: solo los del shmem de la LinuxKPI ---
    shmem_file_setup (linux_shmemfs.c) crea uno por objeto GEM y lo suelta al cerrar el fichero. Aquí no guardan páginas:
    las de los objetos GEM salen de trozos de DMA (drm_gem_get_pages en drm_extra.c). Basta con crearlo, contar sus
    referencias y soltarlo.
*/
MALLOC_DEFINE(M_OBJETO_VM, "objeto_vm", "vm_object del shmem");

vm_object_t vm_pager_allocate(objtype_t type, void *handle, vm_ooffset_t size, vm_prot_t prot, vm_ooffset_t off,
    struct ucred *cred)
{
	vm_object_t o = malloc(sizeof(*o), M_OBJETO_VM, M_WAITOK | M_ZERO);
	rw_init(&o->lock, "objeto_vm");
	o->type = type;
	o->size = atop(round_page(size));
	refcount_init(&o->ref_count, 1);
	return o;
}

void vm_object_deallocate(vm_object_t o)
{
	if (o != NULL && refcount_release(&o->ref_count))
		free(o, M_OBJETO_VM);
}

/* --- Vistas (kva y pmap_qenter): trozos enteros proyectados en fila --- */

void *kva_alloc(vm_size_t size)
{
	uintptr_t va = reservar_va(round_page(size));
	return (void *)va;
}

void kva_free(void *addr, vm_size_t size) { }

/* Qué trozo está proyectado en cada vista (para pmap_qremove y pmap_kextract). */
struct vista {
	uintptr_t va;
	struct trozo *t;
	struct vista *siguiente;
};
static struct vista *vistas;

void pmap_qenter(void *va, vm_page_t *ma, int count)
{
	uintptr_t v = (uintptr_t)va;
	int i = 0;
	while (i < count) {
		struct trozo *t = buscar_trozo(ma[i]->phys_addr);
		if (t == NULL || ma[i] != &t->vm[0] || i + (int)t->paginas > count)
			goto mal;
		for (size_t k = 1; k < t->paginas; k++)
			if (ma[i + k] != &t->vm[k])
				goto mal;
		if (plat_trozo_proyectar(t->numero, v) != 0)
			fbsd_panico("pmap_qenter: no se pudo proyectar el trozo %ld en %#lx", t->numero, v);
		struct vista *w = fbsd_normal(sizeof(*w), 16);
		w->va = v;
		w->t = t;
		cerrar(&cerrojo_fisica);
		w->siguiente = vistas;
		vistas = w;
		abrir(&cerrojo_fisica);
		v += t->paginas * PAGE_SIZE;
		i += t->paginas;
	}
	return;
mal:
	fbsd_panico("pmap_qenter: la página %d de %d no empieza un trozo entero seguido (DashOS solo proyecta trozos "
	    "enteros de DMA)", i, count);
}

void pmap_qremove(void *va, int count)
{
	uintptr_t ini = (uintptr_t)va, fin = ini + (size_t)count * PAGE_SIZE;
	cerrar(&cerrojo_fisica);
	for (struct vista **p = &vistas; *p;) {
		struct vista *w = *p;
		if (w->va >= ini && w->va < fin) {
			*p = w->siguiente;
			plat_quitar(w->va);
			fbsd_normal_soltar(w);
		} else
			p = &w->siguiente;
	}
	abrir(&cerrojo_fisica);
}

vm_paddr_t pmap_kextract(vm_offset_t va)
{
	if (va >= DMAP_MIN_ADDRESS && va < DMAP_MAX_ADDRESS)
		return DMAP_TO_PHYS(va);
	vm_paddr_t pa = 0;
	cerrar(&cerrojo_fisica);
	for (struct vista *w = vistas; w; w = w->siguiente)
		if (va >= w->va && va < w->va + w->t->paginas * PAGE_SIZE)
			pa = w->t->bus + (va - w->va);
	abrir(&cerrojo_fisica);
	return pa;
}

bool pmap_klookup(vm_offset_t va, vm_paddr_t *pa)
{
	vm_paddr_t p = pmap_kextract(va);
	if (pa)
		*pa = p;
	return p != 0 && buscar_trozo(p) != NULL;
}

/* Registros de un aparato (ioremap): los da drm/aparatos.c. */
void *pmap_mapdev_attr(vm_paddr_t pa, vm_size_t size, vm_memattr_t ma)
{
	return fbsd_registros(pa, size);
}

void pmap_unmapdev(void *va, vm_size_t size) { }

/* --- Lo de la memoria virtual de FreeBSD que aquí no hay (mmap de procesos, objetos de vm, páginas de usuario) --- */

#define NO_HAY(firma, ...) firma { fbsd_panico("%s: no hay en DashOS", __func__); }
NO_HAY(vm_page_t vm_page_getfake(vm_paddr_t paddr, vm_memattr_t memattr))
NO_HAY(void vm_page_initfake(vm_page_t m, vm_paddr_t paddr, vm_memattr_t memattr))
NO_HAY(void vm_page_updatefake(vm_page_t m, vm_paddr_t paddr, vm_memattr_t memattr))
NO_HAY(bool vm_page_busy_acquire(vm_page_t m, int allocflags))
NO_HAY(void vm_page_xunbusy_hard(vm_page_t m))
NO_HAY(void vm_page_dirty_KBI(vm_page_t m))
NO_HAY(void vm_page_valid(vm_page_t m))
NO_HAY(bool vm_page_remove(vm_page_t m))
NO_HAY(void vm_page_replace(vm_page_t mnew, vm_object_t object, vm_pindex_t pindex, vm_page_t mold))
NO_HAY(vm_page_t vm_page_grab_iter(vm_object_t object, vm_pindex_t pindex, int allocflags, struct pctrie_iter *pages))
NO_HAY(int vm_page_grab_valid(vm_page_t *mp, vm_object_t object, vm_pindex_t pindex, int allocflags))
NO_HAY(void vm_page_iter_init(struct pctrie_iter *pages, vm_object_t object))
NO_HAY(void vm_page_iter_limit_init(struct pctrie_iter *pages, vm_object_t object, vm_pindex_t limit))
NO_HAY(int vm_page_iter_insert(vm_page_t m, vm_object_t object, vm_pindex_t pindex, struct pctrie_iter *pages))
NO_HAY(vm_page_t pmap_extract_and_hold(pmap_t pmap, vm_offset_t va, vm_prot_t prot))
NO_HAY(void vm_object_page_remove(vm_object_t object, vm_pindex_t start, vm_pindex_t end, int options))
NO_HAY(int vm_object_set_memattr(vm_object_t object, vm_memattr_t memattr))
