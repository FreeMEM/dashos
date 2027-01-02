/* SPDX-License-Identifier: MPL-2.0 */
/* DashOS, para Mesa: la de relibc y los sellos de un fichero en memoria. Los números, los de Linux (man 2 fcntl). */
#include_next <fcntl.h>
#ifndef F_ADD_SEALS
#define F_ADD_SEALS 1033
#define F_GET_SEALS 1034
#define F_SEAL_SEAL 1
#define F_SEAL_SHRINK 2
#define F_SEAL_GROW 4
#define F_SEAL_WRITE 8
#endif
