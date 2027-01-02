/* SPDX-License-Identifier: MPL-2.0 */
/*
    DashOS, gráficas nativas (docs/GPU_NATIVA_LOOP.md, G4): el protocolo del servicio "drm", entre el proceso del
    controlador (drm/servicio.c) y los programas (posix/linux/src/drm.rs, que lo lleva igual en Rust). Todo en
    little-endian. Lo explica docs/referencia/servicios.md, "drm".

    Una **conexión** es un open() de /dev/dri/renderD128. Sus llamadas van por **vías**: un canal y una ventana de
    memoria de 64 KB que pone el programa. Por una vía va una llamada a la vez; con varias, varios hilos del programa
    llaman a la vez (uno espera a la GPU mientras otro le manda trabajo).

    Los argumentos de un ioctl llevan a menudo punteros a más datos del programa, distintos en cada controlador. El
    servicio no ve la memoria del programa: cuando el controlador copia de ella o a ella (copyin, copyout), se lo pide
    al programa por la misma vía, que está esperando la respuesta. Así vale para cualquier controlador sin conocer sus
    ioctl.

    Algunos ioctl dan un descriptor de fichero (un syncobj o un sync_file) o lo toman. El número que va por aquí es el de
    la tabla de la conexión en el servicio: el programa lo cambia por un descriptor suyo, y no vale en otra conexión.
*/
#ifndef DASHOS_PROTOCOLO_DRM_H
#define DASHOS_PROTOCOLO_DRM_H

#define DRM_VENTANA         65536u   /* lo que mide la ventana de una vía */
#define DRM_VENTANA_COPIAS  16384u   /* antes, el argumento del ioctl; desde aquí, las copias */
#define DRM_COPIA_MAX       (DRM_VENTANA - DRM_VENTANA_COPIAS)

/* Del programa al servicio. El mensaje: u32 orden, u32 a, u64 b, u64 c (24 bytes). */
#define DRM_ABRIR           1u   /* por el canal "drm": llaves, el canal de la vía y su ventana. Contesta por la vía
                                    DRM_HECHO, y en b, el secreto de la conexión */
#define DRM_VIA             2u   /* por el canal "drm", con las mismas llaves: otra vía de la conexión del secreto b */
#define DRM_IOCTL           3u   /* a: la petición (como la de Linux); el argumento, al principio de la ventana */
#define DRM_MMAP            4u   /* b: el desplazamiento; c: el largo. Contesta DRM_TROZOS (los que hagan falta) y DRM_HECHO */
#define DRM_COPIADO         5u   /* a: 0 o el error de una copia pedida */
#define DRM_IOCTL_DE        6u   /* como DRM_IOCTL, sobre el descriptor b de la conexión (un sync_file) */
#define DRM_CERRAR          7u   /* cierra el descriptor b de la conexión */

/* Del servicio al programa, con la misma forma. */
#define DRM_HECHO           16u  /* a: el resultado (i32, errores en negativo, como Linux) */
#define DRM_COPIA_DENTRO    17u  /* trae `a` bytes de la dirección b del programa a la ventana (desde COPIAS) */
#define DRM_COPIA_FUERA     18u  /* lleva `a` bytes de la ventana (desde COPIAS) a la dirección b del programa */
#define DRM_TROZOS          19u  /* a: cuántas llaves de memoria van (hasta 8), seguidas; se proyectan una tras otra */

#define DRM_MENSAJE         24u
#define DRM_LLAVES_MAX      8

#endif
