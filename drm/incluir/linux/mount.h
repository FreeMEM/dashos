/* SPDX-License-Identifier: MPL-2.0 */
/*
    DashOS, gráficas nativas (docs/GPU_NATIVA_LOOP.md): lo de la LinuxKPI y lo que piden los controladores para montar
    un tmpfs propio (v3d, con páginas enormes). DashOS no lo tiene: get_fs_type da NULL y el controlador sigue sin él.
*/
#ifndef DASHOS_LINUX_MOUNT_H
#define DASHOS_LINUX_MOUNT_H

#include_next <linux/mount.h>
#include <linux/err.h>

struct file_system_type { const char *name; };
#define SB_KERNMOUNT (1 << 22)
static inline struct file_system_type *get_fs_type(const char *nombre) { return NULL; }
static inline struct vfsmount *vfs_kern_mount(struct file_system_type *t, int marcas, const char *nombre, void *datos)
{ return ERR_PTR(-ENODEV); }

#endif
