/* SPDX-License-Identifier: MPL-2.0 */
/* DashOS (docs/GPU_NATIVA_LOOP.md): lo de drm_managed.h que drm-kmod no tiene. Lo da drm/drm_extra.c. */
#ifndef DASHOS_DRM_MANAGED_H
#define DASHOS_DRM_MANAGED_H
#include_next <drm/drm_managed.h>

struct mutex;
/* mutex_init, y mutex_destroy cuando se suelte el aparato de DRM. */
int drmm_mutex_init(struct drm_device *dev, struct mutex *lock);
#endif
