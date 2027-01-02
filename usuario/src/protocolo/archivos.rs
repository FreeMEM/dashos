//! El protocolo del servicio de archivos (`docs/referencia/servicios.md`), para el servicio y sus clientes (E7 de
//! `docs/REVISION_ARQUITECTURA.md`): antes, cada programa copiaba los números.

/// Lo que mide la cabecera de una petición y de una respuesta.
pub const CABECERA: usize = 32;
/// La ventana si no se pide otra en `SESION`, y la mayor (A4).
pub const VENTANA: usize = 64 * 1024;
pub const VENTANA_MAX: usize = 1 << 20;

// Órdenes.
pub const SESION: u32 = 0;
pub const BUSCAR: u32 = 1;
pub const LEER: u32 = 2;
pub const ESCRIBIR: u32 = 3;
pub const LISTAR: u32 = 4;
pub const DATOS: u32 = 5;
pub const CERRAR: u32 = 6;
pub const CREAR: u32 = 7;
pub const BORRAR: u32 = 8;
pub const RENOMBRAR: u32 = 9;
pub const TAMANO: u32 = 10;
pub const VACIAR: u32 = 11;
/// Lo que mide el volumen de la asa (a, bytes), lo libre (b, bytes) y el bloque (c). A15: en `asa`, 1 si alguien
/// tiene el disco sujeto (`SUJETAR`): mientras tanto, lo que se borra no vuelve a quedar libre.
pub const INFO: u32 = 12;
pub const COMENTARIO: u32 = 13;
pub const COMENTAR: u32 = 14;
pub const PROTEGER: u32 = 15;
pub const COMPROBAR: u32 = 16;
pub const INSTANTANEAS: u32 = 17;
pub const TOMAR: u32 = 18;
pub const DESCARTAR: u32 = 19;
pub const VOLVER: u32 = 20;
pub const VOLUMEN: u32 = 21;
pub const VOLUMENES: u32 = 22;
pub const HACER_VOLUMEN: u32 = 23;
/// En a de `HACER_VOLUMEN` (cifrado), con este bit: el volumen nace además con un **código de recuperación** (S6b, rama
/// `cuentas`: el de una cuenta nueva, para apuntar en papel), que el servicio saca de su azar
/// (`dashos::cuentas::codigo_recuperacion`) y deja en la ventana, en el lugar de la contraseña; en b de la respuesta,
/// lo que mide. El volumen se queda abierto, como sin él.
pub const CON_RECUPERACION: u64 = 4;
/// En a de `HACER_VOLUMEN` (cifrado de verdad, el 1), desde este bit: la memoria de Argon2 en MiB, 16 bits (0: la de
/// serie, 64 MiB, `Cost::NORMAL`). Con tres pasadas. La que pase de los topes de `dashfs::seal::Cost` (de 1 a 341
/// MiB con tres pasadas) da `MAL_FORMADO`; la que no quepa en el servicio, `SIN_MEMORIA` (rama `archivos-memoria`).
pub const MEMORIA_ARGON2: u32 = 32;
pub const QUITAR_VOLUMEN: u32 = 24;
pub const ABRIR_VOLUMEN: u32 = 25;
pub const CERRAR_VOLUMEN: u32 = 26;
pub const GUARDAR: u32 = 27;
pub const LEER_NOMBRE: u32 = 28;
/// U3: comprobar la contraseña de un volumen cifrado sin abrirlo (como `ABRIR_VOLUMEN`: nombre en el mensaje, la
/// contraseña en la ventana). Para volver de un bloqueo sin tocar el volumen.
pub const COMPROBAR_CLAVE: u32 = 29;
/// U1, U5: ceder una asa propia a otro cliente (asa, a su marca, b los derechos: 4 leer, 2 escribir, nunca más de los
/// que se tienen). Solo con el derecho de repartir (`selector`, `sesiones`, el escritorio). Contesta con el número de
/// asa que tiene ahora el otro. Con una asa cedida se lee o escribe lo que se cedió, sin mirar los permisos del fichero:
/// así un programa encerrado abre el fichero que el usuario eligió y nada más.
///
/// Como raíz (S6b, capa 2): con un hueco de 1 a 15 en el segundo byte de b, la asa va a ese hueco de raíz del otro,
/// que tiene que estar libre (si no, `SIN_SITIO`). Ahí sí se miran los permisos del fichero, y además el tope de la
/// raíz: sin su W no se escribe, crea, borra, renombra ni protege por ella ni por lo que se abra desde ella. El
/// cliente no cierra sus raíces. La marca `YO` es quien cede: darse una raíz más estrecha.
pub const CEDER: u32 = 30;
/// A7: pedir prestadas las páginas de la caché de un fichero abierto (a, el byte desde el que se quiere leer). Contesta
/// con hasta `POR_PRESTAMO` llaves de memoria, solo de leer, de `TROZO_PRESTADO` bytes cada una: los trozos seguidos
/// del fichero desde el byte a de la respuesta (múltiplo de `TROZO_PRESTADO`). En b, lo que mide el fichero; en c,
/// cuántas llaves. Lo que pasa de su final, en el último trozo, son ceros.
///
/// Lo prestado se lee sin viajes y está al día: lo que se escribe en el fichero se escribe también ahí. Deja de valer
/// (el servicio quita la proyección; leerla después es un fallo del programa): al cerrar la asa, cuando el cliente
/// pasa de `MAX_PRESTADOS` (se quitan los más viejos, de todas sus asas), o al volver a una instantánea, comprobar,
/// cerrar o quitar un volumen. Quien no tiene nunca más de `MAX_PRESTADOS - POR_PRESTAMO` antes de pedir está a salvo
/// de lo segundo (`dashos::prestados` lo hace así).
///
/// `SIN_SITIO` si no se presta (un fichero de menos de `TROZO_PRESTADO`, o la caché llena de prestado): entonces, `LEER`.
pub const PRESTAR: u32 = 31;
/// A15: guardar todo y sujetar el disco para que el comprobador (otro proceso) lea una foto entera mientras el servicio
/// sigue: los bloques que se liberen no se reusan hasta `SOLTAR`. Solo con el derecho de administrar; uno a la vez
/// (`EN_USO` si ya hay alguien). Se suelta solo si quien sujeta se va o si el espacio libre baja de 1/16 del disco
/// (para que sujetar no llene el disco); entonces su `SOLTAR` da `LLENO` y lo que leyó después puede no valer.
pub const SUJETAR: u32 = 32;
/// A15: soltar lo sujetado. `NO_EXISTE` si no sujetaba; `LLENO` si se soltó antes por falta de sitio.
pub const SOLTAR: u32 = 33;
/// S10: el dueño (a) y el grupo (b) de lo que tiene la asa, y el usuario de quien pregunta (c). Para la Información
/// del Workbench: decir de quién es y si se puede cambiar (comentar y proteger, solo el dueño).
pub const DUENO: u32 = 34;
/// La fecha de modificación de lo que tiene la asa: a, los segundos desde 1970; b, los nanosegundos (menos de mil
/// millones). Solo el dueño, como comentar y proteger. Es lo que piden `SetFileDate` de la caja y `file_set_date` de Dash.
pub const FECHAR: u32 = 35;
/// Qué nodo es: en a, el volumen; en b, su número dentro de él, y en c, su fecha de modificación (segundos). Con
/// nombre, lo que hay en `nombre` desde la asa, sin abrirlo; sin nombre, lo que tiene la asa (aunque ya se haya
/// borrado). Dos caminos o dos asas llevan a lo mismo si dan los dos números iguales, y renombrar no los cambia: es el
/// `st_dev` y el `st_ino` de los programas de POSIX. El número de algo borrado se puede volver a usar.
pub const NODO: u32 = 36;
/// Dar por perdidos los sectores que el disco no devuelve nunca (`dashfs::bad`), con el derecho de administrar. Los
/// sectores los busca el comprobador, que lee el disco aparte: en la ventana, hasta `b` bytes, cada uno su primer bloque
/// (u64) y cuántos (u64). a: 0, solo decir qué se perdería; si no, el número de ese plan, y se hace si sigue siendo el
/// mismo (`NO_EXISTE` si no). `EN_USO` con el disco sujeto. `ERROR_DEL_DISCO` si falla algo más (lo de un volumen
/// cifrado abierto, que el comprobador no ve): en la ventana, `b` bytes con esos sectores, para que los mire.
/// Respuesta: asa, problemas que no se arreglan (el disco sigue de solo lectura si queda alguno); a, el número (0, el
/// disco está bien); b, los bytes de la lista que deja en la ventana; c, las pérdidas que hay. La lista, en líneas: una
/// palabra y lo suyo, con tabuladores. `sectors` y cuántos; `moved` y cuántos nodos van a `Perdidos`; `left` y el
/// problema; y cada pérdida, `gone` (un fichero o un cajón), `names` (los nombres de dentro de un cajón), `part` (un
/// trozo de un fichero), `attributes`, `snapshot` o `unnamed` (cosas que ya no tienen nombre), el volumen (vacío, el
/// principal) y el camino. Si no cabe entera, acaba antes.
pub const REPARAR: u32 = 37;
/// S32: crecer el sistema de archivos en uso hasta a bytes (0: todo el disco; si no es múltiplo de 4096, el múltiplo
/// de antes). Solo con el derecho de administrar. Contesta en a con el tamaño que queda. `MAL_FORMADO` si a es menos
/// que ahora o más que el disco. Encoger no se hace en uso: es de la herramienta de discos, sin montar.
pub const CRECER: u32 = 40;
/// S32: el tope de un volumen (su nombre en el mensaje; el principal no tiene). Con b = 1 lo pone a a bytes (0: sin
/// tope; se guarda en bloques de 4096). Contesta en a con lo que usa y en b con su tope, en bytes (a = 0: aún sin
/// contar). Cuenta lo del volumen y lo que solo ven sus instantáneas. Pasado el tope, lo que lo haría crecer da
/// `LLENO` en ese volumen y en ningún otro; borrar y escribir encima siguen valiendo. Solo con el derecho de administrar.
pub const CUOTA: u32 = 41;
/// S6b, rama `cuentas-2`: cambiar la contraseña de un volumen cifrado sin reescribir sus datos (su nombre en el
/// mensaje; abierto o cerrado, da igual). En la ventana, la de ahora y la nueva, seguidas; en b, lo que mide la de ahora
/// (los 32 bits de abajo) y la nueva (los de arriba). Solo cambia la ranura que abre la de ahora: la misma llave del
/// volumen, envuelta otra vez con la nueva, con una sal nueva y el mismo coste. `PROTEGIDO` si la de ahora no es una
/// contraseña suya (el código de recuperación no vale aquí). Con `CON_CODIGO` en a, lo de ahora es el **código de
/// recuperación**: todas las contraseñas se van, la nueva es la única y el código se gasta: el servicio saca otro de su
/// azar y lo deja en la ventana (en b de la respuesta, lo que mide), para apuntarlo otra vez. Solo con el derecho de
/// administrar (lo pide `sesiones`). Lo de la ventana se borra al copiarlo.
pub const CAMBIAR_CLAVE: u32 = 42;
/// Paq-sistema (S8, S14): el arranque está sano (lo manda `sesiones` cuando `guardian` ya atiende). Si se estaba
/// probando una imagen de `SYS:` nueva (`State/System/Trial`), queda por buena; sin ella, no hace nada. Además borra un
/// poco de lo que se tira (`State/System/Discard`). Contesta en a con 1 si había una prueba, y en b con cuántos nodos
/// se borraron. Solo con el derecho de administrar.
pub const SISTEMA_SANO: u32 = 43;
pub const CON_CODIGO: u64 = 1;
/// Avisos de cambio (ajustes en texto, `docs/bitacoras/ajustes-texto.md`; como `StartNotify` del Amiga): vigilar lo que
/// tiene la asa, un fichero o un cajón. El mensaje lleva una llave: la puerta (un extremo de escritura, normalmente una
/// copia marcada del canal donde espera el cliente) por la que el servicio toca el timbre: `LARGO_TIMBRE` bytes, con
/// `TIMBRE_VIGILAR`, el número de la vigilancia (u32) y cuántos cambios lleva (u64). Un timbre por vigilancia hasta que
/// el cliente pide sus cambios con `AVISOS`: una ráfaga de cambios es un timbre y una cuenta. Hace falta poder leer lo
/// vigilado (R; un cajón, poder listarlo). Contesta en `asa` el número de la vigilancia, en a cuántas tiene el cliente
/// y en b cuántas hay en el servicio. `SIN_SITIO` con `MAX_VIGILANCIAS`; `MAL_FORMADO` sin llave.
///
/// Cuenta como cambio de un fichero escribir, recortar, comentar, proteger, fechar, renombrar (`MOVIDO`) o borrar
/// (`BORRADO`, y acaba); de un cajón, crear, borrar o renombrar dentro, y cambiar un fichero de dentro abierto desde
/// él. Un volumen quitado, cerrado o vuelto a una instantánea acaba sus vigilancias con `FUERA`. Si quien vigila se va,
/// o su puerta se cierra, se quitan solas. Lo vigilado no se tiene abierto: se puede cerrar la asa.
pub const VIGILAR: u32 = 80;
/// Dejar de vigilar: el número de la vigilancia, en el campo de la asa. `NO_EXISTE` si no es suya.
pub const NO_VIGILAR: u32 = 81;
/// Lo que cambió desde la última vez: en la ventana, una entrada de `ENTRADA_AVISO` bytes por vigilancia con cambios
/// (número u32, marcas u32: `CAMBIO`, `BORRADO`, `FUERA`, `MOVIDO`; cuántos cambios u64), y se ponen a cero: el
/// siguiente cambio vuelve a tocar el timbre. En a, cuántas entradas; b es 1 si no cupieron todas. Quien quiere ver lo
/// último pide los avisos y después lee: así un cambio que llegue en medio vuelve a tocar el timbre.
pub const AVISOS: u32 = 82;
pub const MAX_VIGILANCIAS: usize = 64;
pub const TIMBRE_VIGILAR: u32 = u32::from_le_bytes(*b"VIGI");
pub const LARGO_TIMBRE: usize = 16;
pub const ENTRADA_AVISO: usize = 16;
pub const AVISO_CAMBIO: u32 = 1;
pub const AVISO_BORRADO: u32 = 2;
pub const AVISO_FUERA: u32 = 4;
pub const AVISO_MOVIDO: u32 = 8;

/// Un timbre de vigilancia: (número de la vigilancia, cambios que llevaba). `None` si no lo es.
pub fn leer_timbre(b: &[u8]) -> Option<(u32, u64)> {
    (b.len() >= LARGO_TIMBRE && u32::from_le_bytes(b[0..4].try_into().unwrap()) == TIMBRE_VIGILAR)
        .then(|| (u32::from_le_bytes(b[4..8].try_into().unwrap()), u64::from_le_bytes(b[8..16].try_into().unwrap())))
}

/// La entrada `i` de la respuesta de `AVISOS` en la ventana: (número, marcas, cambios).
pub fn leer_aviso(ventana: &[u8], i: usize) -> Option<(u32, u32, u64)> {
    let b = ventana.get(i * ENTRADA_AVISO..(i + 1) * ENTRADA_AVISO)?;
    Some((u32::from_le_bytes(b[0..4].try_into().unwrap()), u32::from_le_bytes(b[4..8].try_into().unwrap()), u64::from_le_bytes(b[8..16].try_into().unwrap())))
}
pub const TROZO_PRESTADO: usize = 512 * 1024;
pub const POR_PRESTAMO: usize = 4;
pub const MAX_PRESTADOS: usize = 8;
/// Las asas 0 a 15 son raíces (0, la del alta); las que se dan al buscar o crear empiezan en 16.
pub const RAICES: u32 = 16;
/// Para `CEDER`: el propio cliente.
pub const YO: u64 = u64::MAX;
pub const ALTA: u32 = 100;
/// Sin marca, como el alta (de `sesiones`): el programa de la marca de los bytes 8 a 15 acabó. Se suelta su sesión,
/// con sus asas y sus raíces, y su alta.
///
/// En las dos, los bytes 28 a 31 son la **vez** (clave-perdida): cuántas veces se ha relanzado ese programa con esa misma
/// marca (0 la primera). El alta la manda `inicio` y la baja, `sesiones`, cada uno por su lado: si la baja del que cayó
/// llega cuando ya está el alta del relanzado, su vez es menor y no cuenta.
pub const BAJA: u32 = 101;
/// `RAM:` en memoria (docs/bitacoras/asignaciones.md): sin marca, como el alta (de `sesiones`), con una llave para la
/// respuesta (32 bytes, como las demás: estado, asa, a, b y c). Cada sesión de usuario tiene un volumen en memoria: un
/// DashFS sobre un "disco" de páginas que se piden al escribir y se devuelven al descartar.
///
/// Crear el de la sesión `sesion` (u32 en los bytes 4 a 7: el usuario; uid y gid de su raíz, 0700, en 8 a 11 y 12 a
/// 15). Dos llaves: un objeto de memoria disperso (`dashos::memoria_dispersa`) que no tiene nadie más, cobrado al grupo
/// de la sesión, y la de la respuesta. Lo que mide el objeto es el tope del volumen. Contesta en `a` lo que mide el
/// volumen y en `b` lo que ocupa recién hecho, en bytes. `YA_EXISTE`, `SIN_SITIO` (ocho a la vez), `MAL_FORMADO`.
pub const RAM_CREAR: u32 = 102;
/// Quitar el volumen en memoria de la sesión de los bytes 4 a 7, con todo lo que tenga: las asas y las raíces que
/// llevan a él dejan de valer para todos (`ASA_MALA`) y su memoria vuelve al sistema. Contesta en `a` los bytes que
/// ocupaba. `NO_EXISTE` si no lo había.
pub const RAM_QUITAR: u32 = 103;
/// Dar al cliente de la marca de los bytes 8 a 15 la raíz del volumen en memoria de la sesión (bytes 4 a 7) en el hueco
/// del byte 16 (1 a 15), con el tope del byte 17 (4, o 4 | 2): para los programas del escritorio, que nacen antes de
/// que entre nadie. Vale también para su alta, si aún no ha abierto sesión. La llave de la respuesta es opcional.
pub const RAM_RAIZ: u32 = 104;
/// Copiar al volumen en memoria de la sesión (bytes 4 a 7) un árbol del disco: lo que hay en el cajón `origen` del
/// volumen `vol` (vacío, el principal) va al cajón `destino`, que se crea con los que falten. Lo copiado es del usuario
/// de los bytes 8 a 11 y 12 a 15 (uid y gid); lo que ya esté en el destino con el mismo nombre se pisa: así se montan
/// capas (`ENV:` es `ENVARC:` de fábrica y, encima, el del usuario). Bytes 16, 17 y 18: lo que miden `vol`, `origen` y
/// `destino`, que van seguidos desde el byte 32; con el byte 19 a 1 no se copia nada: solo se crea `destino`. El
/// origen se lee sin mirar permisos (lo pide quien reparte las llaves); si no existe, no se copia nada y va bien.
/// Contesta en `a` cuántos ficheros copió y en `b` sus bytes. `LLENO` si no cabe (lo copiado hasta ahí se queda).
pub const RAM_COPIAR: u32 = 105;
/// Ajustes en texto (`docs/bitacoras/ajustes-texto.md`): guardar un fichero de ajustes de `ENV:` en `ENVARC:`, como el
/// "Save" del Amiga. Sin marca, como las demás de `RAM:`: solo lo pide `sesiones`, en nombre de un programa del
/// escritorio que no tiene el `Home:` del usuario. Copia `Env/<fichero>` del volumen en memoria de la sesión (bytes 4 a
/// 7) a `Prefs/Env-Archive/<fichero>` del volumen `vol` (el del usuario), con los cajones que falten (0700), suyo (uid y
/// gid en los bytes 8 a 15) y 0600. Bytes 16 y 17: lo que miden `vol` y `fichero`, que van seguidos desde el byte 32.
/// `fichero` tiene que valer (`ajuste_valido`): no sale del cajón. Un fichero de más de `MAX_AJUSTE`, o que no es un
/// fichero, no se copia. Contesta en `a` los bytes copiados. `NO_EXISTE` si no está en `ENV:`, `MAL_FORMADO` si el
/// nombre no vale o es demasiado grande. Número alto, para no chocar con otras ramas.
pub const RAM_GUARDAR: u32 = 120;
/// S27 (el dock): escribir un fichero de ajustes en `ENV:` en nombre de un programa del escritorio que no tiene la
/// raíz de `RAM:` para escribir. Sin marca, como las demás de `RAM:`: solo lo pide `sesiones`, que antes mira que ese
/// programa pueda escribir ese fichero (su lista de ajustes propios). Escribe `Env/<fichero>` del volumen en memoria de
/// la sesión (bytes 4 a 7), con los cajones que falten (0700), suyo (uid y gid en los bytes 8 a 15) y 0600, con los
/// bytes del objeto de memoria que viene en la primera llave (la segunda, la de la respuesta). Byte 16: lo que mide
/// `fichero`, que va desde el byte 32; bytes 20 a 23: cuántos bytes del objeto. `fichero` tiene que valer
/// (`ajuste_valido`) y los datos no pasar de `MAX_AJUSTE`. Lo que había se sustituye y quien vigila `ENV:` lo sabe.
/// Contesta en `a` los bytes escritos. `MAL_FORMADO` si el nombre o el tamaño no valen.
pub const RAM_ESCRIBIR: u32 = 121;
/// S44, parte 2 (lo decidió el usuario, 2026-12-04): como `RAM_RAIZ`, pero con la raíz del volumen cifrado de la
/// persona (su `Home:`), para el Workbench y el explorador, que nacen antes de que entre nadie. Sin marca: solo lo pide
/// `sesiones`, al entrar. Bytes 4 a 7: el usuario, que tiene que ser el dueño de la raíz del volumen; 8 a 15, la marca
/// del cliente; 16, el hueco (1 a 15); 17, el tope (4, o 4 | 2); 18, lo que mide el nombre del volumen, que va desde el
/// byte 32. S47: si el byte 19 no es 0, detrás del nombre va un camino de ese largo (`ajuste_valido`), y la raíz es ese
/// cajón del volumen; los que falten se crean, del dueño y 0700 (`NO_ES_CAJON` si una parte es un fichero). Con camino, el
/// hueco puede ser `HUECO_PAPELERA`: ese cajón pasa a ser su papelera (S47, la de la caja Amiga). El volumen
/// tiene que estar abierto. Vale también para su alta, si aún no ha abierto sesión. Al cerrarse el
/// volumen (sale la persona) la raíz deja de valer, como todas las suyas. `NO_EXISTE` si no está o está cerrado,
/// `PROTEGIDO` si no es de ese usuario. La llave de la respuesta es opcional.
pub const VOL_RAIZ: u32 = 122;
/// S47, tarea 3: mudar un cajón de la raíz del volumen cifrado de la persona a otro nombre (`Datos` a `Apps`). Sin
/// marca: solo lo pide `sesiones`, al entrar. Bytes 4 a 7: el usuario, que tiene que ser el dueño de la raíz del
/// volumen; 16, 17 y 18: lo que miden el nombre del volumen, el nombre viejo y el nuevo, que van seguidos desde el byte
/// 32 (cada uno, `ajuste_valido`; S53, paso 6a: con `/`, los dos en el mismo cajón padre, `cajones_ingles::partes`, y
/// se cambia solo la última parte; si no está el padre, `NO_EXISTE`). Si el viejo es un cajón y el nuevo no existe, el viejo
/// pasa a llamarse como el nuevo, con todo lo que tenga. `NO_EXISTE` si no está el viejo (no hay nada que mudar) o el
/// volumen está cerrado, `YA_EXISTE` si ya está el nuevo (no se mezclan: se queda como está), `NO_ES_CAJON` si el viejo
/// es un fichero, `PROTEGIDO` si el volumen no es de ese usuario. La llave de la respuesta es opcional.
pub const VOL_MUDAR: u32 = 123;
/// Lo más que mide un fichero de ajustes que se guarda así (el tope del formato de texto).
pub const MAX_AJUSTE: u64 = 64 * 1024;

/// Si `nombre` vale como fichero de ajustes dentro de `ENV:`/`ENVARC:` (`Escritorio/apariencia`): de una a cuatro partes
/// separadas por `/`, cada una UTF-8 de 1 a 64 bytes, sin `.` ni `..`, sin `:`, `\\` ni bytes de control; hasta 128
/// bytes en total. Así no sale del cajón de los ajustes.
pub fn ajuste_valido(nombre: &[u8]) -> bool {
    let Ok(t) = core::str::from_utf8(nombre) else { return false };
    !t.is_empty()
        && t.len() <= 128
        && t.split('/').count() <= 4
        && t.split('/').all(|p| !p.is_empty() && p.len() <= 64 && p != "." && p != ".." && !p.chars().any(|c| c == ':' || c == '\\' || c.is_control()))
}

#[cfg(test)]
mod pruebas {
    use super::ajuste_valido;

    /// Hostil: lo que sale del cajón, vacío, largo, con volumen o con bytes de control no vale.
    #[test]
    fn nombres_de_ajustes() {
        for bien in ["Escritorio/apariencia", "Sys/locale", "Sys/locale.prefs", "a", "año/ñ", "a/b/c/d"] {
            assert!(ajuste_valido(bien.as_bytes()), "{bien}");
        }
        for mal in ["", "/", "/a", "a/", "a//b", "..", "../Prefs", "Sys/../../x", "Sys/./x", ".", "SYS:x", "a\\b", "a\nb", "a/b/c/d/e"] {
            assert!(!ajuste_valido(mal.as_bytes()), "{mal}");
        }
        assert!(!ajuste_valido(&[b'a'; 65]));
        assert!(!ajuste_valido(b"\xff\xfe"));
        assert!(!ajuste_valido("a/".repeat(70).trim_end_matches('/').as_bytes()));
    }
}

/// En el alta, el primer byte del volumen de una raíz que es el volumen en memoria de una sesión; detrás, la sesión
/// (u32). No es UTF-8: no se confunde con el nombre de ningún volumen del disco.
pub const VOLUMEN_RAM: u8 = 0xff;
pub const D_ADMINISTRAR: u32 = 1;
/// Derecho de repartir: ceder asas (U1).
pub const D_REPARTIR: u32 = 2;
/// S28: en el alta, el hueco de la raíz de más que no es una raíz sino la **papelera** del cliente: lo que borra (un
/// fichero) va ahí en vez de borrarse, con su nombre (o "nombre.1", "nombre.2"... si ya hay uno). Su camino es desde
/// la raíz de su volumen y queda fuera de sus raíces, así que el cliente no la ve ni la vacía. Si no existe, se crea
/// (un cajón suyo, 0700). Los cajones se borran como siempre (vacíos, nada que guardar).
pub const HUECO_PAPELERA: u8 = 0x80;
/// S6, S36 (registro y permisos de `sesiones`): en el alta, con este bit en el hueco de una raíz (1 a 15), el último
/// cajón de su camino se crea si falta, del cliente y 0755 (los de antes tienen que existir); y si ya está y no es
/// del cliente, esa raíz no se da. Así un servicio tiene su cajón dentro de otro que no es suyo (`Home:Prefs/Permissions`
/// de una persona) sin que nadie se lo cambie de sitio y ponga otro con lo que quiera.
pub const HUECO_SUYO: u8 = 0x40;

// Estados de las respuestas.
pub const BIEN: i32 = 0;
pub const MAL_FORMADO: i32 = -1;
pub const NO_EXISTE: i32 = -2;
pub const NO_ES_CAJON: i32 = -3;
pub const ES_CAJON: i32 = -4;
pub const ASA_MALA: i32 = -5;
pub const SIN_SITIO: i32 = -6;
pub const ERROR_DEL_DISCO: i32 = -7;
pub const SOLO_LECTURA: i32 = -8;
pub const YA_EXISTE: i32 = -9;
pub const NO_VACIO: i32 = -10;
pub const LLENO: i32 = -11;
pub const PROTEGIDO: i32 = -12;
pub const EN_USO: i32 = -13;
pub const SIN_AZAR: i32 = -14;
/// Rama `archivos-memoria`: la orden necesitaba más memoria de la que el servicio tiene ahora (un Argon2 grande, un
/// cajón o un volumen enormes). No se hizo nada; el servicio sigue, y otra vez (o con menos) puede caber.
pub const SIN_MEMORIA: i32 = -15;

// Tipos de entrada (en `DATOS` y `LISTAR`).
pub const FICHERO: u8 = 1;
pub const CAJON: u8 = 2;
pub const ENLACE: u8 = 3;
