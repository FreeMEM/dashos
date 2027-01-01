//! La consola de un programa de C (o de Dash) lanzado desde el Shell nativo: `dash_con_*` (`include/kit_c.h`).
//!
//! Un programa lanzado por un Shell nace con el canal de arranque ("arranque" en su tabla de llaves) y tiene que
//! hablarle con el protocolo de `shell/src/protocolo.rs` (`docs/bitacoras/shell-nativa.md`, "El arranque de una
//! orden"): de ahí salen el cajón actual, el nombre con que lo llamaron y los argumentos; lo que escribe va a la ventana
//! del Shell (`ESCRIBIR` por la puerta), lo que lee viene de ella (`LEER`), y al acabar le dice con qué código
//! (`SALIR`). Si acaba sin decirlo, el Shell lo da por un fallo (código 20). Aquí está hecho para quien no es Rust: el
//! runtime de Dash (lo pidió jefe-dash para los programas de consola de Dash 3.0) y los programas de C sin relibc.
//!
//! Lo mismo que hace `posix/linux` (arranque.rs y consola.rs) para los programas con relibc, que no usan esto.
//!
//! Sin canal de arranque (lanzado por la barra, por el Workbench o por `inicio`), no hay argumentos ni cajón, escribir
//! va al registro del sistema y leer da el final de la entrada.
//!
//! Un solo hilo, como el resto de kit-c.

use alloc::vec::Vec;
use core::cell::UnsafeCell;
use core::ffi::c_char;
use shell::protocolo as p;

/// Lo que dijo quien lo lanzó.
struct Consola {
    /// El canal de arranque (0 si no hay): por él contesta el Shell.
    canal: u32,
    /// La puerta del Shell (0 si no hay).
    puerta: u32,
    marcas: u32,
    columnas: u16,
    filas: u16,
    /// Con su cero al final, para darlos a C.
    cajon: Vec<u8>,
    nombre: Vec<u8>,
    args: Vec<u8>,
    /// Lo que el Shell dio de más en la última lectura.
    leido: Vec<u8>,
    /// Ya llegó la señal `ROTO` (Ctrl-C) en una respuesta.
    roto: bool,
    /// Ya se mandó `SALIR`.
    despedido: bool,
}

struct Global(UnsafeCell<Option<Consola>>);
// SAFETY: un solo hilo (el del programa), como el resto de kit-c.
unsafe impl Sync for Global {}
static CONSOLA: Global = Global(UnsafeCell::new(None));

/// Lo que devuelven escribir y leer cuando el Shell ya no está.
pub const SIN_SHELL: i32 = -1;
/// Lo que devuelven escribir, leer y `dash_con_roto` tras Ctrl-C: el programa tiene que acabar (con 20, `RC_ROTO`).
pub const ROTO: i32 = -2;
/// Lo que devuelve escribir cuando ya nadie lee la salida (la orden siguiente de una tubería acabó): acabar con 0.
pub const SIN_LECTOR: i32 = -3;

fn u32_en(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

fn cerrar_todas(ll: &[u32]) {
    ll.iter().for_each(|&x| {
        dashos::cerrar(x);
    });
}

/// Con su cero.
fn texto_c(b: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(b.len() + 1);
    v.extend_from_slice(b);
    v.push(0);
    v
}

/// Lee `ARRANQUE` y los `DATOS` del canal de arranque, si lo hay.
fn leer_arranque() -> Consola {
    let mut c = Consola {
        canal: 0,
        puerta: 0,
        marcas: 0,
        columnas: 0,
        filas: 0,
        cajon: texto_c(b""),
        nombre: texto_c(b""),
        args: texto_c(b""),
        leido: Vec::new(),
        roto: false,
        despedido: false,
    };
    let Some(canal) = dashos::llaves::buscar(p::NOMBRE_ARRANQUE) else {
        return c;
    };
    let mut b = [0u8; 256];
    let mut ll = [0u32; 8];
    let (n, k, _) = dashos::canal_leer_plazo(canal, &mut b, &mut ll, 200_000);
    let k = k.min(8);
    if n < p::LARGO_ARRANQUE as i64 || u32_en(&b, 0) != p::ARRANQUE {
        cerrar_todas(&ll[..k]);
        return c;
    }
    let (marcas, la, lg, ln) = (u32_en(&b, 4), u32_en(&b, 8) as usize, u32_en(&b, 12) as usize, u32_en(&b, 20) as usize);
    // Antes de leer los `DATOS`, que usan el mismo búfer.
    let (columnas, filas) = (u16::from_le_bytes([b[16], b[17]]), u16::from_le_bytes([b[18], b[19]]));
    let servido = marcas & p::SERVIDO != 0 && k >= 1;
    cerrar_todas(&ll[servido as usize..k]);
    let total = la + ln + lg;
    if total > p::MAX_ARRANQUE {
        if servido {
            dashos::cerrar(ll[0]);
        }
        return c;
    }
    let mut datos = Vec::with_capacity(total);
    while datos.len() < total {
        let (n, k, _) = dashos::canal_leer_plazo(canal, &mut b, &mut ll, 200_000);
        cerrar_todas(&ll[..k.min(8)]);
        if n < 5 || u32_en(&b, 0) != p::DATOS {
            break;
        }
        let trozo = (n as usize - 4).min(total - datos.len());
        datos.extend_from_slice(&b[4..4 + trozo]);
    }
    c.canal = canal;
    c.marcas = marcas;
    c.columnas = columnas;
    c.filas = filas;
    if datos.len() < total {
        // Llegó a medias: sin argumentos, pero con la puerta (la salida sigue yendo al Shell).
        c.puerta = if servido { ll[0] } else { 0 };
        return c;
    }
    if servido {
        c.puerta = ll[0];
    }
    // Primero el cajón actual, luego el nombre y luego los argumentos (shell/src/protocolo.rs, `DATOS`).
    c.cajon = texto_c(&datos[..la]);
    c.nombre = texto_c(&datos[la..la + ln]);
    c.args = texto_c(&datos[la + ln..total]);
    c
}

/// La consola, leída la primera vez que se pide.
fn consola() -> &'static mut Consola {
    // SAFETY: un solo hilo; nadie guarda la referencia entre dos llamadas de la ABI.
    let g = unsafe { &mut *CONSOLA.0.get() };
    if g.is_none() {
        *g = Some(leer_arranque());
    }
    g.as_mut().unwrap()
}

/// Bytes al registro del sistema (la llamada 1 toma como mucho 256 por vez).
fn al_registro(mut datos: &[u8]) {
    while !datos.is_empty() {
        let n = dashos::llamada(1, [datos.as_ptr() as u64, datos.len() as u64, 0, 0, 0]).0 as i64;
        if n <= 0 {
            return;
        }
        datos = &datos[(n as usize).min(datos.len())..];
    }
}

/// Manda `orden` y `cuerpo` por la puerta y espera la respuesta: el estado, las señales y lo que traiga en `r`.
fn pedir(c: &mut Consola, orden: u32, cuerpo: &[u8], r: &mut [u8; 256]) -> Option<(i32, u32, usize)> {
    let mut m = [0u8; 256];
    let largo = cuerpo.len().min(252);
    m[0..4].copy_from_slice(&orden.to_le_bytes());
    m[4..4 + largo].copy_from_slice(&cuerpo[..largo]);
    // La puerta es el buzón del Shell, que comparte con su ventana: si está lleno, se espera.
    let mut mandado = false;
    for _ in 0..20_000 {
        match dashos::canal_escribir(c.puerta, &m[..4 + largo], &[]) {
            0 => {
                mandado = true;
                break;
            }
            dashos::E_LIMITE => dashos::dormir_us(1_000),
            _ => break,
        }
    }
    if !mandado {
        return None;
    }
    let mut ll = [0u32; 8];
    let (n, k, _) = dashos::canal_leer_plazo(c.canal, r, &mut ll, 0);
    cerrar_todas(&ll[..k.min(8)]);
    if n < 8 {
        return None;
    }
    let estado = i32::from_le_bytes([r[0], r[1], r[2], r[3]]);
    let senales = u32::from_le_bytes([r[4], r[5], r[6], r[7]]);
    if senales & p::ROTO != 0 {
        c.roto = true;
    }
    Some((estado, senales, n as usize - 8))
}

/// Un texto de C de `ptr` con `largo` bytes (o hasta su cero, si `largo` < 0).
///
/// # Safety
/// `ptr` apunta a `largo` bytes legibles, o a un texto acabado en cero si `largo` < 0.
unsafe fn trozo<'a>(ptr: *const c_char, largo: i32) -> &'a [u8] {
    if ptr.is_null() {
        return &[];
    }
    if largo < 0 {
        unsafe { core::ffi::CStr::from_ptr(ptr) }.to_bytes()
    } else {
        unsafe { core::slice::from_raw_parts(ptr as *const u8, largo as usize) }
    }
}

// ---- la ABI de C (include/kit_c.h) ----

/// Lee lo que dio quien lo lanzó (solo la primera vez; las demás funciones lo hacen solas si hace falta): 1 si hay un
/// Shell al otro lado, 0 si no.
#[unsafe(no_mangle)]
pub extern "C" fn dash_con_iniciar() -> i32 {
    (consola().puerta != 0) as i32
}

/// Los argumentos tal cual los escribió quien lo llamó, sin partir (como en el Amiga): "" si no hay.
#[unsafe(no_mangle)]
pub extern "C" fn dash_con_args() -> *const c_char {
    consola().args.as_ptr() as *const c_char
}

/// El nombre con que lo llamaron ("SYS:Programs/eco"): "" si no se dijo.
#[unsafe(no_mangle)]
pub extern "C" fn dash_con_nombre() -> *const c_char {
    consola().nombre.as_ptr() as *const c_char
}

/// El cajón actual de quien lo lanzó ("Work:proyectos"): "" sin Shell.
#[unsafe(no_mangle)]
pub extern "C" fn dash_con_cajon() -> *const c_char {
    consola().cajon.as_ptr() as *const c_char
}

/// 0 columnas, 1 filas de la consola (0 si no hay); 2, 1 si la entrada es el teclado de una consola; 3, 1 si la salida
/// va a una consola (y no a un fichero ni a otra orden: sin colores ni columnas).
#[unsafe(no_mangle)]
pub extern "C" fn dash_con_info(que: i32) -> i32 {
    let c = consola();
    let shell = c.puerta != 0;
    match que {
        0 => c.columnas as i32,
        1 => c.filas as i32,
        2 => (shell && c.marcas & p::ENTRADA_NO_INTERACTIVA == 0) as i32,
        3 => (shell && c.marcas & p::SALIDA_NO_CONSOLA == 0) as i32,
        _ => 0,
    }
}

/// Escribe `largo` bytes (o hasta el cero, si `largo` < 0) en la salida (`errores` 0) o en la de errores (1). Devuelve
/// los bytes escritos; `SIN_SHELL` (-1) si el Shell ya no está (lo que quedaba fue al registro); `ROTO` (-2) tras
/// Ctrl-C; `SIN_LECTOR` (-3) si ya nadie lee la salida. Sin Shell, al registro del sistema, y devuelve los bytes.
///
/// # Safety
/// `datos` apunta a `largo` bytes legibles, o a un texto acabado en cero si `largo` < 0.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dash_con_escribir(datos: *const c_char, largo: i32, errores: i32) -> i32 {
    let datos = unsafe { trozo(datos, largo) };
    let c = consola();
    if c.puerta == 0 {
        al_registro(datos);
        return datos.len() as i32;
    }
    let destino = if errores != 0 { p::ERRORES } else { p::SALIDA };
    let mut r = [0u8; 256];
    let mut hecho = 0;
    for t in datos.chunks(p::POR_ESCRITURA) {
        let mut m = [0u8; 4 + p::POR_ESCRITURA];
        m[0..4].copy_from_slice(&destino.to_le_bytes());
        m[4..4 + t.len()].copy_from_slice(t);
        match pedir(c, p::ESCRIBIR, &m[..4 + t.len()], &mut r) {
            Some((e, s, _)) => {
                if s & p::ROTO != 0 {
                    return ROTO;
                }
                if e == p::SIN_LECTOR {
                    return SIN_LECTOR;
                }
                hecho += t.len();
            }
            None => {
                al_registro(&datos[hecho..]);
                return SIN_SHELL;
            }
        }
    }
    hecho as i32
}

/// Lee de la entrada, como mucho `max` bytes: del teclado, una línea con su salto; de un fichero o de un tubo, las
/// líneas que quepan. Devuelve los bytes leídos; 0 al final de la entrada (y siempre sin Shell); `SIN_SHELL` (-1) si
/// el Shell ya no está; `ROTO` (-2) tras Ctrl-C.
///
/// # Safety
/// `destino` apunta a `max` bytes que se pueden escribir.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dash_con_leer(destino: *mut c_char, max: i32) -> i32 {
    let c = consola();
    if c.puerta == 0 || destino.is_null() || max <= 0 {
        return 0;
    }
    let buf = unsafe { core::slice::from_raw_parts_mut(destino as *mut u8, max as usize) };
    if c.leido.is_empty() {
        let mut r = [0u8; 256];
        match pedir(c, p::LEER, &[], &mut r) {
            Some((e, s, largo)) => {
                if s & p::ROTO != 0 {
                    return ROTO;
                }
                let total = if e > 0 { (e as usize).min(largo).min(p::POR_LECTURA) } else { 0 };
                c.leido.extend_from_slice(&r[8..8 + total]);
            }
            None => return SIN_SHELL,
        }
    }
    let n = c.leido.len().min(buf.len());
    buf[..n].copy_from_slice(&c.leido[..n]);
    c.leido.drain(..n);
    n as i32
}

/// 1 si se pulsó Ctrl-C (o `Break`) en el Shell: el programa tiene que acabar, con `dash_con_salir(20)`. Pregunta al
/// Shell si hace falta (para un programa que tarda sin escribir); sin Shell, 0.
#[unsafe(no_mangle)]
pub extern "C" fn dash_con_roto() -> i32 {
    let c = consola();
    if c.puerta != 0 && !c.roto {
        let mut r = [0u8; 256];
        let _ = pedir(c, p::PULSO, &[], &mut r);
    }
    c.roto as i32
}

/// Dice al Shell que el programa acaba, con ese código (el que ve el Shell; 20 tras Ctrl-C). Solo avisa: después el
/// programa acaba él (el runtime). Una vez basta; sin Shell, nada.
#[unsafe(no_mangle)]
pub extern "C" fn dash_con_salir(codigo: i32) {
    let c = consola();
    if c.puerta == 0 || c.despedido {
        return;
    }
    c.despedido = true;
    let mut m = [0u8; 12];
    m[0..4].copy_from_slice(&p::SALIR.to_le_bytes());
    m[4..8].copy_from_slice(&codigo.to_le_bytes());
    // Con el buzón lleno, se espera un poco: sin este mensaje el Shell no sabe con qué código acabó. (`canal_pedir` no está
    // en el `dashos` imitado con el que Dash compila kit-c en el PC.)
    for _ in 0..2_000 {
        if dashos::canal_escribir(c.puerta, &m, &[]) != dashos::E_LIMITE {
            break;
        }
        dashos::dormir_us(1_000);
    }
}

// ---- el cajón y los nombres para el runtime de Dash (runtime/dashos/dos.c) ----

/// Solo en DashOS: kit-c también se compila en el PC dentro de Dash (`./dash --linux`), con un `dashos` imitado que no
/// tiene tabla de nombres.
#[cfg(target_os = "none")]
mod nombres {
    use super::*;

    /// Copia el texto `t` (con su cero) en `out`, de `cap` bytes. false si no cabe.
    ///
    /// # Safety
    /// `out` apunta a `cap` bytes escribibles.
    unsafe fn copiar_c(t: &[u8], out: *mut c_char, cap: i32) -> bool {
        if out.is_null() || cap <= 0 || t.len() > cap as usize {
            return false;
        }
        unsafe { core::ptr::copy_nonoverlapping(t.as_ptr(), out as *mut u8, t.len()) };
        true
    }

    /// El cajón actual de quien lo lanzó ("Home:Packages/TitanKaizark") y el nombre con que lo llamaron
    /// ("Packages:TitanKaizark/TitanForce"), con su cero. 1 si los hay (lo lanzó un Shell), 0 si no o si no caben.
    ///
    /// # Safety
    /// `actual` apunta a `cap` bytes escribibles y `llamada` a `cap_llamada`.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn dash_arranque(actual: *mut c_char, cap: i32, llamada: *mut c_char, cap_llamada: i32) -> i32 {
        let c = consola();
        if c.canal == 0 || c.cajon.len() <= 1 {
            return 0;
        }
        (unsafe { copiar_c(&c.cajon, actual, cap) && copiar_c(&c.nombre, llamada, cap_llamada) }) as i32
    }

    struct Nombres(UnsafeCell<Option<Option<dashos::asignaciones::Tabla>>>);
    // SAFETY: un solo hilo, como el resto de kit-c.
    unsafe impl Sync for Nombres {}
    static NOMBRES: Nombres = Nombres(UnsafeCell::new(None));

    /// Un camino con nombre ("Home:x/y", "Packages:TitanKaizark") por la tabla de nombres del proceso (la que da
    /// `sesiones`, como en las órdenes): la raíz del servicio de archivos de su capa `capa` (0 la primera) y, en `sub`, el
    /// camino dentro de ella (con su cero). -1 si no hay ese nombre, esa capa o no cabe.
    ///
    /// # Safety
    /// `camino` es un texto acabado en cero; `sub` apunta a `cap` bytes escribibles.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn dash_resolver(camino: *const c_char, capa: i32, sub: *mut c_char, cap: i32) -> i32 {
        if camino.is_null() || capa < 0 {
            return -1;
        }
        // SAFETY: un solo hilo; nadie guarda la referencia.
        let g = unsafe { &mut *NOMBRES.0.get() };
        if g.is_none() {
            *g = Some(dashos::llaves::buscar("sesiones").and_then(dashos::asignaciones::pedir_tabla));
        }
        let Some(Some(tabla)) = g.as_ref() else { return -1 };
        let c = unsafe { core::ffi::CStr::from_ptr(camino) }.to_bytes();
        let mut s = dashos::asignaciones::Sitios::nuevos();
        if tabla.resolver(c, &mut s).is_err() {
            return -1;
        }
        let Some((raiz, resto)) = s.sitio(capa as usize) else { return -1 };
        let mut t = Vec::with_capacity(resto.len() + 1);
        t.extend_from_slice(resto);
        t.push(0);
        if unsafe { copiar_c(&t, sub, cap) } { raiz as i32 } else { -1 }
    }
}
