//! El pegamento de la caja Amiga: exec (`caja/exec`), dos (`caja/dos`), graphics e intuition (`caja/intuition`) y
//! utility (`caja/utility`) y timer.device (`caja/timer`), enchufadas en el proceso de la caja (`caja/caja.c`).
//!
//! La caja sigue en C: el JIT de Emu68 necesita sus registros fijos (x12 a x29 y v19 a v26) y el C que lo rodea
//! (`MainLoop`, el vigilante, la entrada) se compila con esas reservas, que rustc no sabe hacer. Lo de Rust se llama
//! solo desde dos sitios donde los registros del 68k no importan: `caja_main`, antes y después de cada `MainLoop`, y
//! `dashos_native_call`, que el JIT llama tras guardar x0..x30 en la pila y que los recarga al volver (parche 0002).
//! Rust no toca los registros de coma flotante (destino `softfloat`).
//!
//! Este crate es una biblioteca estática (`staticlib`) que el `Makefile` de la caja enlaza con el C. Tiene el estado
//! de las bibliotecas (un solo valor, `CAJA`), la memoria del 68k para ellas (`memoria.rs`), el servicio de archivos
//! para dos (`archivos.rs`) y el compositor para intuition (`compositor.rs`). El `unsafe` imprescindible está aquí y
//! en esos módulos, cada uno con su porqué.

#![no_std]

extern crate alloc;

#[cfg(feature = "dashos")]
mod archivos;
#[cfg(not(feature = "dashos"))]
#[path = "linux/archivos.rs"]
mod archivos;
#[cfg(feature = "dashos")]
mod aviso;
#[cfg(not(feature = "dashos"))]
#[path = "linux/aviso.rs"]
mod aviso;
mod chips;
mod compositor;
// A2: los programas Amiga que se piden desde DashOS (el dock), a la caja de usar.
#[cfg(feature = "dashos")]
mod lanzar;
#[cfg(feature = "dashos")]
mod transporte;
#[cfg(not(feature = "dashos"))]
#[path = "linux/transporte.rs"]
mod transporte;
mod defensa;
mod faltan;
#[cfg(all(target_arch = "x86_64", feature = "dashos"))]
mod jit;
mod maquina;
mod maquina_ventana;
// M7: la ROM de la máquina entera elegida en Ajustes (`ENVARC:Amiga/machine`), por el servicio de archivos de DashOS.
#[cfg(feature = "dashos")]
mod maquina_rom;
mod mates;
mod ffp;
mod dispositivos;
mod iconos;
// La red y el sonido van por servicios de DashOS; en Linux, de momento, sin servicio (la caja dice que no los hay).
#[cfg(feature = "dashos")]
mod red;
#[cfg(not(feature = "dashos"))]
#[path = "linux/red.rs"]
mod red;
#[cfg(not(feature = "dashos"))]
#[path = "linux/letras.rs"]
mod letras;
#[cfg(feature = "dashos")]
mod sonido;
#[cfg(not(feature = "dashos"))]
#[path = "linux/sonido.rs"]
mod sonido;
mod cia;
mod interrupciones;
mod asl;
mod comodidades;
mod ordenes;
mod memoria;
mod multitarea;
mod plataforma;
#[cfg(feature = "dashos")]
mod preguntador;
#[cfg(not(feature = "dashos"))]
#[path = "linux/preguntador.rs"]
mod preguntador;
mod procesos;
mod ramlib;
// Las llamadas al sistema de Linux (los ficheros de linux/archivos.rs).
#[cfg(not(feature = "dashos"))]
#[path = "linux/sys.rs"]
mod sys;
mod tema;

/// S28: lo que comparten la caja, `sesiones` y `guardian` para preguntar por los ficheros protegidos.
#[cfg(feature = "dashos")]
#[path = "../../../usuario/src/preguntas_ficheros.rs"]
#[allow(dead_code)]
mod pf;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::alloc::{GlobalAlloc, Layout};
use core::cell::UnsafeCell;

use caja_exec::estructuras::{memf, msgport, node, nt, task};
use caja_exec::{Accion, Config, Destino, Exec, Memoria, Registros, lvo};
use caja_intuition::{CajaGrafica, Numeros};
use caja_timer::{Reloj, Temporizador};
use caja_utility::Utilidad;

use archivos::Fs;
use caja_dos::compuesto::Compuesto;
use caja_dos::guardia::Guardia;
use defensa::{Deshecho, Foto};
use compositor::CompositorWayland;
use memoria::MemoriaCaja;

// --- La memoria de Rust: un montón TLSF de la caja (caja.c), aparte del de Emu68 ---

unsafe extern "C" {
    fn caja_monton_reservar(tam: usize, alin: usize) -> *mut u8;
    fn caja_monton_soltar(p: *mut u8);
    fn caja_ejecutar_68k(pc: u32, r: *mut u32, usuario: i32) -> i32;
    fn caja_tomar_cerrar() -> i32;
    fn caja_jit_olvidar();
    fn caja_tomar_ctrl_c() -> i32;
    fn caja_tomar_pilas_raras() -> i32;
    fn caja_espera_maxima_us() -> u64;
}

struct Monton;

// SEGURIDAD: `caja_monton_reservar` da memoria nueva con la alineación pedida (TLSF de Emu68), o nulo; Rust solo la
// usa desde el hilo principal de la caja (el vigilante no llama nunca a Rust), así que no hace falta cerrojo.
unsafe impl GlobalAlloc for Monton {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        unsafe { caja_monton_reservar(l.size().max(1), l.align()) }
    }
    unsafe fn dealloc(&self, p: *mut u8, _l: Layout) {
        unsafe { caja_monton_soltar(p) }
    }
}

#[global_allocator]
static MONTON: Monton = Monton;

#[panic_handler]
fn panico(info: &core::panic::PanicInfo) -> ! {
    plataforma::decir!("  [caja-amiga] pánico en las bibliotecas nativas: {}", info);
    plataforma::acabar()
}

// --- El estado de la caja ---

/// Dónde empiezan los números nativos de dos: `0x100 + entrada` (la 5, Open, es la 0x105). Exec usa del 1 al 255,
/// graphics desde 0x400 e intuition desde 0x600 (`caja_intuition::Numeros`), utility desde 0x800, timer.device
/// desde 0x880, gadtools desde 0xA00 y BOOPSI desde 0xB00 (su despachador y las bibliotecas de ReAction): no chocan.
const N_DOS: u16 = 0x100;
const N_UTILITY: u16 = 0x800;
const N_TIMER: u16 = 0x880;
/// ramlib (`ramlib.rs`): cargar de disco y soltar lo cargado.
/// `OpenLibrary` de exec (su entrada).
const N_OPEN_LIBRARY: u16 = 92;
/// mathieeesingbas.library (`mates.rs`).
const N_MATES: u16 = 0xD80;
/// Las bibliotecas nativas de la rama amiga-apps, desde 0x1000 (cybergraphics y Picasso96 llegan a 0xE7F):
/// mathffp.library (`ffp.rs`).
const N_FFP: u16 = 0x1000;
/// console.device y input.device (`dispositivos.rs`).
const N_CONSOLA: u16 = 0x1020;
const N_ENTRADA: u16 = 0x1040;
/// icon.library y workbench.library (`caja/icono`, `iconos.rs`): de 0x1300, 49 números.
const N_ICONO: u16 = 0x1300;
/// bsdsocket.library (`caja/bsdsocket`, `red.rs`): de 0x1100, 135 números.
const N_BSD: u16 = 0x1100;
/// ahi.device, AHI y audio.device (`caja/sonido`, `sonido.rs`): de 0x1200, 29 números.
const N_SONIDO: u16 = 0x1200;
/// ciaa.resource y ciab.resource (`cia.rs`): de 0x1400, 8 números.
const N_CIA: u16 = 0x1400;
/// asl.library (`asl.rs`): de 0x1480, 10 números.
const N_ASL: u16 = 0x1480;
/// commodities.library (`comodidades.rs`): de 0x1500, 35 números.
const N_CX: u16 = 0x1500;
const N_RAMLIB_CARGAR: u16 = 0xD00;
const N_RAMLIB_SOLTAR: u16 = 0xD01;
/// Las raíces de la caja en el servicio de archivos (`usuario/src/bin/inicio.rs`, S28): la 0, su cajón (leer y
/// escribir), que es `Caja:`; la 1, el disco para leer, que es `SYS:`. Con una ficha vieja (solo la 0, el disco), `SYS:`
/// va en la 0.
#[cfg(feature = "dashos")]
const RAIZ_CAJA: u32 = 0;
#[cfg(feature = "dashos")]
const RAIZ_SYS: u32 = 1;
/// S47, tarea 2: la raíz de mentira de `Home:` (`caja_dos::compuesto`), que el servicio no da.
#[cfg(feature = "dashos")]
const RAIZ_HOME: u32 = 15;
/// S48, punto 7: y la de `Packages:`, con solo `Amiga` (`Packages/Amiga` del disco, para leer): los programas Amiga que
/// instaló Paq para todos.
#[cfg(feature = "dashos")]
const RAIZ_PAQUETES: u32 = 14;

/// Lo que hay debajo de dos en la caja: la guardia, el `Packages:` de mentira y el `Home:` de mentira, y los ficheros.
pub type FsCaja = Guardia<Compuesto<Compuesto<Fs>>>;
/// S47, tarea 2: los cajones de `Home:` que `sesiones` cede a la caja al entrar la persona, y en qué raíz (los mismos
/// huecos que `HOME_AMIGA` de `usuario/src/bin/sesiones.rs`). `Amiga`, para leer y escribir; los otros, para leer.
#[cfg(feature = "dashos")]
const HOME_AMIGA: [(&str, u32); 3] = [("Amiga", 10), ("Music", 11), ("Pictures", 12)];
/// Negativas de la guardia que se escriben de cada tarea (las demás solo se cuentan).
const NEGADOS_A_LA_VISTA: u32 = 4;
/// La interrupción de nivel 6 de la caja (`N_INTERRUPCION` de caja.h).
const N_INTERRUPCION: u16 = 0xff01;
/// Llaves de la caja (`kernel/src/inicio.rs`): 1 el permiso de página 0, 2 el canal "ventanas", 3 "archivos".
/// Las llaves de los canales, por su nombre en la tabla de llaves (A1: la caja de usar lleva una de datos más,
/// "caja-uso", y los números se corren); sin tabla, las de siempre.
#[cfg(feature = "dashos")]
fn llave_ventanas() -> u32 {
    dashos::llaves::buscar("ventanas").unwrap_or(2)
}
/// En la caja de Linux no hay tabla de llaves: la de siempre.
#[cfg(not(feature = "dashos"))]
fn llave_ventanas() -> u32 {
    2
}
#[cfg(feature = "dashos")]
fn llave_archivos() -> u32 {
    dashos::llaves::buscar("archivos").unwrap_or(3)
}
/// Lo más que una tarea espera en `Wait` sin que llegue nada antes de que la caja la corte.
const ESPERA_MAXIMA_US: u64 = 60_000_000;
/// Avisos del Enforcer que se escriben de cada tarea (los demás solo se cuentan).
const AVISOS_A_LA_VISTA: u32 = 6;

struct Caja {
    ex: Exec<MemoriaCaja>,
    consola: Consola,
    dos: caja_dos::Dos<FsCaja>,
    gr: CajaGrafica<CompositorWayland>,
    util: Utilidad,
    timer: Temporizador,
    /// console.device e input.device (`dispositivos.rs`), y lo que no hicieron.
    disp: dispositivos::Dispositivos,
    iconos: caja_icono::Iconos,
    bsd: caja_bsdsocket::Bsdsocket,
    red: red::RedCaja,
    sonido: caja_sonido::Sonido,
    salida: sonido::SalidaCaja,
    cias: cia::Cias,
    asl: asl::Asl,
    cx: comodidades::Cx,
    /// Las órdenes de RunCommand y SystemTagList en marcha (`ordenes.rs`).
    ordenes: Vec<ordenes::Orden>,
    siguiente_orden: u32,
    disp_faltan: Vec<&'static str>,
    /// La traza de las llamadas nativas (rama amiga-apps): los nombres de las tareas que se trazan, de la variable
    /// global `traza-amiga` (`ENV:traza-amiga`, separados por espacios; `*`, todas), que se relee al lanzar cada
    /// programa y cada proceso nuevo. Vacía, no cuesta más que mirar si está vacía.
    traza: Vec<Vec<u8>>,
    dos_base: u32,
    /// Hay dibujo sin mandar al compositor.
    sucio: bool,
    /// Avisos de la tarea en marcha: cuántos, y cuántos se han escrito.
    avisos: u32,
    avisos_dichos: u32,
    /// Negativas de la guardia de la tarea en marcha: cuántas, y cuántas se han escrito.
    negados: u32,
    negados_dichos: u32,
    /// La foto del sistema recién montado (S28) y lo que se deshizo tras el último programa.
    foto: Option<Foto>,
    /// En el arranque de la caja de Linux (`caja_arranque`): lo que se reserve es del sistema y no se deshace al acabar.
    arranque: bool,
    deshecho: Deshecho,
    /// El `tc_TrapCode` de las tareas de la caja (`TRAMPA_DEFECTO` de caja.h).
    trampa: u32,
    /// Llamadas anidadas (68k desde una función nativa) de la tarea en marcha, y las que no se pudieron hacer.
    anidadas: u32,
    anidadas_no: u32,
    /// Excepciones de tarea (`tc_ExceptCode`) entregadas.
    excepciones: u32,
    /// Los procesos nuevos van sin consola (`caja_sin_consola`).
    sin_consola: bool,
    /// El cajón del programa que se va a lanzar (`PROGDIR:`), cuando el nombre de la tarea no lo lleva: el de la caja de
    /// Linux, que da el nombre corto del fichero (`caja_programa_cajon`). Se gasta al crear su proceso.
    cajon_programa: Option<Vec<u8>>,
    /// El número nativo de `WaitTOF`: espera un cuadro (20 ms) atendiendo al compositor, como el Amiga espera al
    /// barrido vertical. Los bucles que leen eventos sin esperar (`GT_GetIMsg` y `WaitTOF`) los reciben así.
    n_waittof: u16,
    /// ramlib: lo cargado de disco, lo soltado y cuántas cargas se han dicho.
    ramlib_cargas: u32,
    ramlib_soltadas: u32,
    ramlib_dichas: u32,
    /// Lo que falta (`faltan.rs`) y la dirección de vuelta de la llamada en curso (quién la hizo).
    faltan: faltan::Faltan,
    /// Lo cargado de disco por ramlib que sigue en memoria: (lista de segmentos, sus rangos, nombre, si es compartido),
    /// para decir quién llama. Compartido: de los cajones del sistema (LIBS:, DEVS:, Classes:...), no del `PROGDIR:` de
    /// un programa.
    ramlib_segs: Vec<(u32, Vec<(u32, u32)>, String, bool)>,
    pc_llamada: u32,
    /// El último programa leído de disco para caja.c (`caja_programa_de_disco`): sigue vivo hasta el siguiente.
    programa: Vec<u8>,
    /// Varias tareas (`multitarea.rs`): la tarea del programa en marcha; las que duermen (`Delay`, `WaitTOF`) y
    /// hasta cuándo; cuándo empezó el turno de la que corre; y cuentas para las pruebas (cambios de tarea, tareas
    /// acabadas, aparcadas en la vuelta de un nivel anidado).
    principal: u32,
    /// Las tareas de los programas que hay que cerrar a la fuerza y aún no se pudo (corría una de ellas).
    por_forzar: Vec<u32>,
    dormidas: Vec<(u32, u64)>,
    inicio_turno: u64,
    /// Corre el gancho de un cambio de tarea (`multitarea::gancho`): no se atiende a nadie más.
    en_gancho: bool,
    cambios: u32,
    tareas_acabadas: u32,
    aparcadas: u32,
    procesos_creados: u32,
    /// Turnos quitados por el reloj (una tarea que no llamaba a nada).
    por_reloj: u32,
    /// Lo que hay que hacer cuando acabe cada proceso de `CreateNewProc` (`procesos.rs`).
    al_acabar: alloc::collections::BTreeMap<u32, procesos::AlAcabar>,
    /// K2: los chips del Amiga, si están encendidos (`chips.rs`).
    chips: Option<chips::Encendidos>,
    /// M6: unos chips preparados para el modo mixto (`chips.rs`, `preparados`), y las interrupciones de exec
    /// (`SetIntVector`, `AddIntServer`: `interrupciones.rs`).
    chips_listos: Option<alloc::boxed::Box<caja_chips::Chips>>,
    interrupciones: interrupciones::Interrupciones,
}

/// El estado, para las funciones `extern "C"`.
struct Celda(UnsafeCell<Option<Caja>>);
// SEGURIDAD: solo lo usa el hilo principal de la caja (caja_main y las llamadas nativas que hace el JIT en ese hilo);
// el vigilante no entra nunca en Rust. Las llamadas nativas sí se anidan: una función nativa puede ejecutar 68k
// (`ejecutar_68k`), y ese 68k llamar a otra. Por eso ninguna referencia que dé `caja()` vive a través de
// `ejecutar_68k`: quien la llama la suelta antes y pide otra después (ver `ejecutar_68k`).
unsafe impl Sync for Celda {}
static CAJA: Celda = Celda(UnsafeCell::new(None));

fn caja() -> Option<&'static mut Caja> {
    // SEGURIDAD: ver `Celda`. Cada función `extern "C"` toma la referencia una vez y no la guarda.
    unsafe { (*CAJA.0.get()).as_mut() }
}

/// Lo que dice la caja por la consola: "  [caja-amiga] ...".
/// `CAJA_AMIGA_TRAZA=1` (en Linux): cada llamada a dos.library sale por la consola de la caja, con sus argumentos y lo
/// que devolvió. Con `CAJA_AMIGA_TRAZA=todo`, también las de exec (al entrar, con D0, D1, A0 y A1). Para ver qué
/// espera un programa de otros que no va.
static TRAZA_DOS: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
/// S47, tarea 2d: `SYS:` es el AmigaOS de la persona (no el disco de DashOS); `AmigaOS:` es lo mismo (`ramlib.rs`).
pub(crate) static AMIGAOS_EN_SYS: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
static TRAZA_EXEC: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

pub(crate) fn di(texto: &str) {
    plataforma::decir!("  [caja-amiga] {}", texto);
}

// --- dos sobre exec: la memoria y lo que dos pide a la caja ---

struct CajaDos<'a> {
    ex: &'a mut Exec<MemoriaCaja>,
    consola: &'a mut Consola,
    /// Lo que reserve dos es del sistema, no de la tarea (las bibliotecas que carga ramlib: siguen al acabar ella).
    sistema: bool,
}

/// Lo que escriben los programas en la consola: con un prefijo al principio de cada línea si la caja lo pide (los
/// programas de Dash escriben líneas sueltas; con el prefijo se ve de quién son y las pruebas las encuentran).
#[derive(Default)]
struct Consola {
    prefijo: Vec<u8>,
    linea_nueva: bool,
}

impl caja_dos::Memoria for CajaDos<'_> {
    fn trozo(&self, dir: u32, largo: u32) -> Option<&[u8]> {
        self.ex.mem.trozo(dir, largo)
    }
    fn trozo_mut(&mut self, dir: u32, largo: u32) -> Option<&mut [u8]> {
        self.ex.mem.trozo_mut(dir, largo)
    }
}

/// Segundos de 1970 a 1978 (la época del Amiga).
const DE_1970_A_1978: u64 = 2922 * 86400;

impl caja_dos::Caja for CajaDos<'_> {
    fn reservar(&mut self, largo: u32) -> u32 {
        let d = self.ex.alloc_vec(largo, memf::PUBLIC | memf::CLEAR).unwrap_or(0);
        if self.sistema && d != 0 {
            self.ex.cambiar_dueno(d - 4, 0);
        }
        d
    }
    fn liberar(&mut self, dir: u32, _largo: u32) {
        let _ = self.ex.free_vec(dir);
    }
    fn tarea_actual(&self) -> u32 {
        self.ex.tarea_actual()
    }
    fn hora(&self) -> (u64, u32) {
        let ns = plataforma::hora_ns();
        if ns == 0 {
            // Sin reloj de la hora (la Pi 4, QEMU sin RTC): el 1 de enero de 1978 más lo que lleva encendida.
            let us = plataforma::ahora_us();
            return (DE_1970_A_1978 + us / 1_000_000, (us % 1_000_000) as u32);
        }
        (ns / 1_000_000_000, ((ns % 1_000_000_000) / 1000) as u32)
    }
    fn consola_escribir(&mut self, datos: &[u8]) -> usize {
        if self.consola.prefijo.is_empty() {
            escribir_latin1(datos);
            return datos.len();
        }
        let mut v = Vec::with_capacity(datos.len() + 64);
        for &b in datos {
            if self.consola.linea_nueva {
                v.extend_from_slice(&self.consola.prefijo);
                self.consola.linea_nueva = false;
            }
            v.push(b);
            if b == b'\n' {
                self.consola.linea_nueva = true;
            }
        }
        escribir_latin1(&v);
        datos.len()
    }
    fn consola_leer(&mut self, buf: &mut [u8]) -> usize {
        plataforma::leer_consola(buf)
    }
    fn senales(&mut self, mascara: u32) -> u32 {
        self.ex.set_signal(0, mascara).unwrap_or(0) & mascara
    }
    fn senalar(&mut self, tarea: u32, senales: u32) {
        // La tarea despertada correrá cuando le toque (dos no cede aquí).
        let _ = self.ex.signal(tarea, senales);
    }
    fn mandar_mensaje(&mut self, puerto: u32, msg: u32) {
        let _ = self.ex.put_msg(puerto, msg);
    }
    fn reservar_sistema(&mut self, largo: u32) -> u32 {
        let d = self.ex.alloc_vec(largo, memf::PUBLIC | memf::CLEAR).unwrap_or(0);
        if d != 0 {
            self.ex.cambiar_dueno(d - 4, 0);
        }
        d
    }
}

/// Escribe texto del Amiga (Latin-1) en la consola de la plataforma (UTF-8), por trozos.
fn escribir_latin1(datos: &[u8]) {
    // En Linux, lo que ya es UTF-8 va tal cual: el texto de un fichero de Linux que el programa copia a la salida (Type)
    // no sale doble codificado. El Latin-1 de los programas casi nunca forma UTF-8 válido fuera del ASCII.
    #[cfg(not(feature = "dashos"))]
    if let Ok(s) = core::str::from_utf8(datos) {
        plataforma::consola(s);
        return;
    }
    let mut s = String::new();
    for &b in datos {
        s.push(b as char);
        if s.len() >= 200 {
            plataforma::consola(&s);
            s.clear();
        }
    }
    if !s.is_empty() {
        plataforma::consola(&s);
    }
}

// X7: RelevoJIT, el motor de x86 (../motor_relevo.c llama a su interfaz de C); sin nombrarlo, no se enlazaría.
#[cfg(target_arch = "x86_64")]
use relevo as _;

/// X7, x86: la frecuencia del TSC que el kernel dio a la caja al arrancar (entrada_x86.S), para `dashos::ahora_us`: la
/// caja no arranca por `programa!`, que es quien la guarda en los programas de Rust.
#[cfg(all(target_arch = "x86_64", feature = "dashos"))]
#[unsafe(no_mangle)]
pub extern "C" fn caja_rust_frecuencia(f: u64) {
    dashos::FRECUENCIA.store(f, core::sync::atomic::Ordering::Relaxed);
}

// --- Arranque ---

/// Monta exec (la memoria del 68k es `[ram, ram + largo)`, la zona del sistema `[sistema, fin_sistema)` y lo
/// repartible desde `chip`), la dos.library sobre el servicio de archivos (el volumen `SYS:`, de solo lectura) y
/// graphics e intuition sobre el compositor. Escribe ExecBase en la dirección 4 por `pagina0`, la proyección de
/// escribir de la página 0. Devuelve ExecBase, o 0 si no pudo.
///
/// # Safety
/// `[ram, ram + largo)` tiene que estar proyectado para leer y escribir, y `pagina0` ser una página de 4 KB proyectada
/// para escribir; las dos, para siempre.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn caja_rust_arrancar(
    ram: u32,
    largo: u32,
    pagina0: u64,
    sistema: u32,
    fin_sistema: u32,
    chip: u32,
) -> u32 {
    let mem = MemoriaCaja::nueva(ram, largo, pagina0 as usize);
    let config = Config::caja((sistema, fin_sistema), chip, ram + largo);
    let mut ex = match Exec::arrancar(mem, config) {
        Ok(e) => e,
        Err(f) => {
            di(&format!("exec no arranca: {:?}", f));
            return 0;
        }
    };
    // dos.library: un número nativo por entrada, desde la 5 (Open).
    let numeros: Vec<u16> = (caja_dos::lvo::PRIMERA..=caja_dos::lvo::ULTIMA).map(|e| N_DOS + e).collect();
    let dos_base = match ex.crear_biblioteca_nativa("dos.library", 40, 1, &numeros, 0x200) {
        Ok(b) => b,
        Err(f) => {
            di(&format!("dos.library no se crea: {:?}", f));
            return 0;
        }
    };
    if let Err(f) = poner_raiz_de_dos(&mut ex, dos_base) {
        di(&format!("dos.library: sin RootNode ({:?})", f));
    }
    let mut consola = Consola::default();
    let (dos, vol) = montar_volumenes(&mut ex, &mut consola);
    let comp = CompositorWayland::conectar(llave_ventanas());
    let conectado = comp.conectado;
    let gr = match CajaGrafica::instalar(&mut ex, comp, Numeros::default()) {
        Ok(g) => g,
        Err(f) => {
            di(&format!("graphics e intuition no se instalan: {:?}", f));
            return 0;
        }
    };
    let util = match Utilidad::instalar(&mut ex, N_UTILITY) {
        Ok(u) => u,
        Err(f) => {
            di(&format!("utility.library no se crea: {:?}", f));
            return 0;
        }
    };
    let timer = match Temporizador::instalar(&mut ex, N_TIMER) {
        Ok(t) => t,
        Err(f) => {
            di(&format!("timer.device no se crea: {:?}", f));
            return 0;
        }
    };
    let disp = match dispositivos::Dispositivos::instalar(&mut ex, N_CONSOLA, N_ENTRADA) {
        Ok(d) => d,
        Err(f) => {
            di(&format!("console.device e input.device no se crean: {:?}", f));
            return 0;
        }
    };
    di(&format!("console.device e input.device nativos (Rust): ${:x} y ${:x}", disp.consola, disp.entrada));
    let iconos = match caja_icono::Iconos::instalar(&mut ex, N_ICONO) {
        Ok(i) => i,
        Err(f) => {
            di(&format!("icon.library y workbench.library no se crean: {:?}", f));
            return 0;
        }
    };
    di("icon.library y workbench.library nativas (Rust)");
    let bsd = match caja_bsdsocket::Bsdsocket::instalar(&mut ex, N_BSD) {
        Ok(b) => b,
        Err(f) => {
            di(&format!("bsdsocket.library no se crea: {:?}", f));
            return 0;
        }
    };
    let mut son = match caja_sonido::Sonido::instalar(&mut ex, N_SONIDO) {
        Ok(s) => s,
        Err(f) => {
            di(&format!("ahi.device y audio.device no se crean: {:?}", f));
            return 0;
        }
    };
    let salida = sonido::SalidaCaja::nueva();
    if let Some(us) = salida.adelanto_us() {
        son.poner_adelanto(us);
    }
    di(&format!(
        "ahi.device y audio.device nativos (Rust): ${:x} y ${:x}, {}",
        son.base_ahi(),
        son.base_audio(),
        if salida.hay_servicio() { "por el servicio de sonido" } else { "sin la llave del sonido: callados" }
    ));
    let cias = match cia::Cias::instalar(&mut ex, N_CIA) {
        Ok(c) => c,
        Err(f) => {
            di(&format!("ciaa.resource y ciab.resource no se crean: {:?}", f));
            return 0;
        }
    };
    di(&format!(
        "ciaa.resource y ciab.resource nativos (Rust): ${:x} y ${:x} ({}), sobre los CIA de los chips (el modo mixto)",
        cias.bases[0],
        cias.bases[1],
        cia::FUNCIONES.join(", ")
    ));
    let asl = match asl::Asl::instalar(&mut ex, N_ASL) {
        Ok(a) => a,
        Err(f) => {
            di(&format!("asl.library no se crea: {:?}", f));
            return 0;
        }
    };
    di(&format!("asl.library nativa (Rust): ${:x}, con el pedidor de ficheros de la caja", asl.base));
    let cx = match comodidades::Cx::instalar(&mut ex, N_CX) {
        Ok(x) => x,
        Err(f) => {
            di(&format!("commodities.library no se crea: {:?}", f));
            return 0;
        }
    };
    di(&format!("commodities.library nativa (Rust): ${:x} (los objetos, sin sucesos de entrada aún)", cx.base));
    let red = red::RedCaja::nueva();
    di(&format!(
        "bsdsocket.library nativa (Rust): ${:x}, {}",
        bsd.base(),
        if red.hay_servicio() { "sobre el servicio de red" } else { "sin la llave de la red: no hay red" }
    ));
    let (an, al) = caja_intuition::Compositor::tamano_escritorio(&gr.comp);
    let base = ex.base();
    di(&format!(
        "exec, dos, graphics e intuition nativas (Rust): ExecBase ${:x}, dos ${:x}, graphics ${:x}, intuition ${:x}",
        base,
        dos_base,
        gr.gfx_base(),
        gr.intuition_base()
    ));
    di(&format!("utility.library y timer.device nativos (Rust): ${:x} y ${:x}", util.base(), timer.base()));
    di(&format!("gadtools.library nativa (Rust): ${:x}", gr.gadtools_base()));
    let mates_base = match mates::instalar(&mut ex, N_MATES) {
        Ok(b) => b,
        Err(f) => {
            di(&format!("mathieeesingbas.library no se crea: {:?}", f));
            return 0;
        }
    };
    di(&format!("mathieeesingbas.library nativa (Rust): ${:x}", mates_base));
    let nums: Vec<u16> = (0..ffp::FUNCIONES.len() as u16).map(|i| N_FFP + i).collect();
    let cc: Vec<u16> = ffp::CON_CC.iter().map(|&i| N_FFP + i as u16).collect();
    match ex.crear_biblioteca_nativa_con_cc("mathffp.library", 40, 1, &nums, 34, &cc) {
        Ok(b) => di(&format!("mathffp.library nativa (Rust): ${:x}", b)),
        Err(f) => di(&format!("mathffp.library no se crea: {:?}", f)),
    }
    let (capas, teclas) = gr.capas_bases();
    di(&format!("layers.library y keymap.library nativas (Rust): ${:x} y ${:x}", capas, teclas));
    di(&format!("cybergraphics.library y Picasso96API.library nativas (Rust): ${:x} y ${:x}", gr.cgx_base(), gr.p96_base()));
    di(&format!(
        "{}; compositor: {}, Workbench de {}x{}",
        vol,
        if conectado { "conectada por Wayland" } else { "sin conexión" },
        an,
        al
    ));
    let foto = Foto::hacer(&ex);
    di(&format!(
        "defensa: foto de {} tablas de saltos y de los vectores de ExecBase; lo que cambie un programa se deshace al acabar",
        foto.bibliotecas()
    ));
    let mut c = Caja {
        ex,
        consola,
        dos,
        gr,
        util,
        timer,
        disp,
        iconos,
        bsd,
        red,
        sonido: son,
        salida,
        cias,
        asl,
        cx,
        ordenes: Vec::new(),
        siguiente_orden: 0,
        disp_faltan: Vec::new(),
        traza: Vec::new(),
        dos_base,
        sucio: false,
        avisos: 0,
        avisos_dichos: 0,
        negados: 0,
        negados_dichos: 0,
        foto: Some(foto),
        arranque: false,
        deshecho: Deshecho::default(),
        trampa: 0,
        anidadas: 0,
        anidadas_no: 0,
        excepciones: 0,
        n_waittof: 0,
        sin_consola: false,
        cajon_programa: None,
        ramlib_cargas: 0,
        ramlib_soltadas: 0,
        ramlib_dichas: 0,
        faltan: faltan::Faltan::default(),
        ramlib_segs: Vec::new(),
        pc_llamada: 0,
        programa: Vec::new(),
        principal: 0,
        por_forzar: Vec::new(),
        dormidas: Vec::new(),
        inicio_turno: 0,
        en_gancho: false,
        cambios: 0,
        tareas_acabadas: 0,
        aparcadas: 0,
        procesos_creados: 0,
        por_reloj: 0,
        al_acabar: alloc::collections::BTreeMap::new(),
        chips: None,
        chips_listos: chips::preparados(),
        interrupciones: interrupciones::Interrupciones::default(),
    };
    #[cfg(not(feature = "dashos"))]
    match sys::entorno(b"CAJA_AMIGA_TRAZA\0") {
        Some(b"1") => TRAZA_DOS.store(true, core::sync::atomic::Ordering::Relaxed),
        Some(b"todo") => {
            TRAZA_DOS.store(true, core::sync::atomic::Ordering::Relaxed);
            TRAZA_EXEC.store(true, core::sync::atomic::Ordering::Relaxed);
        }
        _ => {}
    }
    // ramlib: lo que no está en memoria, de disco (`ramlib.rs`). Sus asignaciones, a los cajones que haya.
    c.ex.poner_ramlib(N_RAMLIB_CARGAR, N_RAMLIB_SOLTAR);
    {
        let mut cd = CajaDos { ex: &mut c.ex, consola: &mut c.consola, sistema: false };
        let mut hechas = Vec::new();
        for (nombre, ruta) in [("LIBS", "Caja:Libs"), ("DEVS", "Caja:Devs"), ("Classes", "Caja:Classes"), ("FONTS", "Caja:Fonts")] {
            if c.dos.asignar(&mut cd, nombre, ruta).is_ok() {
                hechas.push(alloc::format!("{}: {}", nombre, ruta));
            }
        }
        di(&format!("ramlib: lo que no es nativo se carga de disco; {}", if hechas.is_empty() { String::from("sin cajones") } else { hechas.join(", ") }));
        // Las de los comandos (`C:`, `S:`, `L:`, `LOCALE:`), si el cajón las tiene: Which, Execute y los programas que
        // abren "C:..." o "LOCALE:..." las dan por hechas. Solo en la caja de Linux, que ejecuta los comandos del
        // usuario: en DashOS, `S:` sobre el cajón de la caja dejaría a un programa escribir su `S:Startup-Sequence`
        // (la prueba de malware de S28 lo niega).
        #[cfg(not(feature = "dashos"))]
        let mut comandos = Vec::new();
        #[cfg(not(feature = "dashos"))]
        {
            for (nombre, ruta) in [("C", "Caja:C"), ("S", "Caja:S"), ("L", "Caja:L"), ("LOCALE", "Caja:Locale")] {
                if c.dos.asignar(&mut cd, nombre, ruta).is_ok() {
                    comandos.push(alloc::format!("{}: {}", nombre, ruta));
                }
            }
            if !comandos.is_empty() {
                di(&format!("comandos: {}", comandos.join(", ")));
            }
        }
        // `T:` y `ENV:`, que los programas dan por hechos (en un Amiga, en `RAM:`): en el cajón de la caja, que es lo que
        // tiene para escribir. Sin `T:`, Tachyon no puede dejar ahí las imágenes que decodifica (el logo de su página).
        // Y, en la caja de Linux, `ENVARC:` (en un Amiga, `SYS:Prefs/Env-Archive`), donde los programas guardan sus
        // preferencias: sin él, el `StartNotify` de AmigaAMP sobre las suyas fallaba. En DashOS, no: sería un cajón
        // más en el disco (la prueba del disco de arranque-virt lo mira entero).
        let mut temporales = Vec::new();
        #[cfg(feature = "dashos")]
        let suyas = [("T", "Caja:T"), ("ENV", "Caja:Env")];
        #[cfg(not(feature = "dashos"))]
        let suyas = [("T", "Caja:T"), ("ENV", "Caja:Env"), ("ENVARC", "Caja:EnvArc")];
        for (nombre, ruta) in suyas {
            match c.dos.asignar_creando(&mut cd, nombre, ruta) {
                Ok(()) => temporales.push(alloc::format!("{}: {}", nombre, ruta)),
                Err(e) => temporales.push(alloc::format!("{}: no ({})", nombre, e)),
            }
        }
        di(&format!("temporales: {}", temporales.join(", ")));
        // El AmigaOS del usuario, si lo dio (`SYS:Prefs/amigaos`): detrás de lo nativo y de la caja.
        di(&ramlib::montar_amigaos(&mut c.dos, &mut cd));
        // En Linux, también el de `$CAJA_AMIGAOS` (una carpeta de Linux con un AmigaOS: Libs, Classes, Devs...).
        #[cfg(not(feature = "dashos"))]
        if let Some(ruta) = archivos::amigaos_de_linux() {
            di(&ramlib::montar_amigaos_en(&mut c.dos, &mut cd, &ruta, ""));
        }
        // El arranque de serie, si el cajón de la caja es nuevo (`S:Caja-Startup`).
        #[cfg(not(feature = "dashos"))]
        if let Some(d) = archivos::arranque_de_serie(&archivos::cajon_de_la_caja()) {
            di(&format!("arranque: {}", d));
        }
    }
    // La traza de `ENV:traza-amiga` también para el primer programa (no solo para los que se lanzan después).
    releer_traza(&mut c);
    c.n_waittof = c.gr.numero_graphics("WaitTOF").unwrap_or(0);
    decir_compositor(&mut c);
    // SEGURIDAD: ver `caja()`; aquí se pone el valor por primera vez.
    unsafe {
        *CAJA.0.get() = Some(c);
    }
    // aviso-cajas: el aviso de memoria baja, por `sesiones`.
    aviso::escuchar();
    base
}

/// Los volúmenes de dos: en DashOS, sobre el servicio de archivos: `SYS:` (el disco, de solo lectura) y `Caja:` (su
/// cajón). Lo que dice de ellos, para la consola.
#[cfg(feature = "dashos")]
fn montar_volumenes(ex: &mut Exec<MemoriaCaja>, consola: &mut Consola) -> (caja_dos::Dos<FsCaja>, String) {
    let fs = Fs::abrir(llave_archivos());
    let hay_fs = fs.is_some();
    let mut fs = fs.unwrap_or_else(Fs::sin_servicio);
    let con_cajon = hay_fs && caja_dos::SistemaArchivos::mirar(&mut fs, RAIZ_SYS, "").is_ok();
    // Con su cajón, lo de solo lectura lo ponen dos, volumen a volumen (la guardia; decisión 8), y el servicio con las
    // raíces; con una ficha vieja, también el adaptador.
    fs.solo_lectura = !con_cajon;
    let servicio = if con_cajon { comprobar_servicio(&mut fs) } else { String::new() };
    // S47, tarea 2c: la caja de usar (con la llave "caja-uso") la lanza `inicio` al entrar la persona, y `sesiones` le
    // cede `Home:Amiga` en cuanto llega su alta: se espera a tenerlo (hasta 10 s) y es su `Caja:`, con `T:` y `ENV:`.
    // Sin él (o en las imágenes de prueba, que la lanzan antes de que entre nadie), el cajón común de siempre.
    let cajon_home = con_cajon && dashos::llaves::buscar("caja-uso").is_some() && {
        let t0 = dashos::ahora_us();
        loop {
            if caja_dos::SistemaArchivos::mirar(&mut fs, HOME_AMIGA[0].1, "").is_ok() {
                break true;
            }
            if dashos::ahora_us() - t0 > 10_000_000 {
                break false;
            }
            dashos::dormir_us(50_000);
        }
    };
    // S47, tarea 2d: en la caja de la persona, `SYS:` es su AmigaOS (la carpeta de `Prefs/amigaos` del disco), de solo
    // leer: el disco de DashOS no se le enseña. Sin AmigaOS, el disco, como antes.
    let carpeta_amigaos = if cajon_home { amigaos_del_disco(&mut fs) } else { None };
    // S47, tarea 2: `Home:`, con los cajones de `Home:` que `sesiones` le cede al entrar la persona (`HOME_AMIGA`).
    let fs = if con_cajon { Compuesto::con(fs, RAIZ_HOME, &HOME_AMIGA) } else { Compuesto::nuevo(fs) };
    let fs = if con_cajon { Compuesto::con_caminos(fs, RAIZ_PAQUETES, &[("Amiga", RAIZ_SYS, "Packages/Amiga")]) } else { Compuesto::nuevo(fs) };
    let mut dos = caja_dos::Dos::nuevo(Guardia::nueva(fs));
    // S28: con su cajón, lo que la guardia no deja cambiar se pregunta al usuario por `sesiones` y `guardian`.
    if con_cajon {
        dos.fs.poner_preguntador(alloc::boxed::Box::new(preguntador::PorSesiones));
    }
    // Abierta por la guardia (que solo conoce las asas que pasan por ella).
    let sys_amigaos = carpeta_amigaos.and_then(|c| match caja_dos::SistemaArchivos::buscar(&mut dos.fs, RAIZ_SYS, &c) {
        Ok((a, d)) if matches!(d.tipo, caja_dos::fs::Tipo::Cajon) => Some((a, c)),
        _ => None,
    });
    let mut vol = String::from("sin servicio de archivos");
    if hay_fs {
        let mut cd = CajaDos { ex, consola, sistema: false };
        let sys = if con_cajon { sys_amigaos.as_ref().map_or(RAIZ_SYS, |s| s.0) } else { RAIZ_CAJA };
        vol = match dos.montar(&mut cd, "SYS", sys, true) {
            Ok(()) if sys_amigaos.is_some() => {
                AMIGAOS_EN_SYS.store(true, core::sync::atomic::Ordering::Relaxed);
                format!("SYS: el AmigaOS de la persona ({}), de solo lectura; el disco de DashOS no se le enseña", sys_amigaos.as_ref().map_or("", |s| s.1.as_str()))
            }
            Ok(()) => String::from("SYS: sobre el servicio de archivos (la raíz de su ficha, de solo lectura)"),
            Err(e) => format!("SYS: no se monta (error {})", e),
        };
        if con_cajon {
            let (raiz_caja, que) = if cajon_home { (HOME_AMIGA[0].1, "Home:Amiga, de la persona") } else { (RAIZ_CAJA, "su cajón") };
            match dos.montar(&mut cd, "Caja", raiz_caja, false) {
                Ok(()) => di(&format!("Caja: {}, para escribir; {}", que, servicio)),
                Err(e) => di(&format!("Caja: no se monta (error {})", e)),
            }
            match dos.montar(&mut cd, "Home", RAIZ_HOME, false) {
                Ok(()) => di("Home: lo de la persona que le toca (Amiga, Music y Pictures), cuando entre"),
                Err(e) => di(&format!("Home: no se monta (error {})", e)),
            }
            match dos.montar(&mut cd, "Packages", RAIZ_PAQUETES, true) {
                Ok(()) => di("Packages: los programas Amiga que instaló Paq (Packages:Amiga), de solo lectura"),
                Err(e) => di(&format!("Packages: no se monta (error {})", e)),
            }
        }
    }
    (dos, vol)
}

/// S47, tarea 2d: la carpeta del AmigaOS que dice `Prefs/amigaos` del disco (la raíz `RAIZ_SYS`), si es un cajón.
/// `None` si no la hay o no vale (las mismas reglas que `ramlib::montar_amigaos`).
#[cfg(feature = "dashos")]
fn amigaos_del_disco(fs: &mut Fs) -> Option<String> {
    use caja_dos::SistemaArchivos as S;
    let (asa, _) = S::buscar(fs, RAIZ_SYS, "Prefs/amigaos").ok()?;
    let mut buf = [0u8; 256];
    let n = S::leer(fs, asa, 0, &mut buf).unwrap_or(0);
    let _ = S::cerrar(fs, asa);
    let linea = buf[..n].split(|&b| b == b'\n').next().unwrap_or(&[]);
    let carpeta = core::str::from_utf8(linea).ok()?.trim().trim_start_matches('/');
    if carpeta.is_empty() || carpeta.contains(':') || carpeta.split('/').any(|p| p == ".." || p == ".") || carpeta.len() > 200 {
        return None;
    }
    match S::mirar(fs, RAIZ_SYS, carpeta) {
        Ok(d) if matches!(d.tipo, caja_dos::fs::Tipo::Cajon) => Some(String::from(carpeta)),
        _ => None,
    }
}

/// En Linux (L4, docs/CAJA_LINUX_LOOP.md), sobre sus ficheros (`linux/archivos.rs`): `Linux:` es la raíz de Linux y el
/// volumen de arranque (el programa empieza en el directorio actual de Linux: `crear_proceso`); `Caja:` y `SYS:`, el
/// cajón de la caja (`$CAJA_AMIGA_SYS`, o `~/.local/share/caja-amiga`), con `LIBS:`, `T:`, `ENV:`... dentro.
#[cfg(not(feature = "dashos"))]
fn montar_volumenes(ex: &mut Exec<MemoriaCaja>, consola: &mut Consola) -> (caja_dos::Dos<FsCaja>, String) {
    let cajon = archivos::cajon_de_la_caja();
    let fs = Compuesto::nuevo(Compuesto::nuevo(Fs::abrir_en(&cajon).unwrap_or_else(Fs::sin_servicio)));
    let mut dos = caja_dos::Dos::nuevo(Guardia::nueva(fs));
    // La guardia de ficheros (S28) pregunta por la terminal, o no pregunta con CAJA_AMIGA_PROTEGER=no.
    if preguntador::proteger() {
        dos.fs.poner_preguntador(alloc::boxed::Box::new(preguntador::PorTerminal));
    } else {
        dos.fs.poner_preguntador(alloc::boxed::Box::new(preguntador::Nadie));
    }
    let mut cd = CajaDos { ex, consola, sistema: false };
    let mut dichos = Vec::new();
    for (nombre, raiz) in [("Linux", archivos::RAIZ_LINUX), ("Caja", archivos::RAIZ_CAJA), ("SYS", archivos::RAIZ_SYS)] {
        match dos.montar(&mut cd, nombre, raiz, false) {
            Ok(()) => dichos.push(format!("{}:", nombre)),
            Err(e) => dichos.push(format!("{}: no se monta (error {})", nombre, e)),
        }
    }
    // El disco de RAM: el volumen "Ram Disk" y su asignación RAM:, como en el Amiga.
    if archivos::cajon_ram().is_some() && dos.montar(&mut cd, "Ram Disk", archivos::RAIZ_RAM, false).is_ok() {
        match dos.asignar(&mut cd, "RAM", "Ram Disk:") {
            Ok(()) => dichos.push(String::from("Ram Disk: (RAM:)")),
            Err(e) => dichos.push(format!("RAM: no se asigna (error {})", e)),
        }
    }
    dos.poner_arranque("Linux");
    (dos, format!("{} sobre los ficheros de Linux (Caja: y SYS: en {})", dichos.join(", "), cajon))
}

/// aviso-cajas: lo soltado por un aviso de memoria baja, si lo hay, al registro y a `sesiones`.
fn informar_soltado(c: &mut Caja) {
    if let Some(s) = c.ex.tomar_soltado() {
        aviso::informar(s, c.ex.mem.ram());
    }
}

/// aviso-cajas: entre un programa y otro (sin tarea en marcha), el aviso de memoria baja que haya llegado: sin
/// manejadores que llamar (los de un programa que se fue ya no están), se devuelve lo crecido que esté libre.
#[unsafe(no_mangle)]
pub extern "C" fn caja_atender_memoria() {
    let Some(c) = caja() else { return };
    if aviso::tomar_pedido() {
        c.ex.pedir_soltar();
    }
    c.ex.soltar_sin_tarea();
    informar_soltado(c);
    recoger_avisos(c);
}

#[cfg(feature = "dashos")]
/// Que el servicio niegue escribir en `SYS:` aunque la caja se lo pida (por debajo de la guardia, como lo haría un
/// programa que se hubiera hecho con la caja): crear, en la raíz 1 (la del disco, de leer). Lo que dice.
fn comprobar_servicio(fs: &mut Fs) -> String {
    use caja_dos::SistemaArchivos;
    match fs.crear(RAIZ_SYS, "caja-prueba-de-escritura", false) {
        Err(e) => format!("el servicio niega escribir en SYS: aunque la caja lo pida ({:?}): bien", e),
        Ok((a, _)) => {
            let _ = fs.cerrar(a);
            let _ = fs.borrar(RAIZ_SYS, "caja-prueba-de-escritura");
            String::from("MAL: el servicio deja escribir en SYS:")
        }
    }
}

/// La pila del sistema (la de las excepciones, las interrupciones y los ganchos de cambio de tarea), en ExecBase:
/// `SysStkLower` y `SysStkUpper`. Antes de `caja_poner_trampa`, que hace la foto de ExecBase.
#[unsafe(no_mangle)]
pub extern "C" fn caja_poner_pila_sistema(bajo: u32, alto: u32) {
    let Some(c) = caja() else { return };
    let b = c.ex.base();
    let _ = c.ex.mem.escribir32(b + caja_exec::estructuras::execbase::SYSSTKLOWER, bajo);
    let _ = c.ex.mem.escribir32(b + caja_exec::estructuras::execbase::SYSSTKUPPER, alto);
}

/// El `tc_TrapCode` por defecto: en `ExecBase->TaskTrapCode` y en cada proceso nuevo de la caja.
#[unsafe(no_mangle)]
pub extern "C" fn caja_poner_trampa(defecto: u32) {
    let Some(c) = caja() else { return };
    c.trampa = defecto;
    let b = c.ex.base();
    let _ = c.ex.mem.escribir32(b + caja_exec::estructuras::execbase::TASKTRAPCODE, defecto);
    // S28: es parte de la foto de ExecBase; si no, la defensa lo "deshará" tras cada programa.
    c.foto = Some(Foto::hacer(&c.ex));
}

/// El arranque de la caja de Linux (`S:Caja-Startup`, como la Startup-Sequence), alrededor de su programa: con `si`,
/// lo que se reserve es del sistema (se queda al acabar, como lo que deja la Startup-Sequence: los tipos de
/// `AddDatatypes`...) y la defensa no deshace nada; sin él, la defensa saca otra foto: lo que dejó el arranque es como
/// el sistema empieza para el programa.
#[unsafe(no_mangle)]
pub extern "C" fn caja_arranque(si: i32) {
    let Some(c) = caja() else { return };
    c.arranque = si != 0;
    if si == 0 {
        c.foto = Some(Foto::hacer(&c.ex));
    }
}

/// Dónde están los programas de AmigaOS que el usuario pone en el disco para probarlos (una ruta por línea; ver
/// `tools/disco_archivos.py`, `DASHOS_PROGRAMAS_AMIGA`). DashOS no trae ninguno.
const PREFS_PROGRAMAS: &[u8] = b"SYS:Prefs/programas-amiga";

/// El programa `i` de `SYS:Prefs/programas-amiga`: copia su ruta en `nombre` (hasta `max` bytes, con su 0), y
/// deja en `datos` y `largo` el fichero entero (vivo hasta la siguiente llamada). 0 si no hay tantos o no se lee.
#[unsafe(no_mangle)]
pub extern "C" fn caja_programa_de_disco(i: u32, nombre: *mut u8, max: u32, datos: *mut *const u8, largo: *mut u32) -> i32 {
    let Some(c) = caja() else { return 0 };
    let mut cd = CajaDos { ex: &mut c.ex, consola: &mut c.consola, sistema: false };
    let Ok(lista) = c.dos.leer_fichero(&mut cd, PREFS_PROGRAMAS, 64 * 1024) else { return 0 };
    let Some(ruta) = lista
        .split(|&b| b == b'\n')
        .map(|l| l.strip_suffix(b"\r").unwrap_or(l))
        .filter(|l| !l.is_empty())
        .nth(i as usize)
    else {
        return 0;
    };
    let ruta = ruta.to_vec();
    let Ok(v) = c.dos.leer_fichero(&mut cd, &ruta, 16 << 20) else { return 0 };
    c.programa = v;
    releer_traza(c);
    if nombre.is_null() || datos.is_null() || largo.is_null() || max == 0 {
        return 0;
    }
    let n = ruta.len().min(max as usize - 1);
    // SEGURIDAD: caja.c da `nombre` con `max` bytes y dos punteros válidos; `programa` sigue vivo hasta la siguiente.
    unsafe {
        core::ptr::copy_nonoverlapping(ruta.as_ptr(), nombre, n);
        *nombre.add(n) = 0;
        *datos = c.programa.as_ptr();
        *largo = c.programa.len() as u32;
    }
    1
}

/// Un fichero entero por su ruta de dos (`C:AddDataTypes`): lo deja en `datos` y `largo` (vivo hasta la siguiente
/// llamada a esta o a `caja_programa_de_disco`). 0 si no está o no se lee.
#[unsafe(no_mangle)]
pub extern "C" fn caja_fichero_de_dos(ruta: *const u8, datos: *mut *const u8, largo: *mut u32) -> i32 {
    let Some(c) = caja() else { return 0 };
    if ruta.is_null() || datos.is_null() || largo.is_null() {
        return 0;
    }
    // SEGURIDAD: caja.c da una cadena C acabada en 0.
    let ruta = unsafe { core::ffi::CStr::from_ptr(ruta as *const core::ffi::c_char) }.to_bytes().to_vec();
    let mut cd = CajaDos { ex: &mut c.ex, consola: &mut c.consola, sistema: false };
    let Ok(v) = c.dos.leer_fichero(&mut cd, &ruta, 16 << 20) else { return 0 };
    c.programa = v;
    // SEGURIDAD: dos punteros válidos de caja.c; `programa` sigue vivo hasta la siguiente.
    unsafe {
        *datos = c.programa.as_ptr();
        *largo = c.programa.len() as u32;
    }
    1
}

/// La memoria que reservó el programa `t` y no soltó pasa al sistema (antes de `caja_tarea_fin`, que la soltaría):
/// para un programa que deja cosas a una biblioteca, como `AddDataTypes` a datatypes. No su estructura, su pila ni su
/// CLI. Devuelve cuántos bloques pasaron.
#[unsafe(no_mangle)]
pub extern "C" fn caja_memoria_al_sistema(t: u32) -> u32 {
    let Some(c) = caja() else { return 0 };
    let pila = c.ex.mem.leer32(t + task::TC_SPLOWER).unwrap_or(0);
    let cli = c.ex.mem.leer32(t + caja_dos::estructuras::process::PR_CLI).unwrap_or(0) << 2;
    let mut n = 0;
    for (d, _) in c.ex.bloques_de(t) {
        if d != t && d != pila && d != cli && c.ex.cambiar_dueno(d, 0) {
            n += 1;
        }
    }
    n
}

/// Un tope más bajo para la memoria del 68k, en MB, para una prueba (0: el del ajuste). Dice cómo está la memoria.
#[unsafe(no_mangle)]
pub extern "C" fn caja_tope_de_prueba(mb: u32) {
    if let Some(c) = caja() {
        c.ex.mem.poner_tope_de_prueba(mb << 20);
        let (t, l) = c.ex.mem.tope_y_largo();
        di(&format!("memoria del 68k: {} MB, tope {} MB ({} veces crecida)", l >> 20, t >> 20, c.ex.mem.crecidas));
    }
}

/// Los procesos que se creen desde ahora, sin consola (`si` distinto de 0) o con ella.
#[unsafe(no_mangle)]
pub extern "C" fn caja_sin_consola(si: i32) {
    if let Some(c) = caja() {
        c.sin_consola = si != 0;
    }
}

/// Cuántas llamadas anidadas hizo la tarea en marcha, cuántas no se pudieron hacer y cuántas excepciones de tarea
/// (`tc_ExceptCode`) se le entregaron.
///
/// # Safety
/// Los tres punteros tienen que poder escribirse.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn caja_cuentas_anidadas(hechas: *mut u32, no: *mut u32, excepciones: *mut u32) {
    let Some(c) = caja() else { return };
    // SEGURIDAD: lo garantiza quien llama (caja.c, con variables suyas).
    unsafe {
        *hechas = c.anidadas;
        *no = c.anidadas_no;
        *excepciones = c.excepciones;
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn caja_dosbase() -> u32 {
    caja().map_or(0, |c| c.dos_base)
}

// --- Memoria para el cargador hunk ---

/// `AllocMem` para el cargador (`hunk.c`): `atributos` son los de su cabecera (bit 30 chip, bit 31 fast) o MEMF_.
#[unsafe(no_mangle)]
pub extern "C" fn caja_alloc_mem(bytes: u32, atributos: u32) -> u32 {
    let Some(c) = caja() else { return 0 };
    let mut req = memf::PUBLIC;
    if atributos & (1 << 30) != 0 {
        req |= memf::CHIP;
    } else if atributos & (1 << 31) != 0 {
        req |= memf::FAST;
    } else {
        req |= atributos & (memf::CHIP | memf::FAST);
    }
    let d = c.ex.alloc_mem(bytes, req).unwrap_or(0);
    let _ = c.ex.tomar_avisos();
    d
}

#[unsafe(no_mangle)]
pub extern "C" fn caja_free_mem(dir: u32, bytes: u32) {
    if let Some(c) = caja() {
        let _ = c.ex.free_mem(dir, bytes);
        let _ = c.ex.tomar_avisos();
    }
}

/// Cuántos bloques de memoria tiene `dueno` (0, el sistema).
#[unsafe(no_mangle)]
pub extern "C" fn caja_bloques(dueno: u32) -> u32 {
    caja().map_or(0, |c| c.ex.bloques_de(dueno).len() as u32)
}

// --- Tareas ---

/// Crea un proceso de AmigaOS (`struct Process`, NT_PROCESS) llamado `nombre`, con una pila de `pila` bytes, que
/// empieza en `pc` y, al volver de su función, salta a `vuelta`; le da la consola como entrada y salida, `args`
/// como argumentos y una CLI (como un programa lanzado desde el Shell, con `seglist` como `cli_Module`), y le pasa
/// el testigo. Devuelve la tarea y deja en `*sp` su pila para A7; 0 si no pudo.
///
/// # Safety
/// `nombre` tiene que apuntar a `largo` bytes y `sp` a un `u32` donde escribir.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn caja_tarea_nueva(
    nombre: *const u8,
    largo: usize,
    pila: u32,
    pc: u32,
    vuelta: u32,
    args: u32,
    seglist: u32,
    sp: *mut u32,
) -> u32 {
    let Some(c) = caja() else { return 0 };
    // SEGURIDAD: lo garantiza quien llama (caja.c, con una cadena suya).
    let nombre = unsafe { core::slice::from_raw_parts(nombre, largo) };
    c.avisos = 0;
    c.avisos_dichos = 0;
    c.negados = 0;
    c.negados_dichos = 0;
    // S28: lo que pregunte la guardia de ficheros va por este programa (se recuerda por programa).
    c.dos.fs.programa(core::str::from_utf8(nombre).unwrap_or("?"));
    preguntador::reiniciar_cuenta();
    c.anidadas = 0;
    c.anidadas_no = 0;
    c.excepciones = 0;
    match crear_proceso(c, nombre, pila, pc, vuelta, args, seglist) {
        Ok((t, s)) => {
            c.principal = t;
            c.inicio_turno = plataforma::ahora_us();
            // SEGURIDAD: lo garantiza quien llama.
            unsafe { *sp = s };
            t
        }
        Err(f) => {
            di(&format!("no se pudo crear la tarea: {:?}", f));
            0
        }
    }
}

/// La caja de Linux: el fichero de Linux del programa que va a lanzar (`ruta`, tal como se dio: absoluto o desde el
/// directorio actual), para su `PROGDIR:` (en Linux, el nombre de la tarea es el corto).
///
/// # Safety
/// `ruta` tiene que apuntar a `largo` bytes.
#[cfg(not(feature = "dashos"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn caja_programa_cajon(ruta: *const u8, largo: usize) {
    let Some(c) = caja() else { return };
    // SEGURIDAD: lo garantiza quien llama (caja_linux.c, con argv).
    let ruta = unsafe { core::slice::from_raw_parts(ruta, largo) };
    let Ok(ruta) = core::str::from_utf8(ruta) else { return };
    let cajon = match ruta.rfind('/') {
        Some(0) => "/",
        Some(i) => &ruta[..i],
        None => ".",
    };
    c.cajon_programa = if let Some(abs) = cajon.strip_prefix('/') {
        Some(format!("Linux:{}", abs).into_bytes())
    } else {
        archivos::cajon_actual().map(|cwd| {
            let rel = cajon.trim_start_matches("./");
            if rel == "." || rel.is_empty() { cwd.into_bytes() } else { format!("{}/{}", cwd, rel).into_bytes() }
        })
    };
}

/// La CLI de un proceso (`struct CommandLineInterface`) y sus tres BSTR, en un solo bloque: la CLI, el nombre del
/// programa (`cli_CommandName`), el directorio (`cli_SetName`) y el indicador (`cli_Prompt`).
const CLI_NOMBRE: u32 = 64;
const CLI_DIR: u32 = CLI_NOMBRE + 256;
const CLI_INDICADOR: u32 = CLI_DIR + 256;
const CLI_TAMANO: u32 = CLI_INDICADOR + 64;

fn crear_proceso(
    c: &mut Caja,
    nombre: &[u8],
    pila: u32,
    pc: u32,
    vuelta: u32,
    args: u32,
    seglist: u32,
) -> Result<(u32, u32), caja_exec::Fallo> {
    use caja_dos::estructuras::process as pr;
    let ex = &mut c.ex;
    let largo_t = pr::TAMANO + nombre.len() as u32 + 1;
    let t = ex.alloc_mem(largo_t, memf::PUBLIC | memf::CLEAR)?;
    let pila = (pila.max(4096) + 3) & !3;
    let p = ex.alloc_mem(pila, memf::CLEAR)?;
    if t == 0 || p == 0 {
        return Err(caja_exec::Fallo::SinSitio);
    }
    let n = t + pr::TAMANO;
    ex.mem.leer_mut(n, nombre.len() as u32)?.copy_from_slice(nombre);
    ex.mem.escribir8(n + nombre.len() as u32, 0)?;
    ex.mem.escribir8(t + node::LN_TYPE, nt::PROCESS)?;
    ex.mem.escribir32(t + node::LN_NAME, n)?;
    ex.mem.escribir32(t + task::TC_SPLOWER, p)?;
    ex.mem.escribir32(t + task::TC_SPUPPER, p + pila)?;
    ex.mem.escribir32(t + task::TC_SPREG, p + pila)?;
    ex.new_list(t + task::TC_MEMENTRY, nt::MEMORY)?;
    // pr_MsgPort: el puerto del proceso, con la señal de dos (8).
    let mp = t + pr::PR_MSGPORT;
    ex.mem.escribir8(mp + node::LN_TYPE, nt::MSGPORT)?;
    ex.mem.escribir8(mp + msgport::MP_FLAGS, msgport::PA_SIGNAL)?;
    ex.mem.escribir8(mp + msgport::MP_SIGBIT, 8)?;
    ex.mem.escribir32(mp + msgport::MP_SIGTASK, t)?;
    ex.new_list(mp + msgport::MP_MSGLIST, nt::MESSAGE)?;
    ex.mem.escribir32(t + pr::PR_STACKSIZE, pila)?;
    ex.mem.escribir32(t + task::TC_TRAPCODE, c.trampa)?;
    ex.mem.escribir32(t + pr::PR_ARGUMENTS, args)?;
    ex.add_task(t, pc, vuelta)?;
    // Son suyas: si la tarea muere, exec las suelta.
    ex.cambiar_dueno(t, t);
    ex.cambiar_dueno(p, t);
    // La tarea del programa no es de nadie y se pone en marcha ya (las del sistema que estén listas correrán cuando
    // ella espere o ceda).
    ex.poner_creadora(t, 0);
    ex.poner_en_marcha(t)?;
    // La consola, como entrada y salida (lo de un programa lanzado desde el CLI).
    let mut cd = CajaDos { ex: &mut c.ex, consola: &mut c.consola, sistema: false };
    let consola = if c.sin_consola { 0 } else { c.dos.abrir_consola(&mut cd).unwrap_or(0) };
    // El cajón del programa (`pr_HomeDir`, `PROGDIR:`), si viene de disco con su ruta (los del usuario: Tachyon busca
    // ahí sus iconos). El cerrojo es de la tarea: dos lo suelta cuando acaba.
    let mut programa = 0;
    let dado = c.cajon_programa.take();
    let cajon = match &dado {
        Some(v) => Some(v.as_slice()),
        None => nombre
            .iter()
            .rposition(|&b| b == b'/' || b == b':')
            .map(|i| if nombre[i] == b':' { &nombre[..=i] } else { &nombre[..i] }),
    };
    if let Some(cajon) = cajon {
        let mut cd = CajaDos { ex: &mut c.ex, consola: &mut c.consola, sistema: false };
        if let Ok(l) = c.dos.cerrojo_de_ruta(&mut cd, cajon) {
            c.dos.dar_cerrojo(l, t);
            programa = l;
        }
    }
    // En Linux, el programa empieza en el directorio actual de Linux (en DashOS, en la raíz del volumen de arranque).
    #[cfg(not(feature = "dashos"))]
    if let Some(ruta) = archivos::cajon_actual() {
        let mut cd = CajaDos { ex: &mut c.ex, consola: &mut c.consola, sistema: false };
        if let Ok(l) = c.dos.cerrojo_de_ruta(&mut cd, ruta.as_bytes()) {
            c.dos.dar_cerrojo(l, t);
            c.ex.mem.escribir32(t + pr::PR_CURRENTDIR, l)?;
        }
    }
    let ex = &mut c.ex;
    ex.mem.escribir32(t + pr::PR_HOMEDIR, programa)?;
    ex.mem.escribir32(t + pr::PR_CIS, consola)?;
    ex.mem.escribir32(t + pr::PR_COS, consola)?;
    // La CLI: los programas de C (libnix, el runtime de Dash) miran `pr_CLI` para saber que no vienen del Workbench
    // (si no, esperan su mensaje), y `cli_Module` para saber dónde está su código.
    use caja_dos::estructuras::cli;
    let d = ex.alloc_mem(CLI_TAMANO, memf::PUBLIC | memf::CLEAR)?;
    if d != 0 {
        ex.cambiar_dueno(d, t);
        let bstr = |ex: &mut Exec<MemoriaCaja>, en: u32, texto: &[u8]| -> Result<(), caja_exec::Fallo> {
            let n = texto.len().min(255) as u32;
            ex.mem.escribir8(en, n as u8)?;
            ex.mem.leer_mut(en + 1, n)?.copy_from_slice(&texto[..n as usize]);
            Ok(())
        };
        bstr(ex, d + CLI_NOMBRE, nombre)?;
        bstr(ex, d + CLI_DIR, b"SYS:")?;
        bstr(ex, d + CLI_INDICADOR, b"%N> ")?;
        for (campo, v) in [
            (cli::CLI_SETNAME, (d + CLI_DIR) >> 2),
            (cli::CLI_COMMANDNAME, (d + CLI_NOMBRE) >> 2),
            (cli::CLI_FAILLEVEL, 10),
            (cli::CLI_PROMPT, (d + CLI_INDICADOR) >> 2),
            (cli::CLI_STANDARDINPUT, consola),
            (cli::CLI_CURRENTINPUT, consola),
            (cli::CLI_INTERACTIVE, u32::MAX),
            (cli::CLI_CURRENTOUTPUT, consola),
            (cli::CLI_DEFAULTSTACK, pila / 4),
            (cli::CLI_STANDARDOUTPUT, consola),
            (cli::CLI_MODULE, seglist),
        ] {
            ex.mem.escribir32(d + campo, v)?;
        }
        ex.mem.escribir32(t + pr::PR_CLI, d >> 2)?;
    }
    let sp = ex.mem.leer32(t + task::TC_SPREG)?;
    Ok((t, sp))
}

/// Lo que escriba en la consola el programa que va a correr, con `prefijo` al principio de cada línea (vacío: sin
/// prefijo, como hasta ahora).
///
/// # Safety
/// `prefijo` tiene que apuntar a `largo` bytes (o `largo` ser 0).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn caja_consola_prefijo(prefijo: *const u8, largo: usize) {
    let Some(c) = caja() else { return };
    c.consola.prefijo.clear();
    if largo > 0 && !prefijo.is_null() {
        // SEGURIDAD: lo garantiza quien llama (caja.c, con una cadena suya).
        c.consola.prefijo.extend_from_slice(unsafe { core::slice::from_raw_parts(prefijo, largo.min(128)) });
    }
    c.consola.linea_nueva = true;
}

/// La tarea `t` ha acabado (volvió de su función, o el 68k la cortó por una excepción): dos cierra sus ficheros,
/// intuition sus ventanas y exec suelta todo lo suyo. Devuelve cuántos bloques de memoria seguían siendo suyos sin
/// contar su estructura y su pila (lo que el programa no soltó).
#[unsafe(no_mangle)]
pub extern "C" fn caja_tarea_fin(t: u32) -> u32 {
    let Some(c) = caja() else { return 0 };
    let ventanas = c.gr.ventanas().len();
    // Las tareas que creó el programa (o sus tareas) mueren con él, antes que él: su código se va a soltar. Las que
    // creó código de una biblioteca de disco son del sistema y siguen.
    let hijas = c.ex.descendientes(t);
    if !hijas.is_empty() {
        di(&format!("{} tareas del programa siguen vivas al acabar: se quitan", hijas.len()));
    }
    for h in hijas {
        multitarea::quitar_tarea(c, h, true);
    }
    {
        let mut cd = CajaDos { ex: &mut c.ex, consola: &mut c.consola, sistema: false };
        c.dos.acabar_tarea(&mut cd, t);
    }
    c.dormidas.retain(|&(x, _)| x != t);
    procesos::al_acabar(c, t);
    c.gr.tarea_muerta(&mut c.ex, t);
    // Lo suyo que no es del programa: su estructura, su pila y su CLI.
    let pila = c.ex.mem.leer32(t + task::TC_SPLOWER).unwrap_or(0);
    let cli = c.ex.mem.leer32(t + caja_dos::estructuras::process::PR_CLI).unwrap_or(0) << 2;
    let bloques = c.ex.bloques_de(t).iter().filter(|(d, _)| *d != t && *d != pila && *d != cli).count() as u32;
    c.timer.tarea_muerta(t);
    c.disp.tarea_muerta(t);
    c.iconos.tarea_muerta(t);
    c.bsd.tarea_muerta(&mut c.ex, &mut c.red, t);
    c.sonido.tarea_muerta(t);
    let _ = c.cias.tarea_muerta(t);
    c.interrupciones.tarea_muerta(t);
    // M6: el programa acabó: los chips del modo mixto, apagados.
    chips::al_acabar_programa(c);
    c.asl.tarea_muerta(t);
    c.cx.tarea_muerta(&mut c.ex, t);
    let _ = c.ex.matar_tarea(t);
    c.ex.ramlib_cortada();
    c.util.tarea_muerta(&c.ex);
    // Entre un programa y otro no corre ninguna tarea (las del sistema que estén listas esperan al siguiente).
    c.ex.sin_tarea_en_marcha();
    c.principal = 0;
    multitarea::avisar_reloj(c);
    recoger_avisos(c);
    if let Some(r) = c.faltan.resumen_de_la_tarea() {
        di(&r);
    }
    if c.avisos > c.avisos_dichos {
        di(&format!("Enforcer: {} avisos más de esta tarea", c.avisos - c.avisos_dichos));
    }
    if c.negados > c.negados_dichos {
        di(&format!("guardia: {} negativas más de esta tarea", c.negados - c.negados_dichos));
    }
    // S28: lo que dejó cambiado en las tablas de saltos y en ExecBase, a como estaba.
    c.deshecho = Deshecho::default();
    if let Some(foto) = c.foto.take().filter(|_| !c.arranque) {
        let (d, campos) = foto.deshacer(&mut c.ex);
        if d.entradas > 0 {
            di(&format!("defensa: {} entradas de las tablas de saltos cambiadas por el programa: deshechas", d.entradas));
        }
        if d.campos > 0 {
            di(&format!("defensa: ExecBase cambiada por el programa ({}): deshecha", campos.join("; ")));
        }
        c.deshecho = d;
        c.foto = Some(foto);
    }
    if ventanas > c.gr.ventanas().len() {
        di(&format!("{} ventanas sin cerrar: cerradas al acabar", ventanas - c.gr.ventanas().len()));
    }
    let _ = c.ex.tomar_quitadas();
    atender(c);
    bloques
}

/// Lo que se deshizo tras la última tarea (S28): entradas de tablas de saltos y grupos de campos de ExecBase.
///
/// # Safety
/// `entradas` y `campos` tienen que apuntar a un `u32` donde escribir.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn caja_defensa(entradas: *mut u32, campos: *mut u32) {
    let d = caja().map_or(Deshecho::default(), |c| c.deshecho);
    // SEGURIDAD: lo garantiza quien llama (caja.c, con variables suyas).
    unsafe {
        *entradas = d.entradas;
        *campos = d.campos;
    }
}

/// Cuántas negativas de la guardia (S28) ha dado la última tarea.
#[unsafe(no_mangle)]
pub extern "C" fn caja_negados() -> u32 {
    caja().map_or(0, |c| c.negados)
}

/// S28: cuántas veces ha preguntado la guardia de ficheros por la última tarea, y en `como` cómo se decidió la
/// última (`preguntas_ficheros::RECORDADO`..., o `preguntador::NADA`).
///
/// # Safety
/// `como` tiene que apuntar a un `u32` donde escribir.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn caja_preguntas(como: *mut u32) -> u32 {
    let (n, c) = preguntador::cuenta();
    // SEGURIDAD: lo garantiza quien llama (caja.c, con una variable suya).
    unsafe { *como = c };
    n
}

/// Cuántos avisos del Enforcer ha dado la última tarea.
#[unsafe(no_mangle)]
pub extern "C" fn caja_avisos() -> u32 {
    caja().map_or(0, |c| c.avisos)
}

/// Si el compositor sigue contestando (un `wl_display.sync`): cuántas ventanas tiene abiertas la caja, o -1 si no
/// contesta.
#[unsafe(no_mangle)]
pub extern "C" fn caja_compositor_sigue() -> i32 {
    let Some(c) = caja() else { return -1 };
    let bien = c.gr.comp.sincronizar(3_000_000);
    decir_compositor(c);
    if bien { c.gr.comp.abiertas() as i32 } else { -1 }
}

// --- Las llamadas nativas ---

enum Fin {
    Seguir,
    Ceder,
    Bloquear,
    Terminar,
    Dormir(u32),
    Rechazada,
    /// Exec pide ejecutar código 68k antes de acabar (una función parcheada, el `Open` de una biblioteca 68k...):
    /// la caja lo ejecuta anidado y sigue con `tras`.
    /// `modo`: el de `caja_ejecutar_68k` (0, el de quien llama; 2, supervisor hasta un RTE).
    Ejecutar { dir: u32, regs: Registros, tras: caja_exec::Continuacion, modo: i32 },
}

/// Lo que devuelve `caja_llamada` a caja.c.
const C_SEGUIR: i32 = 0;
const C_RECHAZADA: i32 = 1;
const C_ACABAR: i32 = 2;

/// Lo que devuelve `caja_ejecutar_68k` (caja.h).
const ANIDADA_ACABADO: i32 = 1;
const ANIDADA_TOPE: i32 = 2;

/// Una función nativa que no es de exec: de dos, de graphics, de intuition o de utility.
fn ajena(c: &mut Caja, n: u16, r: &mut Registros) -> Fin {
    if c.util.es_mia(n) {
        return de_accion(c.util.llamar(&mut c.ex, n, r));
    }
    if (N_MATES..N_MATES + mates::FUNCIONES.len() as u16).contains(&n) {
        r.d[0] = mates::llamar((n - N_MATES) as usize, r).unwrap_or(0);
        return Fin::Seguir;
    }
    if (N_FFP..N_FFP + ffp::FUNCIONES.len() as u16).contains(&n) {
        r.d[0] = ffp::llamar((n - N_FFP) as usize, r.d[0], r.d[1]);
        return Fin::Seguir;
    }
    if n == N_RAMLIB_CARGAR {
        r.d[0] = ramlib::cargar(c, r.a[1], r.d[1]);
        return Fin::Seguir;
    }
    if n == N_RAMLIB_SOLTAR {
        ramlib::soltar(c, r.d[1]);
        return Fin::Seguir;
    }
    if c.asl.es_mio(n) {
        let (an, al) = caja_intuition::Compositor::tamano_escritorio(&c.gr.comp);
        let mut en = asl::EntornoAsl {
            ex: &mut c.ex,
            gr: &mut c.gr,
            dos: &mut c.dos,
            consola: &mut c.consola,
            modo: (caja_intuition::cgx::MODO_CAJA, an as u32, al as u32),
        };
        let res = c.asl.llamar(&mut en, n, r);
        c.sucio = true;
        return match res {
            Ok(a) => de_accion(a),
            Err(_) => {
                r.d[0] = 0;
                Fin::Seguir
            }
        };
    }
    if c.cx.es_mio(n) {
        return match c.cx.llamar(&mut c.ex, n, r) {
            Ok(a) => de_accion(a),
            Err(_) => {
                r.d[0] = 0;
                Fin::Seguir
            }
        };
    }
    if c.cias.es_mio(n) {
        match c.cias.llamar(&mut c.ex, n, r) {
            Ok(d) => chips::tras_cia(c, d),
            Err(_) => c.disp_faltan.push("cia.resource"),
        }
        multitarea::avisar_reloj(c);
        return Fin::Seguir;
    }
    if c.sonido.es_mio(n) {
        let a = c.sonido.llamar(&mut c.ex, n, r);
        multitarea::avisar_reloj(c);
        return de_accion(a);
    }
    if c.bsd.es_mio(n) {
        let a = c.bsd.llamar(&mut c.ex, &mut c.red, n, r, plataforma::ahora_us());
        return de_accion(a);
    }
    if c.iconos.es_mio(n) {
        let mut en = iconos::EntornoCaja { dos: &mut c.dos, consola: &mut c.consola, gr: &mut c.gr };
        let a = c.iconos.llamar(&mut c.ex, n, r, &mut en);
        c.sucio = true;
        return de_accion(a);
    }
    if c.disp.es_mio(n) {
        if c.disp.es_raw_key_convert(n) {
            // RawKeyConvert = MapRawKey de keymap, con los mismos registros: su número, de la tabla de keymap.
            let teclas = c.gr.capas_bases().1;
            if let Ok(m) = c.ex.mem.leer16(teclas.wrapping_sub(42) + 2) {
                if m != n {
                    return ajena(c, m, r);
                }
            }
            r.d[0] = u32::MAX;
            return Fin::Seguir;
        }
        return match c.disp.llamar(&mut c.ex, n, r) {
            Ok(a) => de_accion(a),
            Err(_) => {
                c.disp_faltan.push(if n < N_ENTRADA { "console.device" } else { "input.device" });
                Fin::Seguir
            }
        };
    }
    if c.timer.es_mio(n) {
        let reloj = reloj();
        return de_accion(c.timer.llamar(&mut c.ex, n, r, reloj));
    }
    // RunCommand, SystemTagList y Execute ejecutan 68k en anidado: los hace la caja (`ordenes.rs`).
    if c.ex.ajena(n).map(|(l, _)| l) == Some(c.dos_base) {
        match n.wrapping_sub(N_DOS) {
            caja_dos::lvo::RUN_COMMAND => return ordenes::run_command(c, r),
            caja_dos::lvo::SYSTEM_TAG_LIST => return ordenes::system(c, r, false),
            caja_dos::lvo::EXECUTE => return ordenes::system(c, r, true),
            _ => {}
        }
    }
    if (N_DOS + caja_dos::lvo::PRIMERA..=N_DOS + caja_dos::lvo::ULTIMA).contains(&n)
        && c.ex.ajena(n).map(|(l, _)| l) == Some(c.dos_base)
    {
        // Los procesos nuevos los monta la caja (necesitan exec): `procesos.rs`.
        if n == N_DOS + caja_dos::lvo::CREATE_NEW_PROC || n == N_DOS + caja_dos::lvo::CREATE_PROC {
            let (v, ceder) = if n == N_DOS + caja_dos::lvo::CREATE_NEW_PROC {
                procesos::create_new_proc(c, r.d[1])
            } else {
                procesos::create_proc(c, r)
            };
            r.d[0] = v;
            return if ceder { Fin::Ceder } else { Fin::Seguir };
        }
        let mut rd = caja_dos::Registros { d: r.d, a: r.a };
        let mut cd = CajaDos { ex: &mut c.ex, consola: &mut c.consola, sistema: false };
        let antes = rd.d;
        let a = c.dos.llamar(&mut cd, n - N_DOS, &mut rd);
        if TRAZA_DOS.load(core::sync::atomic::Ordering::Relaxed) {
            di(&format!(
                "dos {}(${:x}, ${:x}, ${:x}, ${:x}) = ${:x}{}",
                caja_dos::lvo::nombre(n - N_DOS),
                antes[1],
                antes[2],
                antes[3],
                antes[4],
                rd.d[0],
                nombre_en_d1(c, n - N_DOS, antes[1])
            ));
        }
        (r.d, r.a) = (rd.d, rd.a);
        return match a {
            caja_dos::Accion::Seguir => Fin::Seguir,
            caja_dos::Accion::Dormir { tics } => Fin::Dormir(tics),
            caja_dos::Accion::Ajena => Fin::Rechazada,
        };
    }
    if n == c.n_waittof && n != 0 {
        return Fin::Dormir(1);
    }
    match c.gr.llamar(&mut c.ex, n, r) {
        Accion::Ajena => Fin::Rechazada,
        a => {
            c.sucio = true;
            de_accion(a)
        }
    }
}

fn de_accion(a: Accion) -> Fin {
    match a {
        Accion::Seguir | Accion::Ajena | Accion::Llamar { .. } => Fin::Seguir,
        Accion::Ceder => Fin::Ceder,
        Accion::Bloquear => Fin::Bloquear,
        Accion::Terminar => Fin::Terminar,
    }
}

/// Sigue lo que pide exec (`a`) para la función nativa `n` con los registros `r`: las llamadas nativas que pida por
/// el camino se hacen aquí; si pide ejecutar 68k, `Fin::Ejecutar` (lo hace `caja_llamada`, sin referencias vivas).
fn avanzar(c: &mut Caja, n: u16, r: &mut Registros, mut a: Accion) -> Fin {
    for _ in 0..16 {
        match a {
            Accion::Llamar { destino: Destino::Nativa(m), regs, tras } => {
                let mut rr = regs;
                let _ =
                    if m <= lvo::ULTIMO_DE_EXEC { de_accion(c.ex.llamar(m, &mut rr)) } else { ajena(c, m, &mut rr) };
                a = c.ex.continuar(tras, &rr, r);
            }
            Accion::Llamar { destino: Destino::Codigo68k(dir), regs, tras } => {
                let mut regs = regs;
                if regs.a[7] == 0 {
                    regs.a[7] = r.a[7];
                }
                return Fin::Ejecutar { dir, regs, tras, modo: MODO_DE_QUIEN_LLAMA };
            }
            Accion::Llamar { destino: Destino::Supervisor(dir), regs, tras } => {
                return Fin::Ejecutar { dir, regs, tras, modo: MODO_SUPERVISOR };
            }
            Accion::Ajena => return ajena(c, n, r),
            _ => break,
        }
    }
    de_accion(a)
}

/// Ejecuta código 68k desde una función nativa (caja.c, `caja_ejecutar_68k`): desde `dir` con `regs`, hasta su RTS.
/// Con `usuario`, en el modo de usuario y su pila (las excepciones de tarea); si no, en el modo y la pila de quien
/// llama. Devuelve los registros al volver, o el código de `caja_ejecutar_68k`.
///
/// Quien la llama no puede tener viva ninguna referencia de `caja()`: el 68k de dentro llama a funciones nativas, que
/// toman la suya. Después, otra con `caja()`.
fn ejecutar_68k(dir: u32, regs: &Registros, usuario: bool) -> Result<Registros, i32> {
    ejecutar_68k_en(dir, regs, if usuario { MODO_USUARIO } else { MODO_DE_QUIEN_LLAMA })
}

/// Los modos de `caja_ejecutar_68k` (caja.c).
const MODO_DE_QUIEN_LLAMA: i32 = 0;
const MODO_USUARIO: i32 = 1;
/// En modo supervisor, con su pila, hasta un RTE (`Supervisor` de exec).
const MODO_SUPERVISOR: i32 = 2;
/// En modo supervisor, con su pila y las interrupciones cerradas, hasta un RTS (`tc_Switch` y `tc_Launch`).
const MODO_GANCHO: i32 = 3;

/// Como `ejecutar_68k`, en el modo `modo`.
fn ejecutar_68k_en(dir: u32, regs: &Registros, modo: i32) -> Result<Registros, i32> {
    let mut v = [0u32; 16];
    v[..8].copy_from_slice(&regs.d);
    v[8..].copy_from_slice(&regs.a);
    // SEGURIDAD: `v` son 16 u32 nuestros; caja.c los lee y los escribe y no los guarda. Lo de `caja()`, arriba.
    let e = unsafe { caja_ejecutar_68k(dir, v.as_mut_ptr(), modo) };
    if e != 0 {
        return Err(e);
    }
    let mut r = Registros::default();
    r.d.copy_from_slice(&v[..8]);
    r.a.copy_from_slice(&v[8..]);
    Ok(r)
}

/// Entrega a la tarea en marcha sus excepciones (`SetExcept`): si ha recibido alguna de sus señales de excepción,
/// ejecuta su `tc_ExceptCode` (anidado, en modo de usuario, con D0 = las señales, A1 = `tc_ExceptData` y A6 =
/// ExecBase) y vuelve a habilitar las que devuelva en D0. `a7` es la pila de quien hizo la llamada nativa (en modo de
/// usuario, la de la tarea; desde la interrupción de la caja, caja.c toma la de usuario). `false` si el programa
/// acabó dentro.
fn entregar_excepciones(a7: u32) -> bool {
    for _ in 0..4 {
        let Some(c) = caja() else { return true };
        if c.en_gancho {
            return true;
        }
        let t = c.ex.tarea_actual();
        let (senales, codigo, datos) = match c.ex.tomar_excepcion() {
            Ok(Some(x)) => x,
            _ => return true,
        };
        let mut r = Registros::default();
        r.d[0] = senales;
        r.a[1] = datos;
        r.a[6] = c.ex.base();
        r.a[7] = a7;
        c.excepciones += 1;
        // (Sin referencias de `caja()` a partir de aquí: ver `ejecutar_68k`.)
        let res = ejecutar_68k(codigo, &r, true);
        let Some(c) = caja() else { return true };
        match res {
            Ok(rr) => {
                c.anidadas += 1;
                let _ = c.ex.acabar_excepcion(t, rr.d[0]);
            }
            Err(ANIDADA_ACABADO) => return false,
            Err(e) => {
                c.anidadas_no += 1;
                di(&format!("tc_ExceptCode en ${:x}: no se pudo ejecutar ({}); las señales vuelven", codigo, e));
                let _ = c.ex.acabar_excepcion(t, senales);
                return true;
            }
        }
    }
    true
}

/// Junta los avisos de las tres bibliotecas y escribe los primeros de la tarea.
fn recoger_avisos(c: &mut Caja) {
    let mut textos: Vec<String> = Vec::new();
    // Lo no hecho va además al registro de lo que falta (`faltan.rs`), con su biblioteca.
    let mut faltan: Vec<(&'static str, &'static str)> = Vec::new();
    for a in c.ex.tomar_avisos() {
        if matches!(a.fallo, caja_exec::Fallo::NoImplementada { .. }) {
            faltan.push(("exec.library", a.funcion));
        }
        textos.push(format!("{} (exec): {:?}", a.funcion, a.fallo));
    }
    for a in c.dos.tomar_avisos() {
        if matches!(a.fallo, caja_dos::Fallo::NoImplementada { .. }) {
            faltan.push(("dos.library", a.funcion));
        }
        textos.push(format!("{} (dos): {:?}", a.funcion, a.fallo));
    }
    for a in c.gr.tomar_avisos() {
        if matches!(a.fallo, caja_intuition::Fallo::NoImplementada { .. }) {
            let b = if caja_intuition::lvo::graphics(a.funcion).is_some() {
                "graphics.library"
            } else if caja_intuition::lvo::intuition(a.funcion).is_some() {
                "intuition.library"
            } else if caja_intuition::LAYERS.contains(&a.funcion) {
                "layers.library"
            } else if caja_intuition::KEYMAP.contains(&a.funcion) {
                "keymap.library"
            } else if caja_intuition::cgx::FUNCIONES.contains(&a.funcion) {
                "cybergraphics.library"
            } else if caja_intuition::p96::FUNCIONES.contains(&a.funcion) {
                "Picasso96API.library"
            } else {
                "gadtools.library"
            };
            faltan.push((b, a.funcion));
        }
        textos.push(format!("{} (graphics/intuition): {:?}", a.funcion, a.fallo));
    }
    for a in c.util.tomar_avisos() {
        if matches!(a.fallo, caja_exec::Fallo::NoImplementada { .. }) {
            faltan.push(("utility.library", a.funcion));
        }
        textos.push(format!("{} (utility): {:?}", a.funcion, a.fallo));
    }
    for f in core::mem::take(&mut c.asl.faltan) {
        faltan.push(("asl.library", f));
    }
    for f in core::mem::take(&mut c.cx.faltan) {
        faltan.push(("commodities.library", f));
    }
    for b in core::mem::take(&mut c.disp_faltan) {
        faltan.push((b, if b == "console.device" { "OpenDevice de una consola (CON:)" } else { "?" }));
    }
    for a in c.sonido.tomar_avisos() {
        if matches!(a.fallo, caja_exec::Fallo::NoImplementada { .. }) {
            faltan.push(("ahi.device/audio.device", a.funcion));
        }
        textos.push(format!("{} (sonido): {:?}", a.funcion, a.fallo));
    }
    for a in c.bsd.tomar_avisos() {
        if matches!(a.fallo, caja_exec::Fallo::NoImplementada { .. }) {
            faltan.push(("bsdsocket.library", a.funcion));
        }
        textos.push(format!("{} (bsdsocket): {:?}", a.funcion, a.fallo));
    }
    for l in c.bsd.tomar_registro() {
        di(&format!("syslog: {}", l));
    }
    for a in c.iconos.tomar_avisos() {
        if matches!(a.fallo, caja_exec::Fallo::NoImplementada { .. }) {
            faltan.push(("icon.library/workbench.library", a.funcion));
        }
        textos.push(format!("{} (icon/workbench): {:?}", a.funcion, a.fallo));
    }
    for a in c.timer.tomar_avisos() {
        if matches!(a.fallo, caja_exec::Fallo::NoImplementada { .. }) {
            faltan.push(("timer.device", a.funcion));
        }
        textos.push(format!("{} (timer.device): {:?}", a.funcion, a.fallo));
    }
    if !faltan.is_empty() {
        let q = faltan::quien(c, c.pc_llamada);
        for (b, f) in faltan {
            if let Some(t) = c.faltan.apuntar(b, f, &q) {
                di(&t);
            }
        }
    }
    for t in textos {
        c.avisos += 1;
        if c.avisos_dichos < AVISOS_A_LA_VISTA {
            c.avisos_dichos += 1;
            di(&format!("Enforcer: {}", t));
        }
    }
    for n in c.dos.fs.tomar_negados() {
        c.negados += 1;
        if c.negados_dichos < NEGADOS_A_LA_VISTA {
            c.negados_dichos += 1;
            di(&format!("guardia: {} \"{}\" ({}): negado", n.orden, n.nombre, n.motivo));
        }
        // S6, S36: y al registro común, en llano.
        preguntador::apuntar(&format!("niega {} \"{}\"", n.orden, n.nombre), n.motivo);
    }
    // Código cambiado (CacheClearU, SetFunction, MakeFunctions...): el JIT olvida lo traducido, menos lo que se está
    // ejecutando (caja.c).
    if !c.ex.tomar_codigo_cambiado().is_empty() {
        // SEGURIDAD: una función de caja.c sin argumentos; no ejecuta 68k.
        unsafe { caja_jit_olvidar() };
    }
    // SEGURIDAD: igual.
    let raras = unsafe { caja_tomar_pilas_raras() };
    if raras > 0 {
        di(&format!("{} llamadas anidadas volvieron con la pila más abajo de lo debido (la de fuera, intacta)", raras));
    }
}

fn decir_compositor(c: &mut Caja) {
    for d in core::mem::take(&mut c.gr.comp.dichos) {
        di(&d);
    }
}

/// La hora de intuition (segundos y microsegundos desde 1978).
fn poner_hora(c: &mut Caja) {
    let cd = CajaDos { ex: &mut c.ex, consola: &mut c.consola, sistema: false };
    let (s, us) = caja_dos::Caja::hora(&cd);
    c.gr.poner_hora(s.saturating_sub(DE_1970_A_1978) as u32, us);
}

/// El reloj de timer.device: el de DashOS, y la hora desde 1978 (sin reloj de la hora, el 1 de enero de 1978 más lo
/// que lleva encendida, como `CajaDos::hora`).
fn reloj() -> Reloj {
    let monotono_us = plataforma::ahora_us();
    let ns = plataforma::hora_ns();
    let sistema_us = if ns == 0 { monotono_us } else { (ns / 1000).saturating_sub(DE_1970_A_1978 * 1_000_000) };
    Reloj { monotono_us, sistema_us }
}

/// Las esperas de timer.device que ya vencieron vuelven a su puerto (y despiertan a su tarea).
fn revisar_temporizador(c: &mut Caja) {
    if c.timer.pendientes() > 0 {
        let _ = c.timer.vencidos(&mut c.ex, reloj());
    }
    // Y la red (bsdsocket): las tareas que esperan algo que ya llegó, listas (cuesta nada sin esperas).
    if c.bsd.hay_esperas() {
        c.bsd.atender(&mut c.ex, &mut c.red, plataforma::ahora_us());
    }
}

/// Para la traza de dos: el nombre que llevan en D1 las funciones que lo llevan (` "nombre"`), o nada.
fn nombre_en_d1(c: &Caja, funcion: u16, d1: u32) -> String {
    use caja_dos::lvo::*;
    const CON_NOMBRE: &[u16] = &[
        OPEN, DELETE_FILE, RENAME, LOCK, CREATE_DIR, LOAD_SEG, DEVICE_PROC, SET_COMMENT, SET_PROTECTION, EXECUTE,
        SET_FILE_DATE, MAKE_LINK, SYSTEM_TAG_LIST, ASSIGN_LATE, ASSIGN_PATH, GET_DEVICE_PROC, NEW_LOAD_SEG,
        FIND_SEGMENT, MATCH_FIRST, PARSE_PATTERN, PARSE_PATTERN_NO_CASE, SET_VAR, GET_VAR, DELETE_VAR, SET_OWNER,
    ];
    if !CON_NOMBRE.contains(&funcion) || d1 == 0 {
        return String::new();
    }
    let mut t = String::from(" \"");
    for k in 0..80u32 {
        match c.ex.mem.leer8(d1.wrapping_add(k)) {
            Ok(0) | Err(_) => break,
            Ok(b) => t.push(b as char),
        }
    }
    t.push('"');
    t
}

/// Cuándo se atendió al compositor por última vez (`atender`, en µs de `plataforma::ahora_us`).
static ATENDIDO: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// M6c: cada cuánto, como mucho, se atiende al compositor desde una llamada nativa aunque no haya nada dibujado: un
/// cuadro de PAL.
const ATENDER_CADA_US: u64 = 20_000;

/// M6c: si hace un cuadro o más que no se atiende al compositor.
fn toca_atender() -> bool {
    plataforma::ahora_us() >= ATENDIDO.load(core::sync::atomic::Ordering::Relaxed) + ATENDER_CADA_US
}

/// Lo primero al cerrar a la fuerza: Ctrl-C a todas las tareas del programa de `t` (muchos acaban con él). Quitarlas
/// puede tener que esperar (una con un nivel anidado abierto no se puede quitar hasta que lo cierre).
fn avisar_ctrl_c(c: &mut Caja, t: u32) {
    let Some(todas) = tareas_del_programa(c, t) else { return };
    for x in todas {
        let _ = c.ex.senal_ctrl_c(x);
    }
}

/// Las tareas del programa de `t`: la de arriba (la que creó el programa principal de la caja) y todas las que creó
/// ella, las de más abajo primero. `None` si es el programa principal de la caja (ese no se cierra así) o no existe.
fn tareas_del_programa(c: &Caja, t: u32) -> Option<Vec<u32>> {
    if !c.ex.tareas().contains(&t) || c.principal == 0 {
        return None;
    }
    let mut arriba = t;
    for _ in 0..64 {
        let cr = c.ex.creadora(arriba);
        if cr == 0 || cr == c.principal {
            break;
        }
        arriba = cr;
    }
    if arriba == c.principal {
        return None;
    }
    let mut todas = c.ex.descendientes(arriba);
    todas.push(arriba);
    // Y las que lanzaron ellas por una biblioteca de disco (que las deja sin creadora: su memoria es del sistema), si
    // no empiezan en una compartida del sistema: los procesos de Directory Opus, que crea `dopus5.library` (de su
    // `PROGDIR:Libs`), sí; el de datatypes.library, que sirve a todos, no. Sin ellas, al cerrar a la fuerza seguían
    // corriendo con el programa ya soltado, caían y estropeaban la caja entera (lo contó el usuario).
    let compartida = |pc: u32| {
        c.ramlib_segs.iter().any(|(_, rangos, _, comp)| *comp && rangos.iter().any(|&(d, f)| pc >= d && pc < f))
    };
    loop {
        let nuevas: Vec<u32> = c
            .ex
            .tareas()
            .into_iter()
            .filter(|x| !todas.contains(x) && *x != c.principal)
            .filter(|&x| todas.contains(&c.ex.lanzadora(x)))
            .filter(|&x| !c.ex.arranque(x).is_some_and(|(pc, _)| compartida(pc)))
            .collect();
        if nuevas.is_empty() {
            break;
        }
        // Las de más abajo primero (como `descendientes`): delante.
        for x in nuevas {
            todas.insert(0, x);
        }
    }
    Some(todas)
}

/// Los cierres a la fuerza pendientes (`forzar_cierre`).
pub(crate) fn forzar_pendientes(c: &mut Caja) {
    for t in core::mem::take(&mut c.por_forzar) {
        forzar_cierre(c, t);
    }
}

/// Cierra a la fuerza el programa de la tarea `t` (lo contó el usuario: no había cómo cerrar una ventana colgada): su
/// tarea de arriba (la que creó el programa principal de la caja, el servidor de la caja de uso), con todas las que creó
/// ella, se quitan como las de un programa que cae: dos, intuition (sus ventanas y pantallas), los dispositivos y exec
/// sueltan lo suyo. El programa principal de la caja no se cierra así. Si corre una de ellas (o una tiene un nivel
/// anidado abierto), espera: se mira otra vez al atender al compositor y en cada cambio de tarea (`siguiente`).
fn forzar_cierre(c: &mut Caja, t: u32) {
    if !c.ex.tareas().contains(&t) {
        return;
    }
    let Some(todas) = tareas_del_programa(c, t) else {
        di("no se cierra a la fuerza: es el programa de la caja");
        return;
    };
    let arriba = *todas.last().unwrap_or(&t);
    // Una con niveles anidados abiertos no se puede quitar (como al caer): se espera.
    if todas.contains(&c.ex.tarea_actual()) || todas.iter().any(|&x| multitarea::tiene_nivel(x)) {
        c.por_forzar.push(t);
        return;
    }
    let nombre = c.ex.mem.leer32(arriba + node::LN_NAME).ok().and_then(|n| c.ex.leer_cadena(n).ok()).unwrap_or_default();
    di(&format!("\"{}\" no responde a cerrar: se cierra a la fuerza ({} tareas)", nombre, todas.len()));
    for x in todas {
        multitarea::quitar_tarea(c, x, true);
    }
    recoger_avisos(c);
}

/// Atiende al compositor: sus eventos pasan a mensajes IDCMP y lo dibujado se manda; y a timer.device.
fn atender(c: &mut Caja) {
    if c.en_gancho {
        return;
    }
    ATENDIDO.store(plataforma::ahora_us(), core::sync::atomic::Ordering::Relaxed);
    revisar_temporizador(c);
    if c.sonido.activo() {
        let _ = c.sonido.atender(&mut c.ex, &mut c.salida, plataforma::ahora_us(), false);
    }
    poner_hora(c);
    // Con manejadores de input.device, los eventos esperan a la cadena de entrada (`cadena_entrada`).
    let hay = !c.disp.manejadores.is_empty();
    c.gr.retener_entrada(&mut c.ex, hay);
    c.gr.atender(&mut c.ex);
    // Los programas que no se cierran (cerrar dos veces en la barra de DashOS): a la fuerza.
    let forzados = c.gr.tomar_forzados();
    for &t in &forzados {
        avisar_ctrl_c(c, t);
    }
    c.por_forzar.extend(forzados);
    forzar_pendientes(c);
    // Las teclas de las ventanas, por commodities (sus teclas rápidas: la de mostrar de MUI...).
    for (codigo, calif) in c.gr.tomar_sucesos() {
        c.cx.tecla(&mut c.ex, codigo, calif);
    }
    // El tope de la memoria del 68k, del ajuste de las cajas (si cambió en el centro de control, el nuevo).
    let tope = c.gr.comp.tema.ajuste.memoria_de_caja(wayland::aspecto::Caja::Amiga);
    c.ex.mem.poner_tope(tope << 20);
    c.sucio = false;
    decir_compositor(c);
}

/// La tarea espera señales (Wait, WaitPort): mientras, la caja atiende al compositor, que puede mandarle mensajes.
/// `Espera::Lista` cuando vuelve a tener el testigo; `Excepcion` si hay que entregarle una excepción antes (exec la
/// saca de la espera; al volver, la espera se repite); `Plazo` si pasó demasiado tiempo.
enum Espera {
    Lista,
    /// Hay eventos de gadgets BOOPSI que atender (con el puente, fuera de aquí).
    Boopsi,
    Excepcion,
    /// Un gancho de AHI (el jugador de un reproductor, el fin de una vuelta) que ejecutar con la pila de la tarea.
    Sonido,
    Plazo,
}

/// Lo más que se espera sin que llegue nada antes de cortar el programa.
fn espera_maxima() -> u64 {
    // SEGURIDAD: una función de caja.c sin argumentos.
    unsafe { caja_espera_maxima_us() }.max(ESPERA_MAXIMA_US)
}

/// Las pruebas de la caja: cerrar las ventanas como con el botón de la barra, si lo piden.
fn cerrar_si_lo_piden(c: &mut Caja) {
    // SEGURIDAD: una función de caja.c sin argumentos.
    if unsafe { caja_tomar_cerrar() } != 0 {
        for w in c.gr.ventanas() {
            if let Some(s) = c.gr.superficie(w) {
                let _ = c.gr.evento(&mut c.ex, s, caja_intuition::Evento::Cerrar);
            }
        }
    }
}

/// Si alguien de fuera ha pedido Ctrl-C para el programa (y lo apaga).
fn ctrl_c_de_fuera() -> bool {
    // SEGURIDAD: una función de caja.c sin argumentos.
    unsafe { caja_tomar_ctrl_c() != 0 }
}

/// A quién va Ctrl-C de fuera: a la tarea del programa, si sigue; si no, a `t`.
fn para_ctrl_c(c: &Caja, t: u32) -> u32 {
    if c.principal != 0 && c.ex.tareas().contains(&c.principal) { c.principal } else { t }
}

fn esperar(c: &mut Caja, t: u32) -> Espera {
    let _ = c.ex.elegir_siguiente();
    let maxima = espera_maxima();
    let mut hasta = plataforma::ahora_us() + maxima;
    loop {
        atender(c);
        cerrar_si_lo_piden(c);
        if c.gr.boopsi_pendiente() || c.gr.entrada_pendiente() {
            // La tarea vuelve a tener el testigo: se atiende BOOPSI (y la cadena de entrada) con ella y la espera se
            // repite.
            let _ = c.ex.despertar(t);
            let _ = c.ex.elegir_siguiente();
            return Espera::Boopsi;
        }
        // Ctrl-C de fuera (caja.c): la señal llega como la de cualquier otra tarea.
        if ctrl_c_de_fuera() {
            let p = para_ctrl_c(c, t);
            let _ = c.ex.senal_ctrl_c(p);
        }
        if c.ex.excepcion_en_espera(t) {
            let _ = c.ex.despertar(t);
            let _ = c.ex.elegir_siguiente();
            return Espera::Excepcion;
        }
        if c.sonido.hay_gancho() || (chips::mixto(c) && chips::al_dia(c)) {
            let _ = c.ex.despertar(t);
            let _ = c.ex.elegir_siguiente();
            return Espera::Sonido;
        }
        if c.ex.elegir_siguiente() == Some(t) {
            return Espera::Lista;
        }
        // Con una espera de timer.device en marcha, algo la va a despertar: el plazo cuenta desde que venza.
        if let Some(p) = c.timer.proximo() {
            hasta = hasta.max(p.saturating_add(maxima));
        }
        // Con una espera de la red (un recv, un accept, un WaitSelect), lo que llegue la despierta: no se corta.
        if c.bsd.hay_esperas() {
            hasta = hasta.max(plataforma::ahora_us().saturating_add(maxima));
        }
        if plataforma::ahora_us() > hasta {
            return Espera::Plazo;
        }
        plataforma::dormir_us(5_000);
    }
}

/// `Delay`: la tarea duerme `tics` (50 por segundo) y la caja atiende al compositor mientras (y a BOOPSI, con la
/// pila `a7` de la llamada). `false` si el programa acabó dentro de un despachador 68k.
/// Quien la llama no puede usar después su referencia de `caja()`: pide otra.
fn dormir(tics: u32, a7: u32) -> bool {
    let hasta = plataforma::ahora_us() + tics.min(50 * 3600) as u64 * 20_000;
    let Some(c) = caja() else { return true };
    let (t, ganchos) = (c.ex.tarea_actual(), multitarea::con_ganchos_en_el_sitio(c));
    loop {
        if let Some(c) = caja() {
            atender(c);
        }
        if !atender_boopsi(a7) || !sonar(a7) {
            return false;
        }
        let ahora = plataforma::ahora_us();
        if ahora >= hasta {
            return true;
        }
        // (Los ganchos, en cada vuelta: lo de arriba corre con la tarea en marcha.)
        if ganchos && !multitarea::gancho(t, caja_exec::Cambio::Deja, a7) {
            return false;
        }
        plataforma::dormir_us((hasta - ahora).min(10_000));
        if ganchos && !multitarea::gancho(t, caja_exec::Cambio::Coge, a7) {
            return false;
        }
    }
}

/// `InternalLoadSeg(fh, table, funcarray, stack)(d0/a0/a1/a2)` con un flujo que no es de dos: llama a
/// `funcarray[0]` (la de leer, como `Read`: D1 = fh, D2 = búfer, D3 = largo, A6 = DOSBase) hasta que da 0 o -1, y
/// carga lo leído como LoadSeg. `allocfunc` y `freefunc` no se llaman: los segmentos los reserva exec, y los suelta
/// UnLoadSeg o InternalUnLoadSeg. Devuelve la lista de segmentos (BPTR) o 0.
fn internal_load_seg_68k(r: &Registros) -> u32 {
    const TROZO: u32 = 64 << 10;
    const MAX: usize = 16 << 20;
    let Some(c) = caja() else { return 0 };
    let leer = c.ex.mem.leer32(r.a[1]).unwrap_or(0);
    let (dos_base, fh) = (c.dos_base, r.d[0]);
    if r.a[1] == 0 || leer == 0 || leer & 1 != 0 {
        di("InternalLoadSeg: sin función de leer: 0");
        return 0;
    }
    let buf = c.ex.alloc_mem(TROZO, memf::PUBLIC).unwrap_or(0);
    if buf == 0 {
        return 0;
    }
    let mut datos = Vec::new();
    let mut bien = true;
    for _ in 0..(MAX as u32 / TROZO + 2) {
        let mut regs = Registros::default();
        regs.d[1] = fh;
        regs.d[2] = buf;
        regs.d[3] = TROZO;
        regs.a[6] = dos_base;
        regs.a[7] = r.a[7];
        // (Sin referencias de `caja()` a partir de aquí: ver `ejecutar_68k`.)
        let hecho = ejecutar_68k(leer, &regs, false);
        let Some(c) = caja() else { return 0 };
        let n = match hecho {
            Ok(rr) => rr.d[0] as i32,
            Err(_) => {
                bien = false;
                break;
            }
        };
        if n <= 0 || n as u32 > TROZO {
            bien = n == 0;
            break;
        }
        match c.ex.mem.leer(buf, n as u32) {
            Ok(b) => datos.extend_from_slice(b),
            Err(_) => {
                bien = false;
                break;
            }
        }
        if datos.len() > MAX {
            bien = false;
            break;
        }
    }
    let Some(c) = caja() else { return 0 };
    let _ = c.ex.free_mem(buf, TROZO);
    if !bien || datos.is_empty() {
        di(&format!("InternalLoadSeg: el flujo no se pudo leer entero ({} bytes): 0", datos.len()));
        return 0;
    }
    let t = c.ex.tarea_actual();
    let mut cd = CajaDos { ex: &mut c.ex, consola: &mut c.consola, sistema: false };
    match caja_dos::Caja::cargar_segmentos(&mut cd, &datos) {
        Ok(seg) if seg != 0 => {
            c.dos.apuntar_segmentos(seg, t);
            seg
        }
        _ => {
            di(&format!("InternalLoadSeg: {} bytes que no cargan como ejecutable: 0", datos.len()));
            0
        }
    }
}

/// El puente de BOOPSI (`caja_intuition::boopsi`): las bibliotecas de la caja y el 68k anidado, con la pila de la
/// llamada nativa en curso (`a7`). Cada `partes()` pide la referencia otra vez: BOOPSI no la guarda a través de
/// `ejecutar_68k` (lo asegura el comprobador de préstamos: las dos cosas piden `&mut` al puente).
struct PuenteCaja {
    a7: u32,
}

impl caja_intuition::Puente for PuenteCaja {
    type M = MemoriaCaja;
    type C = CompositorWayland;

    fn partes(&mut self) -> (&mut Exec<MemoriaCaja>, &mut CajaGrafica<CompositorWayland>) {
        // El puente solo se crea con la caja ya montada (`caja()` dio algo antes), y no se desmonta nunca.
        let c = caja().expect("caja montada");
        (&mut c.ex, &mut c.gr)
    }

    fn ejecutar_68k(&mut self, dir: u32, regs: &Registros) -> Result<Registros, caja_intuition::Corte68k> {
        let mut regs = *regs;
        if regs.a[7] == 0 {
            regs.a[7] = self.a7;
        }
        // (Sin referencias de `caja()` a partir de aquí: ver `ejecutar_68k`.)
        let hecho = ejecutar_68k(dir, &regs, false);
        let c = caja().expect("caja montada");
        match hecho {
            Ok(r) => {
                c.anidadas += 1;
                Ok(r)
            }
            Err(ANIDADA_ACABADO) => Err(caja_intuition::Corte68k::Acabado),
            Err(e) => {
                c.anidadas_no += 1;
                if c.anidadas_no <= 3 {
                    di(&format!(
                        "BOOPSI: 68k en ${:x}: {} (D0 = 0)",
                        dir,
                        if e == ANIDADA_TOPE { "demasiados niveles" } else { "su pila no vale" }
                    ));
                }
                Err(caja_intuition::Corte68k::NoSePudo)
            }
        }
    }
}

/// Lo de BOOPSI que quedó en la cola al atender al compositor (clics y repintados de sus gadgets), con la pila de
/// la llamada en curso. `false` si el programa acabó dentro de un despachador 68k.
/// Quien la llama no puede tener viva ninguna referencia de `caja()`.
/// El sonido (`caja/sonido`): mezcla lo que toque y ejecuta los ganchos de AHI que pida (el jugador de un
/// reproductor a su ritmo, el fin de una vuelta de un sonido), con la pila `a7` (debajo de lo de la tarea, como una
/// interrupción). Como mucho 64 ganchos seguidos. `false` si el programa acabó dentro de uno.
fn sonar(a7: u32) -> bool {
    if caja().is_some_and(|c| c.en_gancho) {
        return true;
    }
    // M6: lo que piden los chips del modo mixto (los CIA, Paula...), hacia el programa (`chips.rs`).
    if !chips::atender(a7) {
        return false;
    }
    for _ in 0..64 {
        let Some(c) = caja() else { return true };
        if !c.sonido.activo() {
            return true;
        }
        let Some(g) = c.sonido.atender(&mut c.ex, &mut c.salida, plataforma::ahora_us(), true) else { return true };
        let regs = g.registros(a7);
        // (Sin referencias de `caja()` a partir de aquí: ver `ejecutar_68k`.)
        let hecho = ejecutar_68k(g.entrada, &regs, false);
        let Some(c) = caja() else { return true };
        c.sonido.gancho_hecho();
        match hecho {
            Ok(_) => c.anidadas += 1,
            Err(ANIDADA_ACABADO) => return false,
            Err(_) => c.anidadas_no += 1,
        }
    }
    true
}

fn atender_boopsi(a7: u32) -> bool {
    if caja().is_some_and(|c| c.en_gancho) {
        return true;
    }
    if !cadena_entrada(a7) {
        return false;
    }
    let pendiente = caja().is_some_and(|c| c.gr.boopsi_pendiente());
    if !pendiente {
        return true;
    }
    let bien = caja_intuition::boopsi::atender(&mut PuenteCaja { a7 });
    if let Some(c) = caja() {
        c.sucio = true;
    }
    bien
}

/// La cadena de entrada de input.device (`dispositivos.rs`, `caja_intuition::entrada`): los eventos retenidos del
/// compositor, de uno en uno como una `struct InputEvent`, pasan por los manejadores de los programas
/// (`IND_ADDHANDLER`), de la prioridad más alta a la más baja, cada uno con A0 = la lista y A1 = su `is_Data`; lo que
/// devuelve en D0 es la lista para el siguiente. De uno en uno porque así llegan en el Amiga, y hay manejadores que no
/// saben con más (el de ProTracker 4.1 descoloca su pila con dos). Intuition va en la prioridad 50: los de más de 50
/// van antes y pueden quitar el evento (si no sigue en la lista, a intuition no le llega; lo que cambien o añadan no le
/// llega); los demás lo reciben después, si sigue. Con la pila `a7` (como BOOPSI). `false` si el programa acabó dentro
/// de un manejador.
fn cadena_entrada(a7: u32) -> bool {
    const IE_TAMANO: u32 = 22;
    const PRI_INTUITION: i8 = 50;
    let Some(c) = caja() else { return true };
    if !c.gr.entrada_pendiente() {
        return true;
    }
    let eventos = c.gr.tomar_entrada();
    let datos = c.gr.como_input_event(&eventos);
    // Los manejadores: (prioridad, is_Data, is_Code), de la más alta a la más baja.
    let mut hs: Vec<(i8, u32, u32)> = Vec::new();
    for &(h, _) in &c.disp.manejadores {
        let pri = c.ex.mem.leer8(h.wrapping_add(9)).unwrap_or(0) as i8;
        let (dato, codigo) = (c.ex.mem.leer32(h.wrapping_add(14)).unwrap_or(0), c.ex.mem.leer32(h.wrapping_add(18)).unwrap_or(0));
        if codigo != 0 {
            hs.push((pri, dato, codigo));
        }
    }
    hs.sort_by_key(|h| core::cmp::Reverse(h.0));
    if hs.is_empty() || datos.iter().all(|d| d.is_none()) {
        c.gr.atender_entrada(&mut c.ex, eventos);
        return true;
    }
    let memf = caja_exec::estructuras::memf::PUBLIC | caja_exec::estructuras::memf::CLEAR;
    let Ok(ie) = c.ex.alloc_mem(IE_TAMANO, memf) else {
        c.gr.atender_entrada(&mut c.ex, eventos);
        return true;
    };
    // Un manejador con el evento: la lista que devuelve.
    let pasar = |lista: u32, dato: u32, codigo: u32| -> Option<u32> {
        let mut r = Registros::default();
        r.a[0] = lista;
        r.a[1] = dato;
        r.a[7] = a7;
        // (Sin referencias de `caja()` a partir de aquí: ver `ejecutar_68k`.)
        let hecho = ejecutar_68k(codigo, &r, false);
        let c = caja()?;
        match hecho {
            Ok(r) => {
                c.anidadas += 1;
                Some(r.d[0])
            }
            Err(ANIDADA_ACABADO) => {
                di(&format!("input.device: el programa acabó dentro del manejador de ${:x}", codigo));
                None
            }
            Err(e) => {
                c.anidadas_no += 1;
                if c.anidadas_no <= 3 {
                    di(&format!(
                        "input.device: el manejador de ${:x}: {}",
                        codigo,
                        if e == ANIDADA_TOPE { "demasiados niveles" } else { "su pila no vale" }
                    ));
                }
                Some(lista)
            }
        }
    };
    let mut acabado = false;
    let mut para_intuition = Vec::with_capacity(eventos.len());
    for (ev, d) in eventos.into_iter().zip(datos) {
        let Some(d) = d else {
            para_intuition.push(ev);
            continue;
        };
        if acabado {
            continue;
        }
        let Some(c) = caja() else { return true };
        let ahora = plataforma::ahora_us();
        let m = &mut c.ex.mem;
        let _ = m.escribir32(ie, 0);
        let _ = m.escribir8(ie + 4, d.clase);
        let _ = m.escribir8(ie + 5, 0);
        let _ = m.escribir16(ie + 6, d.codigo);
        let _ = m.escribir16(ie + 8, d.calif);
        let _ = m.escribir16(ie + 10, d.x as u16);
        let _ = m.escribir16(ie + 12, d.y as u16);
        let _ = m.escribir32(ie + 14, (ahora / 1_000_000) as u32);
        let _ = m.escribir32(ie + 18, (ahora % 1_000_000) as u32);
        // Los de antes de intuition.
        let mut lista = ie;
        for &(_, dato, codigo) in hs.iter().filter(|h| h.0 > PRI_INTUITION) {
            match pasar(lista, dato, codigo) {
                Some(l) => lista = l,
                None => {
                    acabado = true;
                    break;
                }
            }
        }
        if acabado {
            break;
        }
        // ¿Sigue el nuestro en la lista?
        let Some(c) = caja() else { return true };
        let mut sigue = false;
        let mut x = lista;
        for _ in 0..256 {
            if x == 0 {
                break;
            }
            if x == ie {
                sigue = true;
                break;
            }
            x = c.ex.mem.leer32(x).unwrap_or(0);
        }
        if !sigue {
            continue;
        }
        para_intuition.push(ev);
        // Los de después de intuition.
        for &(_, dato, codigo) in hs.iter().filter(|h| h.0 <= PRI_INTUITION) {
            match pasar(lista, dato, codigo) {
                Some(l) => lista = l,
                None => {
                    acabado = true;
                    break;
                }
            }
        }
    }
    if let Some(c) = caja() {
        let _ = c.ex.free_mem(ie, IE_TAMANO);
        c.gr.atender_entrada(&mut c.ex, para_intuition);
        c.sucio = true;
    }
    !acabado
}

/// La llama `dashos_native_call` (caja.c) con la copia de x0..x30 que hace el JIT y el número de la función.
/// Devuelve `C_SEGUIR`, `C_RECHAZADA` (nadie tiene ese número: D0 = -1) o `C_ACABAR` (la tarea se ha quitado o se
/// ha quedado esperando sin remedio, o el programa acabó dentro de una llamada anidada: la caja corta el programa).
///
/// Puede ejecutar 68k anidado (lo que pida exec, y las excepciones de la tarea): para eso no guarda la referencia
/// de `caja()` a través de `ejecutar_68k` y pide otra después.
///
/// # Safety
/// `regs` tiene que apuntar a unos `Registros` (`motor_regs` de caja/motor.h) que se puedan leer y escribir.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn caja_llamada(regs: *mut Registros, n: u32) -> i32 {
    if regs.is_null() {
        return C_RECHAZADA;
    }
    // SEGURIDAD: lo garantiza quien llama (caja_nativa, con los del motor); sin copiarlos: es la llamada de cada
    // función nativa, y la copia se notaba en los cambios de tarea.
    let r = unsafe { &mut *regs };
    let n = n as u16;
    // La traza de `ENV:traza-amiga` (las tareas que se nombran ahí).
    let quien = caja().and_then(|c| {
        let q = trazada(c)?;
        trazar_llamada(c, &q, n, r);
        Some(q)
    });
    let res = llamada(n, r);
    if let Some(q) = quien {
        di(&format!("traza {}: = {:x} (a0={:x})", q, r.d[0], r.a[0]));
    }
    res
}

/// `DosLibrary->dl_Root` (`dos/dosextens.h`): la `RootNode` (56 bytes) con su `rn_Info` (una `DosInfo` de 36 bytes)
/// y `rn_CliList` (una `MinList` vacía), en memoria del sistema. Directory Opus (y la biblioteca de C de SAS/C con
/// los comodines) pone `RNF_WILDSTAR` en `rn_Flags` al arrancar: con `dl_Root` a 0 escribía en la dirección $34 y la
/// caja entera caía. La lista de dispositivos de verdad la da `LockDosList` (`di_DevInfo` queda a 0: quien la recorra
/// a mano la ve vacía).
fn poner_raiz_de_dos(ex: &mut Exec<MemoriaCaja>, dos_base: u32) -> Result<(), caja_exec::Fallo> {
    const DL_ROOT: u32 = 34;
    const RN_INFO: u32 = 24;
    const RN_CLILIST: u32 = 32;
    let raiz = ex.alloc_mem(56, memf::PUBLIC | memf::CLEAR)?;
    let info = ex.alloc_mem(36, memf::PUBLIC | memf::CLEAR)?;
    if raiz == 0 || info == 0 {
        return Err(caja_exec::Fallo::PunteroNulo);
    }
    ex.mem.escribir32(raiz + RN_INFO, info >> 2)?;
    // MinList vacía: mlh_Head = &mlh_Tail, mlh_Tail = 0, mlh_TailPred = &mlh_Head.
    ex.mem.escribir32(raiz + RN_CLILIST, raiz + RN_CLILIST + 4)?;
    ex.mem.escribir32(raiz + RN_CLILIST + 8, raiz + RN_CLILIST)?;
    ex.mem.escribir32(dos_base + DL_ROOT, raiz)
}

/// Relee qué tareas se trazan (`ENV:traza-amiga`).
pub(crate) fn releer_traza(c: &mut Caja) {
    let mut cd = CajaDos { ex: &mut c.ex, consola: &mut c.consola, sistema: true };
    c.traza = match c.dos.leer_fichero(&mut cd, b"ENV:traza-amiga", 1024) {
        Ok(v) => v.split(|b| b.is_ascii_whitespace() || *b == b',').filter(|x| !x.is_empty()).take(16).map(|x| x.to_vec()).collect(),
        Err(_) => Vec::new(),
    };
}

/// Si se traza la tarea en marcha: su nombre.
fn trazada(c: &Caja) -> Option<String> {
    if c.traza.is_empty() {
        return None;
    }
    let t = c.ex.tarea_actual();
    let n = c.ex.mem.leer32(t.wrapping_add(10)).ok().filter(|&d| d != 0)?;
    let nombre = c.ex.leer_cadena(n).ok()?;
    let corto = nombre.rsplit(['/', ':']).next().unwrap_or(&nombre);
    c.traza.iter().any(|x| x.as_slice() == corto.as_bytes() || x == b"*").then(|| String::from(corto))
}

/// Una línea de la traza: la llamada `n` con sus registros (biblioteca y LVO, o el nombre si es de exec).
fn trazar_llamada(c: &Caja, quien: &str, n: u16, r: &Registros) {
    let que = if n <= lvo::ULTIMO_DE_EXEC {
        String::from(lvo::nombre(n))
    } else if let Some((lib, desp)) = c.ex.ajena(n) {
        let nom = c.ex.mem.leer32(lib + 10).ok().and_then(|d| c.ex.leer_cadena(d).ok()).unwrap_or_default();
        format!("{} {}", nom, desp)
    } else {
        format!("nativa ${:x}", n)
    };
    let vuelta = c.ex.mem.leer32(r.a[7]).unwrap_or(0);
    di(&format!(
        "traza {}: {} d0={:x} d1={:x} d2={:x} a0={:x} a1={:x} a2={:x} a6={:x} (desde ${:x})",
        quien, que, r.d[0], r.d[1], r.d[2], r.a[0], r.a[1], r.a[2], r.a[6], vuelta
    ));
}

/// Lo primero de la función `n`: la de exec, o `Ajena` (la sigue `avanzar`).
fn primera(c: &mut Caja, n: u16, r: &mut Registros) -> Accion {
    if n <= lvo::ULTIMO_DE_EXEC { c.ex.llamar(n, r) } else { Accion::Ajena }
}

fn llamada(n: u16, r: &mut Registros) -> i32 {
    // El sonido, en cada llamada nativa (nada si no suena nada): mezcla y, si toca, los ganchos de AHI.
    if caja().is_some_and(|c| c.sonido.activo() || chips::mixto(c) || c.interrupciones.hay_blandas()) && !sonar(r.a[7]) {
        return C_ACABAR;
    }
    let Some(c) = caja() else { return C_RECHAZADA };
    #[cfg(feature = "dashos")]
    lanzar::poner(c);
    revisar_temporizador(c);
    multitarea::despertar_dormidas(c);
    let antes = *r;
    let t = c.ex.tarea_actual();
    if n == lvo::REPETIR {
        // Una tarea que se bloqueó vuelve a correr (`multitarea.rs`): repite su llamada con los registros de entonces.
        // Antes, sus excepciones (la pudo sacar de la espera una de ellas).
        let Some(m) = c.ex.tomar_repeticion(t).filter(|&m| m != lvo::REPETIR) else {
            di("el trampolín de repetir, sin nada que repetir: no hace nada");
            return C_SEGUIR;
        };
        if !entregar_excepciones(r.a[7]) {
            return C_ACABAR;
        }
        return llamada(m, r);
    }
    c.pc_llamada = c.ex.mem.leer32(r.a[7]).unwrap_or(0);
    if n <= lvo::ULTIMO_DE_EXEC && TRAZA_EXEC.load(core::sync::atomic::Ordering::Relaxed) {
        let que = lvo::nombre(n);
        // Lo que se abre, por su nombre (A1).
        let nombre = if matches!(que, "OpenLibrary" | "OldOpenLibrary" | "OpenDevice" | "OpenResource") {
            let d = if que == "OpenDevice" { r.a[0] } else { r.a[1] };
            c.ex.leer_cadena(d).map(|t| format!(" \"{}\"", t)).unwrap_or_default()
        } else {
            String::new()
        };
        di(&format!(
            "exec {}(d0 ${:x}, d1 ${:x}, a0 ${:x}, a1 ${:x}){} desde ${:x}",
            que,
            r.d[0],
            r.d[1],
            r.a[0],
            r.a[1],
            nombre,
            c.pc_llamada
        ));
    }
    // Lo que reserve código de una biblioteca de disco es del sistema: la biblioteca sigue al acabar la tarea.
    let de_biblioteca = c.arranque || faltan::de_biblioteca(c, c.pc_llamada).is_some();
    c.ex.memoria_del_sistema(de_biblioteca);
    // Las privadas de exec (`execPrivateN`, sin documentar): la caja no las tiene ni las puede tener (no se sabe qué
    // hacen). Quien las llama (algunas bibliotecas de un AmigaOS de verdad, en su `Init`) usaría lo que devuelven:
    // con 0 saltaría a la página cero y se colgaría. Mejor acabar el programa, diciendo quién fue.
    if n <= lvo::ULTIMO_DE_EXEC && lvo::nombre(n).starts_with("execPrivate") {
        let q = faltan::quien(c, c.pc_llamada);
        if let Some(t) = c.faltan.apuntar("exec.library", lvo::nombre(n), &q) {
            di(&t);
        }
        di(&format!("{} llama a {}, privada de exec (sin documentar): se acaba el programa", q, lvo::nombre(n)));
        return C_ACABAR;
    }
    // ReplyMsg de un aviso de StartNotify (no tiene puerto de vuelta): lo atiende dos, que lo suelta y, si la petición
    // esperaba la respuesta con cambios pendientes, manda ya el siguiente (como el manejador del Amiga, que corre antes
    // de que ReplyMsg vuelva).
    if n <= lvo::ULTIMO_DE_EXEC && lvo::nombre(n) == "ReplyMsg" && c.dos.es_aviso(r.a[1]) {
        let mut cd = CajaDos { ex: &mut c.ex, consola: &mut c.consola, sistema: false };
        c.dos.aviso_contestado(&mut cd, r.a[1]);
        return C_SEGUIR;
    }
    if n == N_INTERRUPCION {
        // La interrupción de nivel 6 de la caja (caja.c la levanta desde otro hilo): Ctrl-C para el programa.
        if ctrl_c_de_fuera() {
            let p = para_ctrl_c(c, t);
            let _ = c.ex.senal_ctrl_c(p);
        }
        return if entregar_excepciones(r.a[7]) { C_SEGUIR } else { C_ACABAR };
    }
    // El fin de una tarea que no es la del programa (vuelve de su función, o `RemTask(0)`): se quita y corre otra.
    if t != 0 && t != c.principal && (n == lvo::FIN_DE_TAREA || (n == N_REMTASK && (r.a[1] == 0 || r.a[1] == t))) {
        if multitarea::se_puede_cambiar() && !multitarea::tiene_nivel(t) {
            multitarea::quitar_tarea(c, t, false);
            recoger_avisos(c);
            return tras_siguiente(multitarea::siguiente(r, None));
        }
        di("una tarea acaba dentro de una llamada anidada suya o en modo supervisor: se acaba el programa");
        return C_ACABAR;
    }
    // `RemTask` de otra: se quita (si es la del programa, el programa acaba).
    if n == N_REMTASK && r.a[1] != 0 && r.a[1] != t && c.ex.tareas().contains(&r.a[1]) {
        let v = r.a[1];
        if v == c.principal {
            di("una tarea quita la del programa: el programa acaba");
            return C_ACABAR;
        }
        if multitarea::tiene_nivel(v) {
            di(&format!("RemTask de ${:x}: está dentro de una llamada anidada suya; no se quita", v));
            return C_SEGUIR;
        }
        multitarea::quitar_tarea(c, v, false);
        recoger_avisos(c);
        return C_SEGUIR;
    }
    if n == N_DOS + caja_dos::lvo::INTERNAL_LOAD_SEG
        && c.ex.ajena(n).map(|(l, _)| l) == Some(c.dos_base)
        && !c.dos.es_fichero(r.d[0])
    {
        // InternalLoadSeg con un flujo propio (AddDataTypes con el código de un descriptor): se lee llamando a la
        // función de leer 68k que da el programa. Con un fichero de dos, lo hace dos (más abajo).
        r.d[0] = internal_load_seg_68k(r);
        let Some(c) = caja() else { return C_RECHAZADA };
        recoger_avisos(c);
        return C_SEGUIR;
    }
    if c.gr.es_boopsi(n) {
        // BOOPSI (intuition, los despachadores de las clases nativas, las bibliotecas de ReAction): puede ejecutar
        // 68k (los despachadores de las clases de usuario), con su puente.
        let hecho = caja_intuition::boopsi::llamar(&mut PuenteCaja { a7: r.a[7] }, n, r);
        let Some(c) = caja() else { return C_RECHAZADA };
        c.sucio = true;
        recoger_avisos(c);
        if hecho == caja_intuition::Hecho::Acabar {
            return C_ACABAR;
        }
        return if entregar_excepciones(r.a[7]) { C_SEGUIR } else { C_ACABAR };
    }
    // M6: SetIntVector, AddIntServer, RemIntServer y Cause de exec (`interrupciones.rs`): las interrupciones de los chips
    // del modo mixto (que se encienden) y las de software.
    if interrupciones::Interrupciones::es_mia(n) {
        match c.interrupciones.llamar(&mut c.ex, n, r) {
            Ok(d) if n == interrupciones::CAUSE => {
                if d.levantar {
                    chips::levantar();
                }
            }
            Ok(d) => chips::tras_interrupciones(c, d.habilitar),
            Err(f) => {
                if c.interrupciones.avisos < 8 {
                    c.interrupciones.avisos += 1;
                    di(&format!("{}: {:?}", lvo::nombre(n), f));
                }
            }
        }
        return C_SEGUIR;
    }
    // aviso-cajas: con un aviso de memoria baja sin atender, antes de esta llamada a exec se llama a los manejadores de
    // los programas y se suelta lo que se pueda (`caja_exec::memoria_baja`); después sigue la llamada.
    if aviso::tomar_pedido() {
        c.ex.pedir_soltar();
    }
    let mut a = if c.ex.soltar_pendiente() && !c.en_gancho && (5..=lvo::ENTRADAS).contains(&n) {
        c.ex.empezar_a_soltar(n, r)
    } else {
        primera(c, n, r)
    };
    let mut res = C_SEGUIR;
    let mut ceder = false;
    loop {
        let Some(c) = caja() else { return C_RECHAZADA };
        match avanzar(c, n, r, a) {
            Fin::Seguir => {}
            Fin::Ceder => {
                // Hay otra de más prioridad lista: al acabar la llamada (`multitarea.rs`). Con una sola tarea, el
                // testigo vuelve a ella.
                if multitarea::hay_otras(c) {
                    ceder = true;
                } else {
                    let _ = c.ex.elegir_siguiente();
                }
            }
            Fin::Ejecutar { dir, regs, tras, modo } => {
                // (Sin referencias de `caja()` a partir de aquí: ver `ejecutar_68k`.)
                let hecho = ejecutar_68k_en(dir, &regs, modo);
                let Some(c) = caja() else { return C_RECHAZADA };
                let rr = match hecho {
                    Ok(rr) => {
                        c.anidadas += 1;
                        rr
                    }
                    Err(ANIDADA_ACABADO) => return C_ACABAR,
                    Err(e) => {
                        c.anidadas_no += 1;
                        if c.anidadas_no <= 3 {
                            di(&format!(
                                "68k en ${:x} desde una función nativa: {} (D0 = 0)",
                                dir,
                                if e == ANIDADA_TOPE { "demasiados niveles" } else { "su pila no vale" }
                            ));
                        }
                        Registros::default()
                    }
                };
                // Las llamadas de dentro cambiaron de quién es lo nuevo: otra vez el de esta llamada.
                c.ex.memoria_del_sistema(de_biblioteca);
                a = c.ex.continuar(tras, &rr, r);
                // Una orden de RunCommand o SystemTagList que vuelve: lo suyo (`ordenes.rs`).
                if let Some(id) = c.ex.tomar_vuelta_caja() {
                    a = ordenes::acabada(c, id, r);
                }
                continue;
            }
            Fin::Bloquear if multitarea::puede_ceder(c) => {
                // Se para con su llamada por repetir y corre otra (`multitarea.rs`).
                if !multitarea::guardar(t, antes, caja_exec::Modo::Repetir(n), antes.a[7]) {
                    return C_ACABAR;
                }
                let Some(c) = caja() else { return C_RECHAZADA };
                if c.ex.excepcion_en_espera(t) {
                    let _ = c.ex.despertar(t);
                }
                recoger_avisos(c);
                return tras_siguiente(multitarea::siguiente(r, Some((t, antes.a[7]))));
            }
            Fin::Bloquear => {
                // Espera en el sitio, sin otra que corra; sus ganchos, como si cambiara (en el Amiga corre el sistema).
                let ganchos = multitarea::con_ganchos_en_el_sitio(c);
                if ganchos && !multitarea::gancho(t, caja_exec::Cambio::Deja, antes.a[7]) {
                    return C_ACABAR;
                }
                let Some(c) = caja() else { return C_RECHAZADA };
                let e = esperar(c, t);
                if ganchos && !matches!(e, Espera::Plazo) && !multitarea::gancho(t, caja_exec::Cambio::Coge, antes.a[7]) {
                    return C_ACABAR;
                }
                let Some(c) = caja() else { return C_RECHAZADA };
                match e {
                    Espera::Lista => {
                        // Exec sabe que es la repetición: la misma llamada con los mismos registros.
                        *r = antes;
                        a = primera(c, n, r);
                        continue;
                    }
                    Espera::Boopsi => {
                        // Un clic en un gadget BOOPSI (su clase puede ser de 68k): se atiende y la espera se repite.
                        if !atender_boopsi(antes.a[7]) {
                            return C_ACABAR;
                        }
                        let Some(c) = caja() else { return C_RECHAZADA };
                        *r = antes;
                        a = primera(c, n, r);
                        continue;
                    }
                    Espera::Sonido => {
                        if !sonar(antes.a[7]) {
                            return C_ACABAR;
                        }
                        let Some(c) = caja() else { return C_RECHAZADA };
                        *r = antes;
                        a = primera(c, n, r);
                        continue;
                    }
                    Espera::Excepcion => {
                        if !entregar_excepciones(antes.a[7]) {
                            return C_ACABAR;
                        }
                        let Some(c) = caja() else { return C_RECHAZADA };
                        *r = antes;
                        a = primera(c, n, r);
                        continue;
                    }
                    Espera::Plazo => {
                        di(&format!(
                            "la tarea lleva {} s esperando sin que llegue nada: se corta",
                            ESPERA_MAXIMA_US / 1_000_000
                        ));
                        res = C_ACABAR;
                    }
                }
            }
            Fin::Terminar => res = C_ACABAR,
            Fin::Dormir(tics) if multitarea::puede_ceder(c) => {
                // Duerme aparcada hasta su hora y corre otra (`multitarea.rs`).
                let hasta = plataforma::ahora_us() + tics.min(50 * 3600) as u64 * 20_000;
                // (Aparcada y dormida antes de guardarla: su `tc_Switch` la ve esperando, como en el Amiga.)
                let _ = c.ex.aparcar(t);
                c.dormidas.push((t, hasta));
                if !multitarea::guardar(t, *r, caja_exec::Modo::Volver, r.a[7]) {
                    return C_ACABAR;
                }
                let Some(c) = caja() else { return C_RECHAZADA };
                recoger_avisos(c);
                let a7 = r.a[7];
                return tras_siguiente(multitarea::siguiente(r, Some((t, a7))));
            }
            Fin::Dormir(tics) => {
                if !dormir(tics, r.a[7]) {
                    res = C_ACABAR;
                }
            }
            Fin::Rechazada => {
                di(&format!("función nativa {}: no existe; rechazada (D0 = -1)", n));
                r.d[0] = u32::MAX;
                res = C_RECHAZADA;
            }
        }
        break;
    }
    let Some(c) = caja() else { return C_RECHAZADA };
    // Lo dibujado va al compositor en cuanto el programa hace otra cosa que dibujar (exec o dos). M6c: y, aunque no
    // haya nada, una vez por cuadro: un programa que no espera nunca (ProTracker 4.1 da vueltas con `SetSignal` y lee
    // el ratón de su manejador de input.device y de los chips) también recibe los eventos, y lo que pinta sin llamar
    // a nadie (su pantalla RTG) llega al compositor.
    if n < 0x400 && (c.sucio || toca_atender()) {
        atender(c);
        if !atender_boopsi(r.a[7]) {
            return C_ACABAR;
        }
    }
    let Some(c) = caja() else { return C_RECHAZADA };
    informar_soltado(c);
    recoger_avisos(c);
    // Un OpenLibrary que da 0 por una biblioteca que sí hay (más vieja que la pedida, o que no se dejó abrir) también
    // va al registro de lo que falta: el programa la quería así.
    if n == N_OPEN_LIBRARY && r.d[0] == 0 && res == C_SEGUIR {
        if let Ok(nombre) = c.ex.leer_cadena(antes.a[1])
            && c.ex.esta_en_memoria(nombre.as_bytes())
        {
            let q = faltan::quien(c, c.pc_llamada);
            if let Some(t) = c.faltan.apuntar(&nombre, &format!("OpenLibrary v{}", antes.d[0]), &q) {
                di(&t);
            }
        }
    }
    if res == C_ACABAR {
        return res;
    }
    // Las excepciones de la tarea (SetExcept): las señales pueden haber llegado en esta llamada.
    if !entregar_excepciones(r.a[7]) {
        return C_ACABAR;
    }
    // Varias tareas: cede si hay otra de más prioridad lista o si acabó su turno y hay otra de la suya.
    let Some(c) = caja() else { return res };
    multitarea::avisar_reloj(c);
    if res == C_SEGUIR && multitarea::puede_ceder(c) {
        let t = c.ex.tarea_actual();
        let turno = plataforma::ahora_us().saturating_sub(c.inicio_turno) > multitarea::TURNO_US;
        let cambiar = ceder || (turno && c.ex.fin_de_turno());
        if turno && !cambiar {
            c.inicio_turno = plataforma::ahora_us();
        }
        if cambiar && t != 0 {
            if !multitarea::guardar(t, *r, caja_exec::Modo::Volver, r.a[7]) {
                return C_ACABAR;
            }
            return tras_siguiente(multitarea::siguiente(r, None));
        }
    }
    res
}

/// Lo que devuelve la llamada nativa después de `multitarea::siguiente`.
fn tras_siguiente(s: multitarea::Siguiente) -> i32 {
    match s {
        multitarea::Siguiente::Lista => C_SEGUIR,
        multitarea::Siguiente::Plazo => plazo_acabado(),
        multitarea::Siguiente::Acabado => C_ACABAR,
    }
}

/// Nadie se puso listo en el plazo: se corta el programa.
fn plazo_acabado() -> i32 {
    di(&format!("las tareas llevan {} s esperando sin que llegue nada: se corta el programa", ESPERA_MAXIMA_US / 1_000_000));
    C_ACABAR
}

/// `RemTask` de exec (su entrada).
const N_REMTASK: u16 = 48;

/// La tarea en marcha (caja.c, para saber de quién es cada nivel de llamadas anidadas).
#[unsafe(no_mangle)]
pub extern "C" fn caja_tarea_en_marcha() -> u32 {
    caja().map_or(0, |c| c.ex.tarea_actual())
}

/// La tarea en marcha llega a la vuelta de un nivel anidado que no es suyo (caja.c): se aparca y corre otra, con sus
/// registros en `regs`. 0, o 1 si hay que cortar el programa.
///
/// # Safety
/// `regs` tiene que apuntar a unos `Registros` que se puedan leer y escribir.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn caja_aparcar_en_vuelta(regs: *mut Registros, vuelta: u32) -> i32 {
    if regs.is_null() {
        return 1;
    }
    // SEGURIDAD: lo garantiza quien llama (caja_nativa, con los del motor).
    let mut r = unsafe { *regs };
    let v = multitarea::aparcar_en_vuelta(&mut r, vuelta);
    // SEGURIDAD: como arriba.
    unsafe { *regs = r };
    v
}

/// Cambios de tarea, tareas acabadas y aparcadas desde la última vez (las pone a 0).
///
/// # Safety
/// Los tres punteros tienen que poder escribirse.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn caja_cuentas_tareas(cambios: *mut u32, acabadas: *mut u32, aparcadas: *mut u32) {
    let Some(c) = caja() else { return };
    // SEGURIDAD: lo garantiza quien llama (caja.c, con variables suyas).
    unsafe {
        *cambios = core::mem::take(&mut c.cambios);
        *acabadas = core::mem::take(&mut c.tareas_acabadas);
        *aparcadas = core::mem::take(&mut c.aparcadas) + (core::mem::take(&mut c.por_reloj) << 16);
    }
}

/// Una tarea cae por una excepción sin `tc_TrapCode` (caja.c, `N_CAIDA`; el PC de su marco y, en un error de bus o de
/// dirección, la dirección que falló, o `u32::MAX`): si no es la del programa ni tiene niveles
/// anidados abiertos, se quita y corre otra (sus registros, en `regs`): 1. Si no, 0: el programa acaba.
///
/// # Safety
/// `regs` tiene que apuntar a unos `Registros` que se puedan leer y escribir.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn caja_caida(regs: *mut Registros, vector: u32, pc: u32, dir: u32) -> i32 {
    if regs.is_null() {
        return 0;
    }
    // SEGURIDAD: lo garantiza quien llama (caja_nativa, con los del motor).
    let mut r = unsafe { *regs };
    let Some(c) = caja() else { return 0 };
    let t = c.ex.tarea_actual();
    if t == 0 || t == c.principal || !c.ex.tareas().contains(&t) || multitarea::tiene_nivel(t) {
        return 0;
    }
    let nombre = c.ex.mem.leer32(t + node::LN_NAME).ok().and_then(|n| c.ex.leer_cadena(n).ok()).unwrap_or_default();
    let donde = if dir == u32::MAX { format!("PC ${:x}", pc) } else { format!("PC ${:x}, dirección ${:x}", pc, dir) };
    di(&format!("la tarea \"{}\" cae por la excepción {} ({}) sin tc_TrapCode: se quita; el programa sigue", nombre, vector, donde));
    multitarea::quitar_tarea(c, t, true);
    recoger_avisos(c);
    match multitarea::siguiente(&mut r, None) {
        multitarea::Siguiente::Lista => {
            // SEGURIDAD: como arriba.
            unsafe { *regs = r };
            1
        }
        multitarea::Siguiente::Plazo | multitarea::Siguiente::Acabado => 0,
    }
}

/// La interrupción de la caja con una tarea en modo de usuario (caja.c): si acabó su turno, corre otra (sus registros
/// en `regs`): 1. Si no, 0.
///
/// # Safety
/// `regs` tiene que apuntar a unos `Registros` que se puedan leer y escribir.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn caja_turno(regs: *mut Registros, usp: u32, pc: u32, sr: u32, rtr: u32) -> i32 {
    if regs.is_null() {
        return 0;
    }
    // SEGURIDAD: lo garantiza quien llama (caja_nativa, con los del motor).
    let mut r = unsafe { *regs };
    if multitarea::turno_por_reloj(&mut r, usp, pc, sr, rtr) {
        // SEGURIDAD: como arriba.
        unsafe { *regs = r };
        1
    } else {
        0
    }
}

/// Se cerraron los niveles de encima del de `t`: si estaba aparcada en su vuelta, ya puede seguir.
#[unsafe(no_mangle)]
pub extern "C" fn caja_desaparcar(t: u32) {
    if let Some(c) = caja()
        && !c.dormidas.iter().any(|&(x, _)| x == t)
    {
        let _ = c.ex.desaparcar(t);
    }
}
