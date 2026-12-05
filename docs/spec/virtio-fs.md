# virtio-fs y el protocolo FUSE: el aparato de las carpetas compartidas de la caja Linux

Especificación de sala limpia. La escribe el analista leyendo la norma virtio de OASIS, la cabecera
`include/uapi/linux/fuse.h`, el controlador `fs/fuse/` de Linux y la documentación de virtiofsd. Quien implemente no
necesita ni debe leer el código de Linux: todo lo necesario tiene que estar aquí. Nada de este documento se ha
probado aún en DashOS.

El encargo es la decisión S7 (`docs/diseño/S7-linux.md`, "Ficheros"; `docs/diseño/S4b-organizacion.md`, "Rutas"):
el Linux de la caja ve `Home:` del usuario como `/home/<usuario>`. DashOS hace de **aparato** (el servidor de
ficheros, lo que en Linux hace virtiofsd); el Linux invitado es el **controlador** (el cliente FUSE). El aparato vive
en el VMM de la caja (`caja-linux/vmm/src/virtio/`), al lado de `consola.rs`, `bloque.rs` o `sonido.rs`, y usa sus
mismas piezas: `ColaPartida`, `Cadena`, el lector y el escritor de cadenas y el trait `AparatoVirtio`.

## 0. Origen y convenciones

- **Norma virtio**: OASIS "Virtual I/O Device (VIRTIO) Version 1.2", y el borrador 1.3, sección 5.11 "File System
  Device" (en el repositorio de la norma, `device-types/fs/description.tex`). Se cita así: [V §5.11.x]. Licencia de
  la norma: OASIS, modo de propiedad intelectual "Non-Assertion"; se puede implementar libremente.
- **Cabecera FUSE**: `include/uapi/linux/fuse.h` de Linux. Su licencia es doble: `(GPL-2.0 WITH Linux-syscall-note)
  OR BSD-2-Clause` (línea SPDX del fichero; el texto BSD va dentro de la cabecera, con el aviso de copyright de
  Miklos Szeredi). Es una interfaz entre el kernel y el espacio de usuario; aquí solo se describen sus campos y
  valores en prosa y tablas. Se ha mirado en dos versiones: la de Linux 6.18.63 (protocolo 7.45, la del kernel que
  usa la caja, en `~/.cache/dashos-caja-linux/linux-6.18.63`) y la de Linux 7.3 (protocolo 7.46). Todo lo que usa
  este documento es igual en las dos. Se cita así: [H `nombre`].
- **Cabecera virtio-fs**: `include/uapi/linux/virtio_fs.h`, licencia `(GPL-2.0 WITH Linux-syscall-note) OR
  BSD-3-Clause`. Se cita así: [H virtio_fs.h].
- **Controlador de Linux** (solo lo ha leído el analista): `fs/fuse/virtio_fs.c`, `inode.c`, `dir.c`, `file.c`,
  `readdir.c`, `dev.c`, `xattr.c` de Linux 6.18.63, licencia GPL-2.0. De ahí sale cómo se comporta el invitado: qué
  manda, en qué orden, qué comprueba de las respuestas y qué hace con cada error. Se cita así: [L `función`]. Ni una
  línea de ese código pasa a DashOS; solo el comportamiento, en prosa.
- **virtiofsd** 1.14 (el servidor de referencia, en Rust; licencias Apache-2.0 y BSD-3-Clause): su README, para las
  políticas de caché y lo que ofrece por defecto. Se cita así: [virtiofsd].
- **Orden de bytes**: los registros y la configuración de virtio van siempre en little-endian (VIRTIO_F_VERSION_1).
  Los mensajes FUSE van en el orden del invitado [V §5.11.6]; los dos invitados de DashOS (AArch64 y x86-64) son
  little-endian. En este documento **todo número es little-endian** salvo que se diga otra cosa.
- **Tamaños**: u8, u16, u32, u64 sin signo; i32 e i64 con signo, complemento a dos. Desplazamientos en bytes desde el
  principio de la estructura. Ninguna estructura tiene relleno implícito: todos los huecos son campos explícitos
  (`padding`, `dummy`, `unused`), y todas miden un múltiplo de 8 [H, comentario "padded to 64bit boundary"].
- "Responder con error E" quiere decir: escribir solo la cabecera de salida, con `len` = 16 y `error` = −E (sección
  2.3).

## 1. El aparato virtio-fs

### 1.1. Identificación y colas

- **Device ID: 26** [V §5.11.1].
- **Colas** [V §5.11.2]:

| Índice | Nombre | Para qué |
|---|---|---|
| 0 | hiprio | Solo FUSE_FORGET, FUSE_BATCH_FORGET y FUSE_INTERRUPT. |
| 1 | notificaciones | Solo existe si se negocia VIRTIO_FS_F_NOTIFICATION. **No se ofrece**, así que no existe. |
| 1 .. n (sin notificaciones) | requests.0 .. requests.(n−1) | Todas las demás peticiones, incluido FUSE_INIT. |

  Sin VIRTIO_FS_F_NOTIFICATION, las colas de peticiones empiezan en el índice 1. Linux nombra la cola 0 "hiprio" y
  las siguientes "requests.0", "requests.1"... y crea exactamente 1 + `num_request_queues` colas (recortado al número
  de CPU del invitado) [L `virtio_fs_setup_vqs`].
- Todas las colas de peticiones son iguales; el orden entre colas distintas no está garantizado [V §5.11.4]. Con
  **una sola cola de peticiones** basta (`num_request_queues` = 1). Linux reparte las colas por CPU si hay varias;
  con una, todas las CPU usan la misma.
- La cola hiprio no debe quedarse esperando porque las de peticiones estén llenas o lentas [V §5.11.6.2]. En un
  aparato que atiende cada aviso en el acto, como los del VMM, esto se cumple solo.

### 1.2. Características (feature bits)

| Bit | Nombre | ¿Se ofrece? |
|---|---|---|
| 0 | VIRTIO_FS_F_NOTIFICATION | **No.** Linux 6.18 no lo conoce: su tabla de características de virtio-fs está vacía [L `feature_table`]. |
| 28 | VIRTIO_F_INDIRECT_DESC | **Sí, conviene.** Una lectura o escritura grande va en muchos descriptores (sección 2.1); con tablas indirectas ocupa una sola ranura de la cola. El VMM ya lo sabe tratar (`cola.rs`). |
| 29 | VIRTIO_F_EVENT_IDX | Opcional, como en los demás aparatos. |
| 32 | VIRTIO_F_VERSION_1 | La pone el transporte. |

Nada más. No hay características propias que hagan falta.

### 1.3. Espacio de configuración

[V §5.11.4], [H virtio_fs.h]. Se lee en little-endian; el invitado no escribe en él (la norma se lo prohíbe; el
aparato ignora cualquier escritura).

| Desp. | Tamaño | Campo | Valor |
|---|---|---|---|
| 0 | 36 | `tag` | Nombre del sistema de ficheros en UTF-8, relleno con bytes 0. Si ocupa los 36 bytes, no lleva 0 al final. |
| 36 | 4 | `num_request_queues` | Número de colas de peticiones; al menos 1. Se propone 1. |
| 40 | 4 | `notify_buf_size` | Solo existe con VIRTIO_FS_F_NOTIFICATION. Sin ella, no se cuenta: la configuración mide 40 bytes. |

Lo que Linux hace con la etiqueta [L `virtio_fs_read_tag`]: la corta en el primer byte 0 (o a los 36 bytes); si
queda vacía, o si tiene un salto de línea, rechaza el aparato. Dos aparatos con la misma etiqueta: el segundo no se
registra. Se propone la etiqueta `home` (ASCII, minúsculas, sin espacios: es lo que se escribe en `mount`).

### 1.4. Tamaño de las colas

Linux limita el tamaño de cada petición al de la cola: el máximo de páginas por petición es el tamaño de la cola de
peticiones menos 4 [L `virtio_fs_get_tree`, constante FUSE_HEADER_OVERHEAD = 4]. Si la cola mide 4 o menos, el
montaje falla. Con lo que se propone para INIT (32 páginas por petición, sección 3.1) basta una cola de peticiones de
**128** entradas. Para la hiprio, 128 también (cada olvido es una cadena de un solo descriptor).

### 1.5. Lo que no se hace

- **DAX** (la ventana de memoria compartida, región de memoria compartida de ID 0, y las peticiones
  FUSE_SETUPMAPPING y FUSE_REMOVEMAPPING): no. Sin ventana, el invitado usa READ y WRITE [V §5.11.7]. Las dos
  peticiones de DAX se responden con ENOSYS si llegan.
- **Notificaciones** (FUSE_NOTIFY_*, del aparato al invitado): no. Consecuencia: si algo de DashOS cambia un fichero
  de `Home:` mientras la caja lo tiene en caché, el invitado no se entera hasta que caduque su caché (sección 3.18).
- **Varias colas de peticiones**: no hace falta.
- **Bloqueos remotos** (GETLK, SETLK, SETLKW), **xattr**, **ACL POSIX**, **ioctl**, **poll**, **DAX**, **io_uring**,
  **passthrough**: no (sección 3.17).
- **Migración en vivo** [V §5.11.8]: no.

### 1.6. Lo que necesita el invitado

El kernel de la caja necesita `CONFIG_FUSE_FS=y` y `CONFIG_VIRTIO_FS=y`. **Hoy no los tiene**: en las
configuraciones de `~/.cache/dashos-caja-linux/linux-build-caja*` y `linux-build-arch` `CONFIG_FUSE_FS` no está
puesto, y en `linux-build` (la de la prueba con PCI) está `CONFIG_FUSE_FS` pero no `CONFIG_VIRTIO_FS`. La
configuración sale de `tools/caja_linux_invitado.py`. `CONFIG_FUSE_DAX` no hace falta. Un Linux de distribución trae
`virtiofs` como módulo.

## 2. El protocolo FUSE por la cola

### 2.1. Cómo va una petición en una cadena de descriptores

[V §5.11.6], [L `virtio_fs_enqueue_req`, `send_forget_request`].

Cada petición es **una cadena**. Primero van los descriptores que el aparato lee y después los que escribe (lo exige
virtio y ya lo comprueba `cola.rs`):

- **Parte legible** ("in", en el sentido de FUSE: lo que entra al servidor): la cabecera de entrada (40 bytes) y
  detrás los argumentos de la operación (su estructura fija, nombres, datos de WRITE...).
- **Parte escribible** ("out": lo que sale del servidor): la cabecera de salida (16 bytes) y detrás la respuesta de
  la operación (su estructura fija, datos de READ, entradas de READDIR...).

Las palabras "in" y "out" son las de FUSE, al revés que en virtio.

Cómo lo reparte Linux hoy (solo como dato; el aparato **no debe** depender de ello, virtio §2.6.4 "Message
Framing"): la cabecera de entrada en un descriptor; todos los argumentos fijos y nombres juntos en otro; los datos de
WRITE en un descriptor por página (o trozo de página). En la parte escribible: la cabecera de salida en un
descriptor; la estructura fija de respuesta en otro; los datos de READ o READDIR, uno por página. Una petición sin
argumentos (STATFS, DESTROY) solo tiene la cabecera en la parte legible.

El aparato trata cada parte como **un flujo de bytes continuo**, con el lector y el escritor de `Cadena`, sin mirar
dónde empieza o acaba cada descriptor.

Peticiones sin respuesta (FORGET y BATCH_FORGET): la cadena no tiene parte escribible. Se devuelve al anillo usado
con 0 bytes escritos.

**Bytes escritos en el anillo usado**: el número de bytes que el aparato escribió de verdad en la parte escribible
(16 + respuesta). Linux no lo mira: se fía del campo `len` de la cabecera de salida [L
`copy_args_from_argbuf`, `virtio_fs_request_complete`]. Por eso `len` tiene que ser exacto (sección 2.3).

**Orden de las respuestas**: el aparato puede devolver las cadenas en cualquier orden; el invitado las empareja por
la cadena, no por el orden. Atenderlas en el orden en que llegan, como hace el VMM, también vale.

### 2.2. Cabecera de entrada (fuse_in_header, 40 bytes)

[H `fuse_in_header`].

| Desp. | Tamaño | Campo | Significado |
|---|---|---|---|
| 0 | u32 | `len` | Bytes de toda la petición: 40 + argumentos. Linux lo pone exacto. |
| 4 | u32 | `opcode` | La operación (tabla 6.1). |
| 8 | u64 | `unique` | Identificador de la petición. Se copia tal cual en la respuesta. |
| 16 | u64 | `nodeid` | El objeto sobre el que se opera (sección 2.5). En las operaciones de directorio (LOOKUP, CREATE, MKDIR, UNLINK, RMDIR, RENAME...), el directorio padre. |
| 24 | u32 | `uid` | uid del proceso del invitado que hace la llamada. |
| 28 | u32 | `gid` | gid de ese proceso. |
| 32 | u32 | `pid` | pid (tgid) de ese proceso. |
| 36 | u16 | `total_extlen` | Largo de las extensiones al final de la petición, en unidades de 8 bytes. Solo hay extensiones si se negocian FUSE_SECURITY_CTX o FUSE_CREATE_SUPP_GROUP, que aquí no se negocian: tiene que valer 0. |
| 38 | u16 | `padding` | 0. |

Detalles:

- `unique`: Linux los genera de 2 en 2 (pares); el bit 0 marca una petición FUSE_INTERRUPT y el bit 63
  (FUSE_UNIQUE_RESEND) una petición reenviada, solo si se negocia FUSE_HAS_RESEND [H, comentarios]. El aparato no
  interpreta `unique`: lo devuelve.
- `uid` y `gid` valen 0xFFFFFFFF (FUSE_INVALID_UIDGID) en INIT y DESTROY; en FORGET valen 0 [L
  `fuse_force_creds`, `virtio_fs_send_forget`]. Para qué sirven aquí: sección 3.19.
- Los argumentos de cada operación empiezan en el byte 40 y acaban en `len`.

### 2.3. Cabecera de salida (fuse_out_header, 16 bytes)

[H `fuse_out_header`].

| Desp. | Tamaño | Campo | Significado |
|---|---|---|---|
| 0 | u32 | `len` | Bytes de toda la respuesta: 16 + lo que sigue. **Con error, 16.** |
| 4 | i32 | `error` | 0 si salió bien; si no, el errno de Linux en negativo (−2 es ENOENT). |
| 8 | u64 | `unique` | El de la petición. |

Reglas:

- `error` va entre −511 y 0. El camino de `/dev/fuse` de Linux rechaza lo que caiga fuera; el de virtio no lo
  comprueba y devolvería el número tal cual al programa [L `fuse_dev_do_write`, `fuse_simple_request`]. Un valor
  positivo se tomaría como un número de bytes. Nunca se manda un error positivo.
- Con error, no se escribe nada después de la cabecera.
- `len` nunca es menor que 16. Linux calcula lo que queda restando 16 sin comprobar [L `copy_args_from_argbuf`]: un
  `len` menor rompería al invitado.
- `len` nunca es mayor que lo escrito de verdad, ni que el espacio escribible de la cadena.
- Para respuestas de tamaño fijo (fuse_entry_out, fuse_attr_out...), se escribe la estructura completa. Para las de
  tamaño variable (READ, READDIR, READDIRPLUS e INIT), `len` − 16 es el tamaño que el invitado toma como bueno.
- Los errno son los de Linux genérico (`asm-generic/errno*.h`), iguales en AArch64 y x86-64 (tabla 6.5).

### 2.4. Cómo leer los argumentos

- La parte legible tiene que medir al menos 40 bytes, y `len` de la cabecera tiene que estar entre 40 y el total
  legible. Si no, se responde con error EINVAL (si hay sitio para la cabecera de salida) y se sigue con la siguiente
  cadena. Lo legible que pase de `len` se ignora.
- Cada operación lee su estructura fija; si `len` − 40 no llega a su tamaño, error EINVAL.
- **Nombres**: van detrás de la estructura fija, cada uno terminado en un byte 0. Linux manda el largo exacto del
  nombre más 1. Un nombre se toma hasta el primer 0; si no hay 0 antes de `len`, error EINVAL. Lo que quede después
  del último nombre esperado se ignora.
- Ningún argumento lleva relleno de alineación entre la estructura fija y los nombres.

### 2.5. nodeid, generación, ino y fh

- **nodeid** (u64): el nombre de un objeto (fichero o directorio) mientras el invitado lo conoce. Lo elige el
  aparato al responder LOOKUP, CREATE, MKDIR (y MKNOD, SYMLINK, LINK, READDIRPLUS). **El 1 es siempre la raíz**
  (FUSE_ROOT_ID) y el invitado lo usa sin preguntar. El **0** no es un objeto: en LOOKUP quiere decir "no existe"
  (sección 3.3) y en READDIRPLUS "sin datos de esta entrada".
- **Generación** (u64): junto al nodeid, tiene que ser única durante toda la vida del sistema de ficheros [H
  `fuse_entry_out`, comentario]. Si un nodeid se reutiliza para otro objeto, la generación tiene que cambiar; si no,
  el invitado confunde los dos. Lo más simple: **nunca reutilizar nodeid** (contador de 64 bits que solo sube) y
  generación 0 siempre. La raíz lleva generación 0; Linux avisa y la pone a 0 si no [L `fuse_lookup_name`].
- **Cuenta de búsquedas** (nlookup): cada respuesta correcta que entrega un nodeid (LOOKUP, CREATE, MKDIR, MKNOD,
  SYMLINK, LINK y cada entrada de READDIRPLUS con nodeid distinto de 0 y nombre distinto de "." y "..") suma 1 a la
  cuenta de ese nodeid en el aparato. FORGET resta. Cuando llega a 0, el aparato puede olvidar el nodeid. La raíz no
  se olvida nunca.
- **ino** (en fuse_attr y en las entradas de directorio): el número de inodo que ven los programas (`stat`, `ls
  -i`). No tiene por qué ser el nodeid. Tiene que ser estable para un mismo objeto y distinto entre objetos vivos;
  `find`, `du`, `tar` o git lo usan para detectar enlaces y ciclos. Si el sistema de ficheros de DashOS tiene un
  identificador propio y estable por objeto, ese; si no, el nodeid.
- **Un mismo objeto, un mismo nodeid**: si un objeto se busca por dos nombres (por ejemplo, "Foo" y "foo" en una
  carpeta que no distingue mayúsculas, sección 5.6), hay que devolver el mismo nodeid las dos veces, mientras el
  invitado no lo haya olvidado. Si se devolvieran dos nodeid, el invitado vería dos ficheros distintos con la misma
  caché.
- **fh** (u64): el manejador de un fichero o directorio abierto. Lo elige el aparato en OPEN, OPENDIR y CREATE; el
  invitado lo devuelve en READ, WRITE, FLUSH, FSYNC, RELEASE, READDIR... Es opaco para el invitado. Un valor
  cualquiera vale, pero el aparato tiene que comprobar cada uno que recibe (sección 5.3).

## 3. Las operaciones

En cada operación: el `nodeid` de la cabecera, los argumentos (después de los 40 bytes de cabecera) y la respuesta
(después de los 16 bytes de la cabecera de salida). Las estructuras comunes van primero.

### 3.0. Estructuras comunes

**fuse_attr, 88 bytes** [H `fuse_attr`]:

| Desp. | Tamaño | Campo | Qué poner |
|---|---|---|---|
| 0 | u64 | `ino` | Sección 2.5. |
| 8 | u64 | `size` | Tamaño en bytes. Linux rechaza más de 2^63 − 1 (respuesta inválida, EIO al programa) [L `fuse_valid_size`]. |
| 16 | u64 | `blocks` | Bloques de **512 bytes** ocupados (lo que da `du`). Si no se sabe, el tamaño redondeado hacia arriba a 512 y dividido por 512. |
| 24 | u64 | `atime` | Último acceso, segundos desde 1970-01-01 UTC. |
| 32 | u64 | `mtime` | Última modificación de datos, segundos. |
| 40 | u64 | `ctime` | Último cambio de metadatos, segundos. Si DashOS no lo guarda, igual que `mtime`. |
| 48 | u32 | `atimensec` | Nanosegundos de `atime` (0 a 999 999 999). |
| 52 | u32 | `mtimensec` | Nanosegundos de `mtime`. |
| 56 | u32 | `ctimensec` | Nanosegundos de `ctime`. |
| 60 | u32 | `mode` | Tipo (bits S_IF*, tabla 6.4) y permisos (bits 0o7777). |
| 64 | u32 | `nlink` | Enlaces: 1 para ficheros; 2 para directorios (o 2 + subdirectorios, si se sabe). |
| 68 | u32 | `uid` | Dueño, en números del invitado (sección 3.19). |
| 72 | u32 | `gid` | Grupo, en números del invitado. |
| 76 | u32 | `rdev` | 0 (no hay ficheros de dispositivo). |
| 80 | u32 | `blksize` | Tamaño de bloque preferido para E/S; se propone 4096. Con 0, Linux usa el del montaje (512 en virtiofs). |
| 84 | u32 | `flags` | 0. (Bit 0 FUSE_ATTR_SUBMOUNT y bit 1 FUSE_ATTR_DAX, que aquí no se usan.) |

Linux comprueba en cada respuesta con atributos [L `fuse_invalid_attr`, `fuse_valid_type`]: que el tipo sea uno de
los siete válidos (fichero, directorio, enlace simbólico, carácter, bloque, FIFO, socket) y que `size` no pase de
2^63 − 1. Si no, el programa recibe EIO. Si el tipo de un nodeid conocido cambia (era fichero y ahora dice
directorio), Linux marca el inodo como malo y todo lo que se haga con él da EIO [L `fuse_do_getattr`,
`fuse_stale_inode`]: un objeto que cambia de tipo en DashOS tiene que tener un nodeid nuevo.

**fuse_entry_out, 128 bytes** [H `fuse_entry_out`]:

| Desp. | Tamaño | Campo | Qué poner |
|---|---|---|---|
| 0 | u64 | `nodeid` | Sección 2.5. Nunca 1 (Linux da EIO si LOOKUP devuelve la raíz [L `fuse_lookup`]; CREATE, MKDIR... lo rechazan [L `invalid_nodeid`]). |
| 8 | u64 | `generation` | Sección 2.5. |
| 16 | u64 | `entry_valid` | Cuánto puede el invitado recordar el nombre → nodeid, segundos. |
| 24 | u64 | `attr_valid` | Cuánto puede recordar los atributos, segundos. |
| 32 | u32 | `entry_valid_nsec` | Nanosegundos de `entry_valid`. |
| 36 | u32 | `attr_valid_nsec` | Nanosegundos de `attr_valid`. |
| 40 | 88 | `attr` | fuse_attr del objeto. |

**fuse_attr_out, 104 bytes** [H `fuse_attr_out`]:

| Desp. | Tamaño | Campo | Qué poner |
|---|---|---|---|
| 0 | u64 | `attr_valid` | Segundos de validez de los atributos. |
| 8 | u32 | `attr_valid_nsec` | Nanosegundos. |
| 12 | u32 | `dummy` | 0. |
| 16 | 88 | `attr` | fuse_attr. |

**fuse_open_out, 16 bytes** [H `fuse_open_out`]:

| Desp. | Tamaño | Campo | Qué poner |
|---|---|---|---|
| 0 | u64 | `fh` | Manejador nuevo. |
| 8 | u32 | `open_flags` | Banderas FOPEN_* (tabla 6.3). Se propone **0**: el invitado tira su caché de páginas del fichero en cada apertura (coherencia "al cerrar, al abrir"), y se puede hacer `mmap` del fichero. No poner FOPEN_DIRECT_IO (rompe `mmap` compartido, que usan sqlite, los ejecutables y muchos programas) ni FOPEN_KEEP_CACHE (el invitado no vería cambios hechos por DashOS). |
| 12 | i32 | `backing_id` | 0 (solo vale con FUSE_PASSTHROUGH). |

### 3.1. FUSE_INIT (26): abrir la sesión

[H `fuse_init_in`, `fuse_init_out`], [L `fuse_new_init`, `process_init_reply`], [V §5.11.6].

Es la primera petición, por una cola de peticiones. Una sola INIT vale para todas las colas.

**Argumentos: fuse_init_in**. Mide 64 bytes desde el protocolo 7.36 (Linux 5.17); antes, 16. El aparato acepta los
dos tamaños: lee los 16 primeros y, si `len` − 40 ≥ 20, también `flags2`.

| Desp. | Tamaño | Campo | Significado |
|---|---|---|---|
| 0 | u32 | `major` | Versión mayor del invitado: 7. |
| 4 | u32 | `minor` | Versión menor del invitado (45 en Linux 6.18, 46 en 7.3). |
| 8 | u32 | `max_readahead` | Lectura anticipada máxima que quiere el invitado, en bytes. |
| 12 | u32 | `flags` | Bits 0 a 31 de lo que el invitado sabe hacer (tabla 6.2). |
| 16 | u32 | `flags2` | Bits 32 a 63, si el bit 30 (FUSE_INIT_EXT) de `flags` está puesto. |
| 20 | 44 | `unused` | 0. |

**Orden de bytes**: la norma deja que el invitado elija el orden de bytes de FUSE; el aparato lo deduce del `opcode`
de la INIT [V §5.11.6]. Si `opcode` leído en little-endian vale 26, el invitado es little-endian. Si vale 436207616
(26 en el byte alto: FUSE_INIT_BSWAP_RESERVED [H `fuse_opcode`]), el invitado es big-endian. Los invitados de DashOS
son little-endian; un invitado big-endian se rechaza: el aparato pasa a DEVICE_NEEDS_RESET (o devuelve la cadena con
0 bytes escritos y no atiende nada más hasta que el invitado reinicie el aparato).

**Respuesta: fuse_init_out, 64 bytes**. Si el espacio escribible después de la cabecera de salida es menor que 64,
se escriben solo los bytes que caben y `len` lo dice; el invitado rellena el resto con ceros (Linux marca este
argumento como de tamaño variable [L `fuse_new_init`]).

| Desp. | Tamaño | Campo | Qué poner |
|---|---|---|---|
| 0 | u32 | `major` | 7. |
| 4 | u32 | `minor` | El menor de (`minor` del invitado, 36). |
| 8 | u32 | `max_readahead` | El menor de (el del invitado, 131072). |
| 12 | u32 | `flags` | Bits 0 a 31 aceptados: solo bits que el invitado ofreció. Lista abajo. |
| 16 | u16 | `max_background` | 0 (Linux deja su valor por defecto, 12). |
| 18 | u16 | `congestion_threshold` | 0 (por defecto, 9). |
| 20 | u32 | `max_write` | Bytes máximos de un WRITE. Se propone 131072. Linux nunca usa menos de 4096. |
| 24 | u32 | `time_gran` | Precisión de los tiempos que guarda DashOS, en nanosegundos (1 si guarda nanosegundos, 1 000 000 000 si solo segundos). Entre 1 y 10^9; 0 deja el valor por defecto. |
| 28 | u16 | `max_pages` | Páginas máximas por petición, si se acepta FUSE_MAX_PAGES. Se propone 32 (128 KiB). Linux lo recorta a (tamaño de la cola − 4) y a 256. |
| 30 | u16 | `map_alignment` | 0 (DAX). |
| 32 | u32 | `flags2` | Bits 32 a 63 aceptados. Se propone 0. |
| 36 | u32 | `max_stack_depth` | 0 (passthrough). |
| 40 | u16 | `request_timeout` | 0 (sin plazo). |
| 42 | 22 | `unused` | 0. |

**Versión**: si `major` del invitado no es 7, se responde con error EPROTO. Si su `minor` es menor que 23, también
EPROTO (antes de 7.23 cambian tamaños de estructuras y no existe RENAME2; esos kernels son de antes de 2015). Con
`minor` ≥ 23, todas las estructuras de este documento son las que usa el invitado.

Qué hace Linux con la respuesta [L `process_init_reply`]: si hay error o `major` no es 7, la conexión queda rota y
toda operación posterior devuelve error al programa (el montaje queda, pero inútil). Si no, toma como versión la
`minor` de la respuesta. Las banderas que mira son las de la respuesta; no comprueba que estuvieran en su oferta, así
que el aparato debe devolver solo bits ofrecidos.

**Banderas que conviene aceptar** (si el invitado las ofrece; Linux 6.18 ofrece todas estas):

| Bit | Nombre | Por qué |
|---|---|---|
| 0 | FUSE_ASYNC_READ | Permite varias lecturas a la vez y lectura anticipada asíncrona. Inofensivo. |
| 5 | FUSE_BIG_WRITES | Sin ella, Linux manda las escrituras de página en página (4 KiB). |
| 12 | FUSE_AUTO_INVAL_DATA | Al refrescar atributos, si cambiaron `mtime` o `size`, el invitado tira su caché de datos del fichero. Ayuda a ver cambios hechos desde DashOS. |
| 22 | FUSE_MAX_PAGES | Para que valga `max_pages`. Sin ella, 32 páginas por petición. |

**Opcional, en una segunda fase**:

| Bit | Nombre | Qué cambia |
|---|---|---|
| 13 | FUSE_DO_READDIRPLUS | El invitado lista directorios con READDIRPLUS (nombres y atributos juntos), y se ahorra un LOOKUP por entrada. |
| 14 | FUSE_READDIRPLUS_AUTO | Con la anterior: el invitado usa READDIRPLUS solo al empezar un listado o cuando ve que luego mira los atributos, y READDIR en el resto. |
| 3 | FUSE_ATOMIC_O_TRUNC | OPEN puede llegar con O_TRUNC y el aparato trunca. Sin ella, Linux quita O_TRUNC y manda luego un SETATTR de tamaño 0. Las dos formas valen. |

**Banderas que no hay que aceptar** (y por qué):

| Bit | Nombre | Por qué no |
|---|---|---|
| 1, 10 | FUSE_POSIX_LOCKS, FUSE_FLOCK_LOCKS | Sin ellas, los cerrojos son locales del invitado y no llegan GETLK/SETLK. |
| 4 | FUSE_EXPORT_SUPPORT | Haría llegar LOOKUP de "." y "..". |
| 6 | FUSE_DONT_MASK | Sin ella, el invitado aplica la umask antes de mandar el modo: el modo de CREATE y MKDIR llega ya listo. |
| 16 | FUSE_WRITEBACK_CACHE | El invitado guardaría escrituras y decidiría tamaños y tiempos él solo. Mucho más difícil de hacer coherente con DashOS. |
| 18 | FUSE_PARALLEL_DIROPS | No aporta con un aparato que atiende una petición tras otra. |
| 19, 28 | FUSE_HANDLE_KILLPRIV, _V2 | Sin ellas, el invitado quita él los bits setuid y setgid (con SETATTR). |
| 20 | FUSE_POSIX_ACL | Necesita xattr. |
| 23 | FUSE_CACHE_SYMLINKS | No hay enlaces simbólicos. |
| 26, 33 | FUSE_MAP_ALIGNMENT, FUSE_HAS_INODE_DAX | DAX. |
| 27 | FUSE_SUBMOUNTS | Solo para servir varios sistemas de ficheros bajo uno. |
| 29 | FUSE_SETXATTR_EXT | xattr. |
| 30 | FUSE_INIT_EXT | Solo hace falta para devolver `flags2`; con `flags2` = 0, no se pone. |
| 32, 34 | FUSE_SECURITY_CTX, FUSE_CREATE_SUPP_GROUP | Añadirían extensiones al final de CREATE y MKDIR (`total_extlen`). |
| 37 | FUSE_PASSTHROUGH | Solo para servidores dentro del mismo Linux. |
| 39 | FUSE_HAS_RESEND | Cambiaría el sentido del bit 63 de `unique`. |
| 40 | FUSE_ALLOW_IDMAP | Montajes con traducción de uid; no hace falta. |
| 41 | FUSE_OVER_IO_URING | Solo para `/dev/fuse`. |
| 42 | FUSE_REQUEST_TIMEOUT | Haría que el invitado diera por perdidas peticiones lentas. |

Los bits que el invitado anuncia de sí mismo sin esperar respuesta útil (FUSE_SPLICE_*, FUSE_HAS_IOCTL_DIR,
FUSE_ASYNC_DIO, FUSE_NO_OPEN_SUPPORT, FUSE_NO_OPENDIR_SUPPORT, FUSE_HAS_EXPIRE_ONLY, FUSE_DIRECT_IO_ALLOW_MMAP,
FUSE_ABORT_ERROR, FUSE_EXPLICIT_INVAL_DATA, FUSE_NO_EXPORT_SUPPORT) tampoco se devuelven.

Respuesta propuesta para un Linux 6.18: `flags` = bits 0, 5, 12 y 22 = 0x00401021; `flags2` = 0.

Una INIT nueva con la sesión abierta termina la sesión anterior y abre otra [V §5.11.6]: el aparato olvida todos los
nodeid y fh (como en DESTROY) y responde como a la primera. Cualquier otra petición antes de la primera INIT se
responde con error EIO (Linux no manda nada antes; las espera hasta tener la respuesta de INIT).

### 3.2. FUSE_DESTROY (38): cerrar la sesión

[L `fuse_send_destroy`]. Llega al desmontar, por una cola de peticiones, después de los FORGET y RELEASE pendientes.
`nodeid` 0, sin argumentos. Respuesta: solo la cabecera, sin error. El aparato cierra todos los ficheros abiertos que
queden, olvida todos los nodeid salvo la raíz y espera una INIT nueva (el mismo invitado puede volver a montar).

Un reinicio del aparato (el invitado escribe 0 en Status) hace lo mismo sin respuesta.

### 3.3. FUSE_LOOKUP (1): buscar un nombre

[L `fuse_lookup_init`, `fuse_lookup_name`].

- `nodeid`: el directorio.
- Argumentos: el nombre, terminado en 0 (sin estructura fija).
- Respuesta: fuse_entry_out (128 bytes). Suma 1 a la cuenta de búsquedas del nodeid devuelto.

Si el nombre no existe: error ENOENT. Otra forma, que Linux también entiende, es responder sin error con
`nodeid` = 0 y un `entry_valid`: el invitado recuerda que no existe durante ese tiempo. **No se propone**: con
carpetas que no distinguen mayúsculas, y con DashOS creando ficheros por su lado, recordar ausencias da sorpresas
(sección 5.6). Con ENOENT el invitado no recuerda nada.

Si `nodeid` es un fichero y no un directorio: ENOTDIR. Si el nombre es "." o "..": sección 5.2.

### 3.4. FUSE_FORGET (2) y FUSE_BATCH_FORGET (42): olvidar

Llegan por la cola hiprio y **no tienen respuesta** (la cadena se devuelve con 0 bytes escritos).

- **FORGET**: `nodeid` el objeto; argumentos fuse_forget_in (8 bytes): `nlookup` u64 en el desplazamiento 0, lo que
  hay que restar a su cuenta. Linux manda cada FORGET en una cadena de un solo descriptor de 48 bytes (cabecera más
  argumento) [L `virtio_fs_send_forget`].
- **BATCH_FORGET**: `nodeid` 0; argumentos fuse_batch_forget_in (8 bytes: `count` u32 en 0, `dummy` u32 en 4) y
  detrás `count` entradas fuse_forget_one de 16 bytes (`nodeid` u64 en 0, `nlookup` u64 en 8). Linux no la usa por
  virtio-fs (solo por `/dev/fuse`), pero la norma la permite en la hiprio; se trata igual, entrada a entrada, sin
  pasar de lo que cabe en `len`.

Reglas: si `nlookup` es mayor que la cuenta, la cuenta queda en 0. Un nodeid desconocido, el 0 o la raíz se ignoran.
Cuando la cuenta llega a 0 y no hay ningún fh abierto sobre el objeto, el aparato suelta lo que tuviera de él.

### 3.5. FUSE_GETATTR (3): atributos

- `nodeid`: el objeto.
- Argumentos: fuse_getattr_in, 16 bytes: `getattr_flags` u32 en 0 (bit 0, FUSE_GETATTR_FH: el campo `fh` es válido),
  `dummy` u32 en 4, `fh` u64 en 8.
- Respuesta: fuse_attr_out (104 bytes).

El `fh` se puede ignorar (los atributos son los del objeto). Es la primera petición después de INIT en casi todos los
montajes: el invitado crea la raíz sin preguntar y la pide en cuanto alguien la mira (sección 4).

### 3.6. FUSE_SETATTR (4): cambiar atributos

[H `fuse_setattr_in`, FATTR_*], [L `fuse_do_setattr`].

- `nodeid`: el objeto.
- Argumentos: fuse_setattr_in, 88 bytes:

| Desp. | Tamaño | Campo | Significado |
|---|---|---|---|
| 0 | u32 | `valid` | Qué campos valen (máscara FATTR_*, abajo). |
| 4 | u32 | `padding` | |
| 8 | u64 | `fh` | Manejador, si FATTR_FH. |
| 16 | u64 | `size` | Nuevo tamaño, si FATTR_SIZE. |
| 24 | u64 | `lock_owner` | Si FATTR_LOCKOWNER; ignorar. |
| 32 | u64 | `atime` | Segundos, si FATTR_ATIME. |
| 40 | u64 | `mtime` | Segundos, si FATTR_MTIME. |
| 48 | u64 | `ctime` | Segundos, si FATTR_CTIME. |
| 56 | u32 | `atimensec` | |
| 60 | u32 | `mtimensec` | |
| 64 | u32 | `ctimensec` | |
| 68 | u32 | `mode` | Si FATTR_MODE: permisos (y el tipo, que se ignora). |
| 72 | u32 | `unused4` | |
| 76 | u32 | `uid` | Si FATTR_UID. |
| 80 | u32 | `gid` | Si FATTR_GID. |
| 84 | u32 | `unused5` | |

- Máscara `valid`:

| Bit | Nombre | Qué hacer |
|---|---|---|
| 0 | FATTR_MODE | Poner los permisos `mode` & 0o777 (sección 3.19 para los bits altos). |
| 1 | FATTR_UID | Sección 3.19: solo se admite el uid que ya tiene; otro, EPERM. |
| 2 | FATTR_GID | Igual con el gid. |
| 3 | FATTR_SIZE | Truncar o alargar (con ceros) a `size`. En un directorio, EISDIR. |
| 4 | FATTR_ATIME | Poner `atime`/`atimensec`; si además FATTR_ATIME_NOW, la hora actual. |
| 5 | FATTR_MTIME | Poner `mtime`/`mtimensec`; si además FATTR_MTIME_NOW, la hora actual. |
| 6 | FATTR_FH | El campo `fh` es válido (llamada sobre un fichero abierto, como `ftruncate`). Se puede ignorar o usar; si se usa, se comprueba. |
| 7 | FATTR_ATIME_NOW | Ver bit 4. |
| 8 | FATTR_MTIME_NOW | Ver bit 5. |
| 9 | FATTR_LOCKOWNER | Ignorar. |
| 10 | FATTR_CTIME | Sin caché de escritura diferida Linux no lo manda. Ignorar o poner `ctime`. |
| 11 | FATTR_KILL_SUIDGID | Solo con FUSE_HANDLE_KILLPRIV_V2; ignorar. |

- Respuesta: fuse_attr_out con los atributos **después** del cambio.

Varios bits a la vez se aplican todos. Si uno falla, se responde con su error (lo que ya se aplicó se queda; Linux
no espera atomicidad aquí). `truncate` y `O_TRUNC` (sin FUSE_ATOMIC_O_TRUNC) llegan como FATTR_SIZE; `touch`, como
FATTR_ATIME|FATTR_MTIME con o sin _NOW; `chmod`, como FATTR_MODE.

### 3.7. FUSE_OPEN (14) y FUSE_OPENDIR (27): abrir

[L `fuse_send_open`, `fuse_file_open`].

- `nodeid`: el fichero (OPEN) o el directorio (OPENDIR).
- Argumentos: fuse_open_in, 8 bytes: `flags` u32 en 0 (las banderas de `open()` del invitado), `open_flags` u32 en 4
  (bit 0, FUSE_OPEN_KILL_SUIDGID, solo con KILLPRIV_V2: ignorar).
- Respuesta: fuse_open_out (16 bytes, sección 3.0).

**Ojo con `flags`**: son las banderas O_* de la arquitectura del invitado, y no todas valen lo mismo en AArch64 y en
x86-64 (O_DIRECTORY, O_NOFOLLOW, O_DIRECT y O_LARGEFILE cambian; tabla 6.6). El aparato solo mira las que coinciden:
el modo de acceso (`flags` & 3: 0 lectura, 1 escritura, 2 las dos), O_TRUNC (0o1000, solo si se aceptó
FUSE_ATOMIC_O_TRUNC) y O_APPEND (0o2000). Linux ya quita O_CREAT, O_EXCL y O_NOCTTY antes de mandar OPEN. Con
O_APPEND, Linux manda igualmente el desplazamiento correcto (el final) en cada WRITE; el aparato puede escribir donde
dice `offset`.

OPEN sobre un directorio: EISDIR. OPENDIR sobre un fichero: ENOTDIR. Pedir escritura sin permiso: EACCES (aunque
Linux ya comprueba los permisos con los atributos, ver sección 3.19).

Si OPEN u OPENDIR responden ENOSYS, Linux deja de mandarlos y abre sin preguntar, con fh 0 [L `fuse_file_open`]. No
se propone: el aparato quiere saber qué está abierto.

OPENDIR es buen momento para tomar la foto del directorio que usará READDIR (sección 3.10).

### 3.8. FUSE_READ (15): leer

- `nodeid`: el fichero.
- Argumentos: fuse_read_in, 40 bytes:

| Desp. | Tamaño | Campo | Significado |
|---|---|---|---|
| 0 | u64 | `fh` | Manejador de OPEN. |
| 8 | u64 | `offset` | Desde dónde. |
| 16 | u32 | `size` | Cuántos bytes como mucho. |
| 20 | u32 | `read_flags` | Bit 1, FUSE_READ_LOCKOWNER: ignorar. |
| 24 | u64 | `lock_owner` | Ignorar. |
| 32 | u32 | `flags` | Banderas de apertura del fichero; ignorar. |
| 36 | u32 | `padding` | |

- Respuesta: los datos, sin estructura. `len` = 16 + bytes leídos.

Reglas: se leen como mucho el menor de (`size`, espacio escribible − 16). **Una lectura corta quiere decir fin de
fichero**: Linux, al recibir menos de lo pedido en una lectura de su caché de páginas, recorta su idea del tamaño del
fichero a ese punto [L `fuse_short_read`]. Así que se lee todo lo pedido salvo que se llegue al final. Con `offset`
en el final o más allá, 0 bytes (respuesta de 16 bytes, sin error). Un `size` mayor que `max_pages` × 4096 no lo
manda Linux; si llega, se recorta.

### 3.9. FUSE_WRITE (16): escribir

- `nodeid`: el fichero.
- Argumentos: fuse_write_in, 40 bytes, y detrás los datos:

| Desp. | Tamaño | Campo | Significado |
|---|---|---|---|
| 0 | u64 | `fh` | Manejador de OPEN o CREATE, abierto para escribir. |
| 8 | u64 | `offset` | Dónde. |
| 16 | u32 | `size` | Bytes de datos que siguen. |
| 20 | u32 | `write_flags` | Bit 0 FUSE_WRITE_CACHE (escritura diferida desde la caché: el `fh` puede ser cualquiera abierto para escribir de ese objeto), bit 1 FUSE_WRITE_LOCKOWNER, bit 2 FUSE_WRITE_KILL_SUIDGID. Se pueden ignorar todos. |
| 24 | u64 | `lock_owner` | Ignorar. |
| 32 | u32 | `flags` | Banderas de apertura; ignorar. |
| 36 | u32 | `padding` | |

- Respuesta: fuse_write_out, 8 bytes: `size` u32 en 0 (bytes escritos), `padding` u32 en 4.

Reglas: `size` tiene que ser exactamente `len` − 80 (40 de cabecera y 40 de fuse_write_in) y no pasar de `max_write`;
si no, EINVAL. `offset` + `size` no puede pasar de 2^63 − 1: EFBIG. Si el disco se llena: ENOSPC (o escribir lo que
quepa y devolver ese número). La respuesta nunca dice más bytes que `size`: Linux lo toma como error EIO [L
`fuse_send_write`, `fuse_perform_write`]. Escribir más allá del final alarga el fichero con ceros en el hueco.

### 3.10. FUSE_READDIR (28) y FUSE_READDIRPLUS (44): listar

[H `fuse_dirent`, `fuse_direntplus`, FUSE_DIRENT_ALIGN], [L `fuse_readdir_uncached`, `parse_dirfile`,
`parse_dirplusfile`, `fuse_direntplus_link`].

- `nodeid`: el directorio.
- Argumentos: fuse_read_in (40 bytes, como READ), con el `fh` de OPENDIR, el `offset` de dónde seguir y el `size`
  máximo de la respuesta (entre 4096 y `max_pages` × 4096).
- Respuesta: entradas seguidas, sin estructura delante. `len` = 16 + bytes de entradas. **0 bytes = fin del
  listado.**

**Entrada de READDIR (fuse_dirent)**:

| Desp. | Tamaño | Campo | Significado |
|---|---|---|---|
| 0 | u64 | `ino` | El ino del objeto (sección 2.5), el que `readdir()` da en `d_ino`. |
| 8 | u64 | `off` | El desplazamiento **de la entrada siguiente** (abajo). |
| 16 | u32 | `namelen` | Largo del nombre en bytes, sin 0 final. |
| 20 | u32 | `type` | Tipo de la entrada, `(mode & 0o170000) >> 12`: 4 directorio, 8 fichero, 10 enlace simbólico; 0 si no se sabe (tabla 6.4). |
| 24 | namelen | `name` | El nombre, sin 0 final. |
| ... | 0 a 7 | relleno | Ceros hasta que la entrada mida un múltiplo de 8. |

Largo de una entrada: 24 + `namelen`, redondeado hacia arriba a múltiplo de 8.

**Entrada de READDIRPLUS (fuse_direntplus)**: primero un fuse_entry_out completo (128 bytes) y detrás un fuse_dirent
igual que el de arriba. El nombre empieza en el byte 152 de la entrada. Largo: 152 + `namelen`, redondeado a
múltiplo de 8.

Reglas comunes:

- **Solo entradas enteras.** Se añaden mientras quepan en el menor de (`size`, espacio escribible − 16). La primera
  que no cabe se deja para la siguiente petición.
- **`off` es un marcador del siguiente**: Linux, después de dar una entrada al programa, guarda su `off` y lo manda
  como `offset` en la siguiente READDIR [L `parse_dirfile`]. Con `offset` 0 se empieza desde el principio. Por eso
  ningún `off` puede ser 0 (el listado volvería a empezar sin fin). Lo más simple: numerar las entradas desde 1, y
  `off` de la entrada k (contando desde 1) = k; la petición con `offset` = k empieza por la entrada k + 1.
- **Estabilidad**: los marcadores tienen que seguir valiendo entre peticiones del mismo `fh`, aunque DashOS cambie el
  directorio mientras tanto. Se propone una foto de la lista de nombres al abrir (OPENDIR) o al pedir `offset` 0, que
  vive con el `fh` y se suelta en RELEASEDIR. Si DashOS borra una entrada de la foto antes de listarla, se puede
  saltar o darla igual (los programas lo toleran: con una LOOKUP posterior verán que no existe).
- **"." y ".."**: Linux no se las inventa; las da el servidor, como virtiofsd. Se proponen como las dos primeras
  (`off` 1 y 2), con `type` 4. El `ino` de "." es el del directorio; el de "..", el del padre (en la raíz, el de la
  propia raíz, para no enseñar nada de fuera).
- `namelen` 0, mayor que 4095, o un nombre con '/' hacen que Linux dé EIO al programa y abandone el listado [L
  `parse_dirfile`]. Un nombre de DashOS que no se pueda representar (sección 5.6) se salta.
- Si no cabe ni la primera entrada pendiente: con nombres de hasta 255 bytes y `size` ≥ 4096 no puede pasar. Si
  pasara, error EINVAL.

Reglas de READDIRPLUS:

- Cada entrada con `nodeid` distinto de 0, salvo "." y "..", cuenta como una búsqueda: suma 1 a la cuenta de su
  nodeid, como LOOKUP. Si el invitado no puede usar alguna, manda él mismo el FORGET [L `parse_dirplusfile`].
- Para "." y "..": fuse_entry_out todo a ceros (`nodeid` 0). Linux las ignora para la caché sin contar nada.
- `nodeid` 0 en otra entrada quiere decir "sin datos": el invitado solo apunta nombre y tipo. Sirve para entradas
  que fallen al leer sus atributos.
- El `nodeid` no puede ser 1 (EIO y FORGET) y los atributos tienen que ser válidos (sección 3.0).

### 3.11. FUSE_RELEASE (18) y FUSE_RELEASEDIR (29): cerrar

- `nodeid`: el objeto.
- Argumentos: fuse_release_in, 24 bytes: `fh` u64 en 0, `flags` u32 en 8 (banderas de apertura), `release_flags` u32
  en 12 (bit 0 FUSE_RELEASE_FLUSH, bit 1 FUSE_RELEASE_FLOCK_UNLOCK), `lock_owner` u64 en 16.
- Respuesta: solo la cabecera.

Llega una vez por apertura, cuando se cierra la última referencia (después de todos los FLUSH). El aparato suelta el
`fh` (y la foto del directorio). Linux la manda en segundo plano y no mira el error. Con FUSE_RELEASE_FLUSH, vaciar
lo pendiente antes de cerrar. Un `fh` desconocido: EBADF, sin más consecuencias.

### 3.12. FUSE_FLUSH (25): vaciar al cerrar un descriptor

- `nodeid`: el fichero.
- Argumentos: fuse_flush_in, 24 bytes: `fh` u64 en 0, `unused` u32 en 8, `padding` u32 en 12, `lock_owner` u64 en
  16.
- Respuesta: solo la cabecera.

Llega en **cada** `close()` del invitado, no solo en el último. Es donde un programa se entera de un error de
escritura diferida, así que si DashOS guarda escrituras pendientes, se escriben aquí y se devuelve su error. Si
responde ENOSYS, Linux deja de mandarla [L `fuse_flush`]; vale también.

### 3.13. FUSE_FSYNC (20) y FUSE_FSYNCDIR (30): llevar al disco

- `nodeid`: el objeto.
- Argumentos: fuse_fsync_in, 16 bytes: `fh` u64 en 0, `fsync_flags` u32 en 8 (bit 0, FUSE_FSYNC_FDATASYNC: solo
  datos), `padding` u32 en 12.
- Respuesta: solo la cabecera.

Pide que lo escrito llegue al disco de verdad. Se responde cuando DashOS lo confirme. ENOSYS hace que Linux deje de
mandarla y dé por buenos los `fsync` [L `fuse_fsync_common`]: **no se propone**, porque los programas (editores,
bases de datos, git) confían en `fsync` para no perder datos.

Parecida: **FUSE_SYNCFS (50)**, `nodeid` la raíz, argumentos fuse_syncfs_in (8 bytes, `padding`), sin respuesta más
que la cabecera; llega con `sync` o `syncfs` en el invitado. Se propone vaciar todo lo de `Home:` y responder 0. Con
ENOSYS, Linux deja de mandarla [L `fuse_sync_fs`].

### 3.14. FUSE_CREATE (35): crear y abrir

[L `fuse_create_open`].

- `nodeid`: el directorio.
- Argumentos: fuse_create_in, 16 bytes, y detrás el nombre terminado en 0:

| Desp. | Tamaño | Campo | Significado |
|---|---|---|---|
| 0 | u32 | `flags` | Banderas de `open()` (con O_CREAT; O_EXCL si se pidió). Solo valen las comunes (sección 3.7). |
| 4 | u32 | `mode` | Tipo (S_IFREG) y permisos, con la umask ya aplicada. |
| 8 | u32 | `umask` | La umask del proceso; ignorar (ya está aplicada). |
| 12 | u32 | `open_flags` | Ignorar. |

- Respuesta: fuse_entry_out (128 bytes) y detrás fuse_open_out (16 bytes): 144 bytes. Suma 1 a la cuenta de
  búsquedas.

Reglas: si el nombre ya existe y `flags` tiene O_EXCL (0o200), EEXIST. Si existe sin O_EXCL, se abre el que hay (y
se trunca si viene O_TRUNC). Si lo que existe es un directorio, EISDIR. Linux comprueba que la respuesta sea un
fichero normal, con nodeid distinto de 0 y de 1, y atributos válidos; si no, EIO [L `fuse_create_open`].

Si CREATE responde ENOSYS, Linux cambia a MKNOD + OPEN para siempre [L `fuse_create_open`]. No se propone.

### 3.15. FUSE_MKDIR (9), FUSE_UNLINK (10), FUSE_RMDIR (11)

**MKDIR**:

- `nodeid`: el directorio padre.
- Argumentos: fuse_mkdir_in, 8 bytes (`mode` u32 en 0, con la umask aplicada y sin el tipo; `umask` u32 en 4), y el
  nombre terminado en 0.
- Respuesta: fuse_entry_out del directorio nuevo. Suma 1 a la cuenta.
- Errores: EEXIST si el nombre existe (sea lo que sea).

**UNLINK** (borrar un fichero):

- `nodeid`: el directorio. Argumentos: el nombre terminado en 0. Respuesta: solo la cabecera.
- Si es un directorio: EISDIR. Si no existe: ENOENT.
- El nodeid del fichero borrado **no** se olvida: el invitado mandará FORGET cuando quiera. Si el fichero sigue
  abierto en el invitado, POSIX dice que se sigue pudiendo leer y escribir por su `fh` hasta el último RELEASE
  (sección 7, duda 2).

**RMDIR** (borrar un directorio):

- `nodeid`: el padre. Argumentos: el nombre terminado en 0. Respuesta: solo la cabecera.
- Si no está vacío: ENOTEMPTY. Si no es un directorio: ENOTDIR. Sobre la raíz no puede llegar (no tiene nombre).

### 3.16. FUSE_RENAME (12) y FUSE_RENAME2 (45): renombrar y mover

[L `fuse_rename2`, `fuse_rename_common`].

- `nodeid`: el directorio de origen.
- Argumentos:
  - RENAME: fuse_rename_in, 8 bytes (`newdir` u64 en 0: el nodeid del directorio de destino), el nombre viejo
    terminado en 0 y el nombre nuevo terminado en 0.
  - RENAME2: fuse_rename2_in, 16 bytes (`newdir` u64 en 0, `flags` u32 en 8, `padding` u32 en 12) y los dos nombres
    igual.
- Respuesta: solo la cabecera.

Linux usa RENAME cuando `rename()` no lleva banderas, y RENAME2 solo cuando las lleva [L `fuse_rename2`]. Banderas
de RENAME2:

| Bit | Nombre | Qué hacer |
|---|---|---|
| 0 | RENAME_NOREPLACE | Si el destino existe, EEXIST. Se propone hacerla (`mv -n`, y muchos programas la usan para guardar sin pisar). |
| 1 | RENAME_EXCHANGE | Intercambiar los dos. Se propone EINVAL. |
| 2 | RENAME_WHITEOUT | Para overlayfs. EINVAL. |
| otros | | EINVAL. |

Si RENAME2 responde ENOSYS, Linux deja de mandarla y da EINVAL a los programas [L `fuse_rename2`]; responder EINVAL
solo a las banderas que no se hacen es mejor.

Semántica POSIX de `rename` (la que esperan los programas):

- Si el destino existe y es un fichero, y el origen es un fichero, el destino se sustituye, de golpe. Es la forma
  normal de guardar de los editores (escriben en un temporal y renombran encima).
- Si el destino es un directorio vacío y el origen un directorio, se sustituye; si no está vacío, ENOTEMPTY.
- Fichero sobre directorio: EISDIR. Directorio sobre fichero: ENOTDIR.
- Mover un directorio dentro de sí mismo o de un descendiente: EINVAL.
- Origen y destino el mismo objeto (o el mismo nombre en el mismo directorio): no hacer nada y responder 0. Ojo con
  las carpetas que no distinguen mayúsculas: "foo" → "Foo" en la misma carpeta es un cambio de nombre de verdad y
  tiene que funcionar.
- El nodeid del objeto movido no cambia.

### 3.17. FUSE_STATFS (17) y FUSE_ACCESS (34)

**STATFS** (lo de `df`):

- `nodeid`: un objeto cualquiera del montaje. Sin argumentos.
- Respuesta: fuse_statfs_out = fuse_kstatfs, 80 bytes:

| Desp. | Tamaño | Campo | Qué poner |
|---|---|---|---|
| 0 | u64 | `blocks` | Bloques totales, en unidades de `frsize`. |
| 8 | u64 | `bfree` | Bloques libres. |
| 16 | u64 | `bavail` | Bloques libres para el usuario (cuota). |
| 24 | u64 | `files` | Nodos totales (si no hay límite, un número grande o 0). |
| 32 | u64 | `ffree` | Nodos libres. |
| 40 | u32 | `bsize` | Tamaño de bloque preferido (4096). |
| 44 | u32 | `namelen` | Largo máximo de un nombre en bytes (se propone 255; sección 5.2). |
| 48 | u32 | `frsize` | Tamaño de la unidad de `blocks` (4096). |
| 52 | u32 | `padding` | 0. |
| 56 | 24 | `spare` | 0. |

  Linux devuelve el error tal cual al programa si STATFS falla [L `fuse_statfs`]; muchos gestores de ficheros y
  programas de instalación la llaman. Hay que hacerla.

**ACCESS** (lo de `access()`):

- `nodeid`: el objeto. Argumentos: fuse_access_in, 8 bytes (`mask` u32 en 0: R_OK 4, W_OK 2, X_OK 1, F_OK 0;
  `padding` u32 en 4). Respuesta: solo la cabecera (0 si se permite, EACCES si no).
- virtiofs monta siempre con `default_permissions` [L `virtio_fs_ctx_set_defaults`]: el invitado comprueba los
  permisos él solo con `mode`, `uid` y `gid` de los atributos, y ACCESS **no llega** en la práctica. Si llega, se
  responde según los permisos del usuario de DashOS. ENOSYS también vale: Linux deja de mandarla y lo permite todo
  [L `fuse_access`].

### 3.18. Tiempos de validez

`entry_valid` (cuánto recuerda el invitado que un nombre es tal nodeid) y `attr_valid` (cuánto recuerda los
atributos) van en segundos más nanosegundos. Durante ese tiempo, el invitado no pregunta; pasado, vuelve a mandar
LOOKUP o GETATTR. Con 0, pregunta cada vez (coherente pero lento: cada apertura de una ruta de diez carpetas cuesta
diez LOOKUP).

Como no hay notificaciones, estos tiempos son lo que tarda la caja, como mucho, en ver un cambio hecho desde DashOS
(un fichero nuevo, borrado o modificado en `Home:` por un programa Amiga o nativo). virtiofsd usa 1 segundo en su
modo por defecto (`--cache=auto`) [virtiofsd]. Se propone lo mismo: **1 segundo** para entradas y atributos. Los
datos: con `open_flags` 0 (sección 3.0) el invitado tira la caché de un fichero al abrirlo, y con
FUSE_AUTO_INVAL_DATA también cuando ve cambiar `mtime` o `size`.

### 3.19. Dueños, permisos y uid del invitado

- El invitado es root dentro de su máquina y puede poner cualquier `uid` y `gid` en las cabeceras. El aparato **no
  los usa para decidir nada**: hace todo con los permisos del usuario de DashOS dueño de `Home:` (S7: "con los
  permisos del usuario"). La norma lo avisa: el aparato confía en uid y gid del controlador, y puede traducirlos o
  limitarlos [V §5.11.9].
- En los atributos, el aparato presenta todo lo de `Home:` como del usuario de la caja (su uid y gid en Linux, por
  ejemplo 1000/1000, de la configuración de la caja). Así `default_permissions` del invitado deja a ese usuario hacer
  lo que DashOS le dejaría.
- SETATTR con FATTR_UID o FATTR_GID: si es el mismo que ya se presenta, 0 sin hacer nada; si no, EPERM.
- Bits de modo: se guardan los 0o777 que DashOS sepa guardar (S5: dueño, grupo y permisos como en Linux). Los bits
  setuid, setgid y sticky (0o7000) no se guardan ni se presentan: un setuid en `Home:` sería un peligro dentro de la
  caja [V §5.11.9].
- MKNOD de algo que no sea un fichero normal, SYMLINK y LINK: EPERM (sección 3.20). Así no se crean dispositivos ni
  enlaces que salgan de `Home:`.

### 3.20. Todo lo demás

Respuestas para las operaciones que no se hacen, con lo que hace Linux con cada una [L, funciones citadas]. Ninguna
rompe el montaje.

| Operación (código) | Respuesta | Qué hace Linux |
|---|---|---|
| READLINK (5) | EINVAL | No llega si nunca se presentan enlaces simbólicos. |
| SYMLINK (6) | EPERM | Error al programa. |
| MKNOD (8) | Fichero normal (S_IFREG): crearlo como CREATE sin abrir y responder fuse_entry_out. Otro tipo: EPERM. | Error al programa. Llega en `mknod` y `mkfifo`. Argumentos: fuse_mknod_in de 16 bytes (`mode`, `rdev`, `umask`, `padding`, u32 cada uno) y el nombre. |
| LINK (13) | EPERM | Error al programa. (ENOSYS: Linux deja de mandarla y da EPERM.) |
| SETXATTR (21), GETXATTR (22), LISTXATTR (23), REMOVEXATTR (24) | ENOSYS | Deja de mandarlas y da EOPNOTSUPP [L `fuse_setxattr`...]. Linux pregunta por `security.capability` al escribir; con ENOSYS pregunta una vez. |
| GETLK (31), SETLK (32), SETLKW (33) | ENOSYS | No llegan sin FUSE_POSIX_LOCKS ni FUSE_FLOCK_LOCKS. |
| INTERRUPT (36) | Ninguna (como FORGET). | virtiofs de Linux no la manda [L `virtio_fs_send_interrupt`, vacía]. Si llega por la hiprio, se devuelve la cadena con 0 bytes. |
| BMAP (37) | ENOSYS | Deja de mandarla. |
| IOCTL (39) | ENOTTY | Error al programa (lo normal para "no sé de este ioctl"). |
| POLL (40) | ENOSYS | Deja de mandarla y considera el fichero siempre listo. |
| NOTIFY_REPLY (41) | Ninguna; no llega sin notificaciones. | |
| FALLOCATE (43) | ENOSYS | Deja de mandarla y da EOPNOTSUPP; `posix_fallocate` de la libc lo hace entonces escribiendo. |
| LSEEK (46) | ENOSYS | Deja de mandarla y usa la búsqueda genérica (sin SEEK_DATA/SEEK_HOLE reales). |
| COPY_FILE_RANGE (47), COPY_FILE_RANGE_64 (53) | ENOSYS | Deja de mandarla y copia leyendo y escribiendo. |
| SETUPMAPPING (48), REMOVEMAPPING (49) | ENOSYS | Solo con DAX. |
| TMPFILE (51) | ENOSYS | Deja de mandarla y da EOPNOTSUPP a `O_TMPFILE`; los programas recurren a un temporal con nombre. |
| STATX (52) | ENOSYS | Deja de mandarla y usa GETATTR [L `fuse_update_get_attr`]. Llega cuando un programa pide la fecha de creación (`stat` de coreutils lo hace). |
| Cualquier código desconocido | ENOSYS | |
| CUSE_INIT (4096) | ENOSYS | Es de otro protocolo. |

## 4. Cómo monta el invitado

### 4.1. Lo que escribe el usuario

```
mount -t virtiofs home /home/<usuario>
```

o en `/etc/fstab`: `home /home/<usuario> virtiofs defaults 0 0`. `home` es la etiqueta de la configuración
(sección 1.3). Si no hay ningún aparato con esa etiqueta, el montaje falla con EINVAL y el kernel dice "virtio-fs:
tag <home> not found" [L `virtio_fs_get_tree`]. Opciones propias de virtiofs: solo las de DAX (`dax`, `dax=always`,
`dax=never`, `dax=inode`); `dax=always` sin ventana hace fallar el montaje. Sin opciones, nada de DAX.

Linux monta siempre con estas opciones fijas [L `virtio_fs_ctx_set_defaults`]: `default_permissions` (el invitado
comprueba los permisos), `allow_other` (todos los usuarios del invitado ven el montaje), `blksize` 512, lectura
máxima sin límite propio, DESTROY al desmontar.

### 4.2. Orden de los mensajes

1. **Al arrancar el invitado** (antes de montar): el controlador virtio-mmio lee las características, la
   configuración (etiqueta y número de colas), prepara la cola 0 (hiprio) y la 1 (requests.0) y pone DRIVER_OK. No
   llega ningún mensaje FUSE. En el registro del invitado: "virtio-fs: ... discovered new tag: home".
2. **mount**: Linux crea el superbloque y la raíz (nodeid 1) sin preguntar (con unos atributos provisionales que
   caducan en el acto), y manda **FUSE_INIT** por la cola 1. No espera la respuesta: `mount` vuelve enseguida [L
   `virtio_fs_fill_super`, `fuse_send_init`]. Cualquier operación que llegue después se queda esperando en el
   invitado hasta que llegue la respuesta de INIT.
3. Lo siguiente suele ser **GETATTR** de nodeid 1 (alguien mira el punto de montaje). Después, según lo que se haga:
   - `ls /home/<usuario>`: GETATTR 1, OPENDIR 1, READDIR (o READDIRPLUS) hasta recibir una respuesta vacía, LOOKUP de
     cada nombre (si se usa READDIR y `ls` pide atributos), RELEASEDIR.
   - `cat fichero`: LOOKUP 1 "fichero", OPEN, READ (varias, con lectura anticipada), FLUSH, RELEASE.
   - `echo hola > nuevo`: LOOKUP 1 "nuevo" (ENOENT), CREATE, WRITE (puede llegar después del cierre, desde la caché
     del invitado, con FUSE_WRITE_CACHE), FLUSH, RELEASE.
   - `df`: STATFS.
   - FORGET por la hiprio en cualquier momento, cuando el invitado suelta inodos de su caché.
4. **umount**: FORGET de los inodos que queden (por la hiprio), RELEASE de lo que quede abierto, **DESTROY** por la
   cola de peticiones. Después de su respuesta, la sesión ha terminado; otro `mount` empieza otra vez por INIT.
5. **Apagar el invitado** sin desmontar: no llega DESTROY; el controlador reinicia el aparato (Status a 0) o la
   máquina se para. El aparato suelta todo.

## 5. Un invitado hostil: qué comprobar

El invitado es una máquina con Linux que puede estar comprometida (S29). Todo lo que llega por las colas se trata
como datos de un enemigo. El objetivo: que nunca pueda tocar nada fuera de `Home:` del usuario, ni con más permisos
que los del usuario, ni tumbar o agotar el VMM.

### 5.1. Longitudes

- Lo de las colas ya lo comprueba `cola.rs` (descriptores dentro de la tabla, cadenas sin bucles, lectura antes que
  escritura, desbordes de direcciones).
- Parte legible < 40 bytes, o `len` < 40, o `len` > bytes legibles: EINVAL (si hay al menos 16 bytes escribibles) o
  devolver la cadena con 0 bytes.
- `len` − 40 menor que la estructura fija de la operación: EINVAL.
- `total_extlen` distinto de 0: EINVAL.
- Parte escribible < 16 en una operación con respuesta: no se puede responder; se devuelve la cadena con 0 bytes (el
  invitado se lo ha buscado).
- Respuesta que no cabe en la parte escribible: para las de tamaño fijo, EINVAL; para READ, READDIR y READDIRPLUS,
  se recorta a lo que cabe; para INIT, se recorta (sección 3.1).
- WRITE: `size` distinto de `len` − 80, o mayor que `max_write`: EINVAL.
- READ, READDIR: `size` se limita a `max_pages` × 4096 y al espacio escribible. Nunca se reserva memoria según un
  `size` del invitado sin ese límite.
- Toda suma de desplazamiento y tamaño con aritmética comprobada (`offset` + `size` puede desbordar 64 bits):
  desborde o más de 2^63 − 1, EFBIG o EINVAL.

### 5.2. Nombres

- Cada nombre tiene que acabar en un byte 0 dentro de `len`; si no, EINVAL.
- **Vacío**: EINVAL (ENOENT en LOOKUP).
- **Con '/'**: EINVAL. Un nombre es un solo componente; si el aparato lo juntara con una ruta, '/' permitiría salir
  del directorio.
- **"." y ".."**: Linux los resuelve él y nunca los manda (no se acepta FUSE_EXPORT_SUPPORT). Si llegan: en LOOKUP,
  ENOENT; en CREATE, MKDIR, MKNOD, UNLINK, RMDIR y RENAME, EINVAL (RMDIR de "." es EINVAL también en Linux). Sobre
  todo, ".." nunca puede llevar al padre de la raíz de `Home:`.
- **Con ':'**: en las rutas de DashOS, ':' separa el volumen (S4b). Si el aparato habla con el sistema de ficheros
  de DashOS con rutas de texto, un nombre con ':' (o con '/', que en DashOS sube un nivel) cambiaría el sentido de la
  ruta. O el aparato usa una interfaz por objeto y nombre que no interprete esos caracteres, o rechaza los nombres
  con ':' (EINVAL). Ver duda 1 de la sección 7.
- **Largo**: más de 255 bytes, ENAMETOOLONG (o el límite real de DashOS, que se anuncia en STATFS `namelen`).
- **Codificación**: Linux usa bytes cualesquiera, normalmente UTF-8. Si DashOS guarda los nombres con otra
  codificación o exige UTF-8 válido, un nombre que no se pueda guardar da EINVAL (o EILSEQ, 84). Ver duda 1.
- No se sigue ningún enlace simbólico de DashOS al resolver un nombre: si `Home:` tuviera enlaces o asignaciones que
  apunten fuera, el aparato no los atraviesa. Se presentan como no existentes o como fichero opaco, nunca se siguen.

### 5.3. nodeid y fh inventados

- Un `nodeid` que el aparato no ha dado (o ya olvidado): ESTALE. El 0 en una operación que no sea DESTROY, FORGET o
  BATCH_FORGET: EINVAL o ESTALE. Linux, montado con `delete_stale`, tira la entrada de su caché al recibir ESTALE.
- `nodeid` que no es directorio en operaciones de directorio (LOOKUP, CREATE, MKDIR, UNLINK, RMDIR, RENAME,
  OPENDIR, READDIR): ENOTDIR. `newdir` de RENAME con las mismas reglas.
- Un `fh` que no existe, que es de directorio en READ/WRITE o de fichero en READDIR, o que pertenece a otro
  `nodeid`: EBADF. WRITE con un `fh` abierto solo para leer: EBADF.
- FORGET con nodeid inventados o `nlookup` enormes: se ignora o deja la cuenta en 0. Nunca se libera la raíz.
- Los nodeid y fh no son punteros ni índices sin comprobar: se buscan en una tabla del aparato.

### 5.4. Agotar recursos

- Un invitado puede hacer LOOKUP sin FORGET, o abrir sin cerrar, hasta llenar la memoria del VMM. Se pone un tope a
  los nodeid vivos (por ejemplo 1 048 576) y a los fh abiertos (por ejemplo 65 536); pasado el tope, ENFILE. Las
  fotos de directorio (sección 3.10) también cuentan con tope de tamaño.
- Una petición no puede hacer trabajar al aparato sin límite: READDIR con `offset` enorme sobre una foto se resuelve
  con un índice, no recorriendo.
- La cola hiprio no debe poder bloquear la de peticiones ni al revés: cada aviso atiende como mucho `tam` cadenas
  (como `vaciar_cola`).

### 5.5. Permisos

- Toda operación se hace con los permisos del usuario de DashOS, nunca con más. El `uid` y `gid` de la cabecera no
  dan derechos (sección 3.19).
- Nada fuera de `Home:`: la raíz del aparato es `Home:` y ninguna operación sube de ahí.
- Sin setuid, setgid, dispositivos, FIFOs ni enlaces (sección 3.19).

### 5.6. Mayúsculas, minúsculas y caché del invitado

En DashOS las carpetas, por defecto, no distinguen mayúsculas pero guardan el nombre como se escribió
(`docs/diseño/S4b-organizacion.md`, "Mayúsculas y minúsculas"; FS6). Linux sí las distingue en su caché de nombres.
Consecuencias:

- LOOKUP "Foo" y LOOKUP "foo" encuentran el mismo objeto: mismo nodeid (sección 2.5). El invitado tendrá dos nombres
  en caché para un mismo inodo, y eso lo soporta.
- No recordar ausencias (sección 3.3): si el invitado recordara que "foo" no existe y luego se crea "Foo", "foo"
  seguiría sin existir para él.
- CREATE "foo" con "Foo" existente y O_EXCL: EEXIST (aunque el invitado no vea "foo" en su caché).
- RENAME "foo" → "Foo" en la misma carpeta: es un cambio de mayúsculas, no un "mismo objeto, no hacer nada".
- En las carpetas que sí distinguen mayúsculas, todo es como en Linux.

## 6. Tablas de constantes

Todas de [H], salvo las de errno, O_* y S_IF*, de las cabeceras de Linux `asm-generic/errno-base.h`,
`asm-generic/errno.h`, `asm-generic/fcntl.h`, `arch/arm64/include/uapi/asm/fcntl.h` y `linux/stat.h`.

### 6.1. Códigos de operación (opcode)

| Código | Nombre | Cola | Respuesta | Sección |
|---|---|---|---|---|
| 1 | FUSE_LOOKUP | peticiones | fuse_entry_out | 3.3 |
| 2 | FUSE_FORGET | hiprio | ninguna | 3.4 |
| 3 | FUSE_GETATTR | peticiones | fuse_attr_out | 3.5 |
| 4 | FUSE_SETATTR | peticiones | fuse_attr_out | 3.6 |
| 5 | FUSE_READLINK | peticiones | EINVAL | 3.20 |
| 6 | FUSE_SYMLINK | peticiones | EPERM | 3.20 |
| 8 | FUSE_MKNOD | peticiones | fuse_entry_out o EPERM | 3.20 |
| 9 | FUSE_MKDIR | peticiones | fuse_entry_out | 3.15 |
| 10 | FUSE_UNLINK | peticiones | cabecera | 3.15 |
| 11 | FUSE_RMDIR | peticiones | cabecera | 3.15 |
| 12 | FUSE_RENAME | peticiones | cabecera | 3.16 |
| 13 | FUSE_LINK | peticiones | EPERM | 3.20 |
| 14 | FUSE_OPEN | peticiones | fuse_open_out | 3.7 |
| 15 | FUSE_READ | peticiones | datos | 3.8 |
| 16 | FUSE_WRITE | peticiones | fuse_write_out | 3.9 |
| 17 | FUSE_STATFS | peticiones | fuse_statfs_out | 3.17 |
| 18 | FUSE_RELEASE | peticiones | cabecera | 3.11 |
| 20 | FUSE_FSYNC | peticiones | cabecera | 3.13 |
| 21-24 | FUSE_SETXATTR, GETXATTR, LISTXATTR, REMOVEXATTR | peticiones | ENOSYS | 3.20 |
| 25 | FUSE_FLUSH | peticiones | cabecera | 3.12 |
| 26 | FUSE_INIT | peticiones | fuse_init_out | 3.1 |
| 27 | FUSE_OPENDIR | peticiones | fuse_open_out | 3.7 |
| 28 | FUSE_READDIR | peticiones | entradas | 3.10 |
| 29 | FUSE_RELEASEDIR | peticiones | cabecera | 3.11 |
| 30 | FUSE_FSYNCDIR | peticiones | cabecera | 3.13 |
| 31-33 | FUSE_GETLK, SETLK, SETLKW | peticiones | ENOSYS | 3.20 |
| 34 | FUSE_ACCESS | peticiones | cabecera | 3.17 |
| 35 | FUSE_CREATE | peticiones | fuse_entry_out + fuse_open_out | 3.14 |
| 36 | FUSE_INTERRUPT | hiprio | ninguna | 3.20 |
| 37 | FUSE_BMAP | peticiones | ENOSYS | 3.20 |
| 38 | FUSE_DESTROY | peticiones | cabecera | 3.2 |
| 39 | FUSE_IOCTL | peticiones | ENOTTY | 3.20 |
| 40 | FUSE_POLL | peticiones | ENOSYS | 3.20 |
| 41 | FUSE_NOTIFY_REPLY | — | ninguna | 3.20 |
| 42 | FUSE_BATCH_FORGET | hiprio | ninguna | 3.4 |
| 43 | FUSE_FALLOCATE | peticiones | ENOSYS | 3.20 |
| 44 | FUSE_READDIRPLUS | peticiones | entradas | 3.10 |
| 45 | FUSE_RENAME2 | peticiones | cabecera | 3.16 |
| 46 | FUSE_LSEEK | peticiones | ENOSYS | 3.20 |
| 47 | FUSE_COPY_FILE_RANGE | peticiones | ENOSYS | 3.20 |
| 48, 49 | FUSE_SETUPMAPPING, REMOVEMAPPING | peticiones | ENOSYS | 3.20 |
| 50 | FUSE_SYNCFS | peticiones | cabecera | 3.13 |
| 51 | FUSE_TMPFILE | peticiones | ENOSYS | 3.20 |
| 52 | FUSE_STATX | peticiones | ENOSYS | 3.20 |
| 53 | FUSE_COPY_FILE_RANGE_64 | peticiones | ENOSYS | 3.20 (protocolo 7.45) |
| 4096 | CUSE_INIT | — | ENOSYS | 3.20 |
| 436207616 | FUSE_INIT_BSWAP_RESERVED | — | (invitado big-endian) | 3.1 |

El 7 y el 19 no existen.

### 6.2. Banderas de INIT (las que se nombran en este documento)

| Bit | Valor | Nombre | ¿Se acepta? |
|---|---|---|---|
| 0 | 0x1 | FUSE_ASYNC_READ | Sí |
| 1 | 0x2 | FUSE_POSIX_LOCKS | No |
| 3 | 0x8 | FUSE_ATOMIC_O_TRUNC | Opcional |
| 4 | 0x10 | FUSE_EXPORT_SUPPORT | No |
| 5 | 0x20 | FUSE_BIG_WRITES | Sí |
| 6 | 0x40 | FUSE_DONT_MASK | No |
| 10 | 0x400 | FUSE_FLOCK_LOCKS | No |
| 12 | 0x1000 | FUSE_AUTO_INVAL_DATA | Sí |
| 13 | 0x2000 | FUSE_DO_READDIRPLUS | Opcional (segunda fase) |
| 14 | 0x4000 | FUSE_READDIRPLUS_AUTO | Opcional, con la anterior |
| 16 | 0x10000 | FUSE_WRITEBACK_CACHE | No |
| 18 | 0x40000 | FUSE_PARALLEL_DIROPS | No |
| 19 | 0x80000 | FUSE_HANDLE_KILLPRIV | No |
| 20 | 0x100000 | FUSE_POSIX_ACL | No |
| 22 | 0x400000 | FUSE_MAX_PAGES | Sí |
| 23 | 0x800000 | FUSE_CACHE_SYMLINKS | No |
| 26 | 0x4000000 | FUSE_MAP_ALIGNMENT | No |
| 27 | 0x8000000 | FUSE_SUBMOUNTS | No |
| 28 | 0x10000000 | FUSE_HANDLE_KILLPRIV_V2 | No |
| 29 | 0x20000000 | FUSE_SETXATTR_EXT | No |
| 30 | 0x40000000 | FUSE_INIT_EXT | No (solo si se devolviera `flags2`) |
| 32 | bit 0 de `flags2` | FUSE_SECURITY_CTX | No |
| 33 | bit 1 de `flags2` | FUSE_HAS_INODE_DAX | No |
| 34 | bit 2 de `flags2` | FUSE_CREATE_SUPP_GROUP | No |
| 37 | bit 5 de `flags2` | FUSE_PASSTHROUGH | No |
| 39 | bit 7 de `flags2` | FUSE_HAS_RESEND | No |
| 40 | bit 8 de `flags2` | FUSE_ALLOW_IDMAP | No |
| 41 | bit 9 de `flags2` | FUSE_OVER_IO_URING | No |
| 42 | bit 10 de `flags2` | FUSE_REQUEST_TIMEOUT | No |

Respuesta propuesta: `flags` = 0x00401021 (o 0x00407021 con READDIRPLUS y READDIRPLUS_AUTO), `flags2` = 0.

### 6.3. Otras banderas

| Grupo | Bit | Valor | Nombre |
|---|---|---|---|
| FOPEN_* (fuse_open_out) | 0 | 0x1 | FOPEN_DIRECT_IO (no) |
| | 1 | 0x2 | FOPEN_KEEP_CACHE (no) |
| | 2 | 0x4 | FOPEN_NONSEEKABLE (no) |
| | 3 | 0x8 | FOPEN_CACHE_DIR (no) |
| | 4 | 0x10 | FOPEN_STREAM (no) |
| | 5 | 0x20 | FOPEN_NOFLUSH (no) |
| FATTR_* (setattr) | 0-11 | 0x1-0x800 | Sección 3.6 |
| GETATTR | 0 | 0x1 | FUSE_GETATTR_FH |
| RELEASE | 0 | 0x1 | FUSE_RELEASE_FLUSH |
| | 1 | 0x2 | FUSE_RELEASE_FLOCK_UNLOCK |
| WRITE | 0 | 0x1 | FUSE_WRITE_CACHE |
| | 1 | 0x2 | FUSE_WRITE_LOCKOWNER |
| | 2 | 0x4 | FUSE_WRITE_KILL_SUIDGID |
| READ | 1 | 0x2 | FUSE_READ_LOCKOWNER |
| FSYNC | 0 | 0x1 | FUSE_FSYNC_FDATASYNC |
| RENAME2 | 0 | 0x1 | RENAME_NOREPLACE |
| | 1 | 0x2 | RENAME_EXCHANGE |
| | 2 | 0x4 | RENAME_WHITEOUT |
| Varios | | | FUSE_ROOT_ID = 1; FUSE_INVALID_UIDGID = 0xFFFFFFFF; FUSE_KERNEL_VERSION = 7 |

### 6.4. Tipos en `mode` (S_IF*) y en las entradas de directorio

| Tipo | S_IF* (octal) | `type` en fuse_dirent (DT_*) |
|---|---|---|
| Máscara de tipo (S_IFMT) | 0o170000 | — |
| FIFO | 0o010000 | 1 |
| Carácter | 0o020000 | 2 |
| Directorio | 0o040000 | 4 |
| Bloque | 0o060000 | 6 |
| Fichero normal | 0o100000 | 8 |
| Enlace simbólico | 0o120000 | 10 |
| Socket | 0o140000 | 12 |
| Desconocido | — | 0 |

Este aparato solo presenta directorios y ficheros normales. Permisos: 0o400 lectura del dueño, 0o200 escritura, 0o100
ejecución (o paso, en directorios); igual para grupo (0o040, 0o020, 0o010) y otros (0o004, 0o002, 0o001); 0o4000
setuid, 0o2000 setgid, 0o1000 sticky (estos tres, nunca).

### 6.5. errno de Linux que hacen falta

Iguales en AArch64 y x86-64. En la respuesta van en negativo.

| errno | Valor | Cuándo |
|---|---|---|
| EPERM | 1 | Operación no permitida (cambiar dueño, SYMLINK, LINK, MKNOD raro). |
| ENOENT | 2 | No existe. |
| EIO | 5 | Error de E/S de DashOS; petición antes de INIT. |
| EBADF | 9 | `fh` malo. |
| EAGAIN | 11 | Ocupado, reintentar (si DashOS lo pide). |
| ENOMEM | 12 | Sin memoria en el aparato. |
| EACCES | 13 | Sin permiso. |
| EBUSY | 16 | Objeto en uso en DashOS. |
| EEXIST | 17 | Ya existe. |
| EXDEV | 18 | Mover entre volúmenes (si el destino de RENAME no está en el mismo volumen de DashOS). |
| ENOTDIR | 20 | No es un directorio. |
| EISDIR | 21 | Es un directorio. |
| EINVAL | 22 | Petición mal formada o argumento inválido. |
| ENFILE | 23 | Tope de nodeid o fh. |
| ENOTTY | 25 | IOCTL. |
| EFBIG | 27 | Fichero demasiado grande, desborde de desplazamiento. |
| ENOSPC | 28 | Disco lleno. |
| EROFS | 30 | `Home:` montado de solo lectura en DashOS. |
| ENAMETOOLONG | 36 | Nombre largo. |
| ENOSYS | 38 | Operación no hecha (sección 3.20). |
| ENOTEMPTY | 39 | Directorio no vacío. |
| EPROTO | 71 | Versión de FUSE no admitida en INIT. |
| EOVERFLOW | 75 | Un valor de DashOS que no cabe en el campo. |
| EOPNOTSUPP | 95 | No se usa directamente (Linux lo produce él a partir de ENOSYS). |
| ESTALE | 116 | `nodeid` desconocido u olvidado. |
| EDQUOT | 122 | Cuota del usuario agotada, si DashOS tiene cuotas. |

### 6.6. Banderas O_* de `open()` que llegan en `flags`

| Nombre | Octal (x86-64 y genérico) | Octal (AArch64) | ¿Lo mira el aparato? |
|---|---|---|---|
| O_ACCMODE (O_RDONLY 0, O_WRONLY 1, O_RDWR 2) | 0o3 | 0o3 | Sí |
| O_CREAT | 0o100 | 0o100 | Solo llega en CREATE |
| O_EXCL | 0o200 | 0o200 | Sí, en CREATE |
| O_TRUNC | 0o1000 | 0o1000 | Sí (en CREATE; en OPEN con FUSE_ATOMIC_O_TRUNC) |
| O_APPEND | 0o2000 | 0o2000 | Opcional (sección 3.7) |
| O_NONBLOCK | 0o4000 | 0o4000 | No |
| O_DSYNC | 0o10000 | 0o10000 | No |
| O_DIRECT | 0o40000 | 0o200000 | No (**distinto**) |
| O_LARGEFILE | 0o100000 | 0o400000 | No (**distinto**) |
| O_DIRECTORY | 0o200000 | 0o40000 | No (**distinto**) |
| O_NOFOLLOW | 0o400000 | 0o100000 | No (**distinto**) |
| O_NOATIME | 0o1000000 | 0o1000000 | No |
| O_CLOEXEC | 0o2000000 | 0o2000000 | No |

## 7. Dudas y lo que falta decidir

1. **La interfaz con el sistema de ficheros de DashOS**. Este documento dice qué responder, no cómo pedírselo a
   DashOS. Falta saber: si hay una identidad estable por objeto (para el nodeid y el ino) o solo rutas; si los
   nombres se pasan como componentes sueltos o como rutas de texto con ':' y '/' (sección 5.2); en qué codificación
   guarda DashOS los nombres (UTF-8 o Latin-1, como el Amiga) y cuál es su largo máximo; con qué precisión guarda los
   tiempos (`time_gran`) y si guarda `atime` y `ctime`.
2. **Borrar o renombrar algo abierto**. POSIX permite borrar un fichero abierto y seguir usándolo; también que
   `rename` pise un fichero abierto. En AmigaOS, `DeleteFile` falla si el objeto está bloqueado. Muchos programas de
   Linux (temporales, sqlite, git, los editores al guardar) cuentan con lo de POSIX. Si DashOS no lo permite, habrá
   que emularlo (por ejemplo, mover a un escondite y borrar en el último RELEASE) o aceptar EBUSY.
3. **`rename` que pisa, de golpe**. Si el sistema de ficheros de DashOS no sabe sustituir el destino en un solo paso,
   borrar y renombrar deja un instante sin fichero. Para los editores importa.
4. **Cambios hechos desde DashOS**. Sin notificaciones, la caja tarda hasta 1 segundo (sección 3.18) en ver
   cambios, y un fichero abierto en los dos lados a la vez no tiene coherencia fina. Si hiciera falta más, el
   siguiente paso sería FUSE_NOTIFY_INVAL_* por la cola de notificaciones, que Linux 6.18 aún no admite.
5. **Detalles de Linux que dependen de la versión**: el recorte de `max_pages` al tamaño de la cola existe en 6.18
   y no en todos los kernels; los números de versión de protocolo de cada kernel (45 en 6.18, 46 en 7.3) se han
   mirado en sus cabeceras. Nada de esto se ha probado con un invitado: el kernel de la caja aún no tiene
   `CONFIG_VIRTIO_FS` (sección 1.6). La sección de la norma se ha leído en el borrador de la 1.3 (repositorio de la
   norma); los números de sección son los de la 1.2 y la 1.3.
