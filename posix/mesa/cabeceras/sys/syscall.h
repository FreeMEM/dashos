/* SPDX-License-Identifier: MPL-2.0 */
/* DashOS, para Mesa: la de relibc y el número de gettid (AArch64), que le falta. */
#include_next <sys/syscall.h>
#ifndef SYS_gettid
#define SYS_gettid 178
#endif
