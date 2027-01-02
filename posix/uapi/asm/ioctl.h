/* SPDX-License-Identifier: MPL-2.0 */
/* DashOS: el número de una petición de ioctl, como en Linux para x86-64 y AArch64 (man 2 ioctl_list): 2 bits de sentido
   (1, el programa da datos; 2, los recibe), 14 de largo, 8 de tipo y 8 de número. Escrito a mano desde el manual. */
#ifndef DASHOS_ASM_IOCTL_H
#define DASHOS_ASM_IOCTL_H

#define _IOC_NONE   0U
#define _IOC_WRITE  1U
#define _IOC_READ   2U

#define _IOC(sentido, tipo, numero, largo) \
	(((unsigned)(sentido) << 30) | ((unsigned)(largo) << 16) | ((unsigned)(tipo) << 8) | (unsigned)(numero))
#define _IOC_DIR(p)   (((p) >> 30) & 3U)
#define _IOC_SIZE(p)  (((p) >> 16) & 0x3fffU)
#define _IOC_TYPE(p)  (((p) >> 8) & 0xffU)
#define _IOC_NR(p)    ((p) & 0xffU)

#define _IO(t, n)        _IOC(_IOC_NONE, t, n, 0)
#define _IOR(t, n, que)  _IOC(_IOC_READ, t, n, sizeof(que))
#define _IOW(t, n, que)  _IOC(_IOC_WRITE, t, n, sizeof(que))
#define _IOWR(t, n, que) _IOC(_IOC_READ | _IOC_WRITE, t, n, sizeof(que))

#endif
