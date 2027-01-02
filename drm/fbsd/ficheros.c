/* SPDX-License-Identifier: MPL-2.0 */
/*
    DashOS, gráficas nativas (docs/GPU_NATIVA_LOOP.md): los descriptores de fichero del FreeBSD mínimo. dma-buf,
    syncobj y sync_file dan sus objetos como descriptores (struct file). Cada programa tiene su tabla, que pone el
    servicio de DRM en el hilo que lo atiende (struct fbsd_usuario): así no llega a los de otro. Los demás hilos usan la
    del proceso. Escrito desde file(9) y las cabeceras.
*/
#include <sys/param.h>
#include <sys/systm.h>
#include <sys/kernel.h>
#include <sys/lock.h>
#include <sys/mutex.h>
#include <sys/proc.h>
#include <sys/file.h>
#include <sys/filedesc.h>
#include <sys/malloc.h>
#include <sys/refcount.h>
#include <sys/capsicum.h>
#include "fbsd.h"

static struct fbsd_ficheros del_proceso;
static struct mtx cerrojo_tabla;
static int iniciada;
const cap_rights_t cap_no_rights;

MALLOC_DEFINE(M_FICHERO, "fichero", "struct file");

static void iniciar(void)
{
	if (!__atomic_load_n(&iniciada, __ATOMIC_ACQUIRE)) {
		static volatile uint32_t una;
		if (__atomic_exchange_n(&una, 1, __ATOMIC_ACQ_REL) == 0) {
			mtx_init(&cerrojo_tabla, "descriptores", NULL, MTX_DEF);
			__atomic_store_n(&iniciada, 1, __ATOMIC_RELEASE);
		}
		while (!__atomic_load_n(&iniciada, __ATOMIC_ACQUIRE))
			;
	}
}

/* La tabla del hilo que llama. */
static struct file **la_tabla(void)
{
	struct fbsd_usuario *u = fbsd_hilo_actual()->usuario;
	return (struct file **)(u != NULL && u->ficheros != NULL ? u->ficheros->de : del_proceso.de);
}

int _falloc_noinstall(struct thread *td, struct file **resultfp, u_int n)
{
	struct file *fp = malloc(sizeof(*fp), M_FICHERO, M_WAITOK | M_ZERO);
	refcount_init(&fp->f_count, n);
	fp->f_cred = td ? td->td_ucred : NULL;
	*resultfp = fp;
	return 0;
}

int finstall(struct thread *td, struct file *fp, int *resultfd, int flags, struct filecaps *fcaps)
{
	struct file **tabla = la_tabla();
	iniciar();
	mtx_lock(&cerrojo_tabla);
	for (int i = 0; i < FBSD_DESCRIPTORES; i++)
		if (tabla[i] == NULL) {
			if (!fhold(fp))
				fbsd_panico("finstall: fichero sin referencias");
			tabla[i] = fp;
			mtx_unlock(&cerrojo_tabla);
			*resultfd = i;
			return 0;
		}
	mtx_unlock(&cerrojo_tabla);
	return EMFILE;
}

int falloc_caps(struct thread *td, struct file **resultfp, int *resultfd, int flags, struct filecaps *fcaps)
{
	struct file *fp;
	int error = _falloc_noinstall(td, &fp, 1);
	if (error)
		return error;
	if (resultfd != NULL) {
		error = finstall(td, fp, resultfd, flags, fcaps);
		if (error) {
			fdrop(fp, td);
			return error;
		}
	}
	if (resultfp != NULL)
		*resultfp = fp;
	else
		fdrop(fp, td);
	return 0;
}

void finit(struct file *fp, u_int flag, short type, void *data, const struct fileops *ops)
{
	fp->f_data = data;
	fp->f_flag = flag;
	fp->f_type = type;
	__atomic_store_n(&fp->f_ops, ops, __ATOMIC_RELEASE);
}

void fdclose(struct thread *td, struct file *fp, int idx)
{
	struct file **tabla = la_tabla();
	iniciar();
	mtx_lock(&cerrojo_tabla);
	int es = idx >= 0 && idx < FBSD_DESCRIPTORES && tabla[idx] == fp;
	if (es)
		tabla[idx] = NULL;
	mtx_unlock(&cerrojo_tabla);
	if (es)
		fdrop(fp, td);
}

int fget_unlocked(struct thread *td, int fd, const cap_rights_t *needrightsp, struct file **fpp)
{
	iniciar();
	if (fd < 0 || fd >= FBSD_DESCRIPTORES)
		return EBADF;
	struct file **tabla = la_tabla();
	mtx_lock(&cerrojo_tabla);
	struct file *fp = tabla[fd];
	if (fp && !fhold(fp))
		fp = NULL;
	mtx_unlock(&cerrojo_tabla);
	if (fp == NULL)
		return EBADF;
	*fpp = fp;
	return 0;
}

int fget(struct thread *td, int fd, const cap_rights_t *rightsp, struct file **fpp)
{
	return fget_unlocked(td, fd, rightsp, fpp);
}

/* Cuando se suelta la última referencia (fdrop). */
int _fdrop(struct file *fp, struct thread *td)
{
	int error = 0;
	if (fp->f_ops != NULL && fp->f_ops->fo_close != NULL)
		error = fp->f_ops->fo_close(fp, td);
	free(fp, M_FICHERO);
	return error;
}

/* Cerrar el descriptor `fd` (el servicio de DRM, cuando un programa cierra el suyo). */
int fbsd_cerrar(int fd)
{
	struct file *fp;
	int error = fget_unlocked(curthread, fd, NULL, &fp);
	if (error)
		return error;
	fdclose(curthread, fp, fd);
	fdrop(fp, curthread);
	return 0;
}

void fbsd_cerrar_todos(struct fbsd_ficheros *t)
{
	iniciar();
	for (int i = 0; i < FBSD_DESCRIPTORES; i++) {
		mtx_lock(&cerrojo_tabla);
		struct file *fp = t->de[i];
		t->de[i] = NULL;
		mtx_unlock(&cerrojo_tabla);
		if (fp != NULL)
			fdrop(fp, curthread);
	}
}

/* Las operaciones que no valen para un tipo de fichero (file(9)). */
int invfo_rdwr(struct file *fp, struct uio *uio, struct ucred *cred, int flags, struct thread *td) { return EOPNOTSUPP; }
int invfo_truncate(struct file *fp, off_t length, struct ucred *cred, struct thread *td) { return EINVAL; }
int invfo_ioctl(struct file *fp, u_long com, void *data, struct ucred *cred, struct thread *td) { return ENOTTY; }
int invfo_poll(struct file *fp, int events, struct ucred *cred, struct thread *td) { return 0; }
int invfo_kqfilter(struct file *fp, struct knote *kn) { return EINVAL; }
int invfo_chmod(struct file *fp, mode_t mode, struct ucred *cred, struct thread *td) { return EINVAL; }
int invfo_chown(struct file *fp, uid_t uid, gid_t gid, struct ucred *cred, struct thread *td) { return EINVAL; }
int invfo_sendfile(struct file *fp, int sockfd, struct uio *hdr_uio, struct uio *trl_uio, off_t offset, size_t nbytes,
    off_t *sent, int flags, struct thread *td)
{
	return EINVAL;
}
