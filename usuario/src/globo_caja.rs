//! El globo de la caja Linux (aviso-cajas), el mismo en ARM (`caja_linux.rs`) y en x86 (`caja_linux_x86.rs`).
//!
//! `sesiones` reparte el aviso de memoria baja del kernel (llamada 53) a las cajas que lo escuchan
//! (`ESCUCHAR_MEMORIA`). Con memoria baja, la caja pide al invitado un globo (virtio-balloon): las páginas que mete en
//! él se devuelven al sistema con la llamada 55 (`maquina_globo`), y el servicio deja de tocarlas (el kernel las quita
//! también de su proyección de la RAM del invitado: tocarlas lo tumbaría). Cuando vuelve a haber memoria de sobra, se
//! le devuelven.
//!
//! El mapa (`MAPA`) dice qué páginas puede no tener el kernel: una página sale de él solo cuando el kernel dice que
//! la tiene otra vez. Al desinflar (el invitado saca páginas del globo y las da por suyas en cuanto se le contesta: virtio
//! no deja decir que no), se reponen todas antes de contestar; si falta memoria, se reintenta un rato y lo que quede se
//! repone cuando el invitado lo toque (`falta`, con la salida `SIN_PAGINA` del kernel, que no para la máquina) o cuando
//! un aparato lo use (`libre`). Lo vio el usuario: en x86, el kernel reponía menos de las pedidas (la memoria la veía
//! también el compositor, por una ventana de Firefox) y el invitado se paraba al tocar una página que no estaba.
//!
//! Quien lo usa da, a su nivel: `COMPARTIDO` (con `vcpu0`, la llave de la vCPU 0, y `avisar`, que la patea para que los
//! aparatos miren), `GLOBO_RAM` (dónde empieza la RAM del invitado) y `GLOBO_PAGINAS` (las páginas de 4 KB de la RAM
//! más grande que puede tener).

use super::{COMPARTIDO, GLOBO_PAGINAS, GLOBO_RAM};
use alloc::boxed::Box;
use caja_vmm::virtio::globo::ExtremoGlobo;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use dashos::println;
use dashos::protocolo::sesiones as s;

/// Páginas de 4 KB de la RAM más grande del invitado (lo dice quien usa el módulo).
const PAGINAS: usize = GLOBO_PAGINAS;
/// Las páginas que el kernel puede no tener (soltadas por el globo y sin reponer todavía): un bit por página de la RAM.
/// Los aparatos no tocan una página marcada sin reponerla antes (`libre`).
static MAPA: [AtomicU64; PAGINAS / 64] = [const { AtomicU64::new(0) }; PAGINAS / 64];
/// Lo que mide la RAM del invitado, en páginas.
static RAM_PAGINAS: AtomicU64 = AtomicU64::new(0);
/// Lo que se pide al invitado (páginas) y lo que dice que tiene.
static OBJETIVO: AtomicU32 = AtomicU32::new(0);
static ACTUAL: AtomicU32 = AtomicU32::new(0);
/// Páginas que el kernel ha devuelto al sistema y ha repuesto, desde que arrancó la máquina.
static SOLTADAS: AtomicU64 = AtomicU64::new(0);
static REPUESTAS: AtomicU64 = AtomicU64::new(0);
/// Al llegar el invitado al objetivo, se dice (una vez por aviso): lo soltado desde el aviso.
static INFORME: AtomicBool = AtomicBool::new(false);
static SOLTADAS_AL_AVISO: AtomicU64 = AtomicU64::new(0);
/// Lo que tenía el globo al cambiar el objetivo (páginas): lo que da el invitado es lo que sube desde ahí.
static ACTUAL_AL_AVISO: AtomicU32 = AtomicU32::new(0);
/// Falta memoria para reponer páginas al invitado: se dice una vez, y otra cuando vuelve a haber.
static SIN_MEMORIA: AtomicBool = AtomicBool::new(false);
/// Un error del kernel al soltar o reponer que no es falta de memoria: se dice una vez.
static ERROR_DICHO: AtomicBool = AtomicBool::new(false);
/// La llave de `sesiones`, para decir lo soltado (`SOLTADO`); el canal de la prueba, "presion".
static SESIONES: AtomicU32 = AtomicU32::new(0);
pub static PRESION: AtomicU32 = AtomicU32::new(0);
static LISTO: AtomicBool = AtomicBool::new(false);
/// La prueba (`probar`) lleva el objetivo: el hilo del aviso no lo toca mientras tanto.
static EN_PRUEBA: AtomicBool = AtomicBool::new(false);

// Todo es una caja, tarea 2: arrancar con lo justo y crecer (`preparar_creciendo`, con la cola de estadísticas).
/// La RAM con que arranca el invitado (páginas; 0: sin crecer, el globo solo se usa con memoria baja). El globo empieza
/// con lo demás y nunca se le quita al invitado más que eso por estar holgado.
static INICIAL: AtomicU64 = AtomicU64::new(0);
/// La última cifra de memoria disponible del invitado (bytes) y cuándo se pidió la última (µs).
static DISPONIBLE: AtomicU64 = AtomicU64::new(0);
static PEDIDA: AtomicU64 = AtomicU64::new(0);
/// Cuántas cifras seguidas han dicho que al invitado le sobra mucho.
static HOLGADO: AtomicU32 = AtomicU32::new(0);
/// El tope que eligió el usuario para el invitado (Ajustes > Apariencia, `memory linux`; lo pasa `sesiones` con
/// `TOPE_LINUX`), en páginas; 0, sin tope. El globo nunca le deja más que eso.
static TOPE: AtomicU64 = AtomicU64::new(0);

/// Lo menos que tiene que haber en el globo para cumplir el tope, en páginas.
fn minimo() -> u64 {
    let (tope, ram) = (TOPE.load(Ordering::Acquire), RAM_PAGINAS.load(Ordering::Acquire));
    if tope > 0 && tope < ram { ram - tope } else { 0 }
}

/// Cada cuánto se piden cifras al invitado.
const CADA_US: u64 = 2_000_000;
/// Cifras holgadas seguidas (una cada `CADA_US`) antes de devolver algo a DashOS: un minuto.
const HOLGADO_ANTES: u32 = 30;

/// Una máquina nueva con `tam` bytes de RAM: el globo, vacío.
/// Como `preparar`, y el invitado arranca con `inicial` bytes de su RAM (el globo, con lo demás): cuando le queda poca
/// memoria disponible (lo dicen sus cifras), el globo le devuelve una cuarta parte de su RAM; cuando le sobra mucho
/// durante un minuto, el globo crece un dieciseisavo, sin dejarle con menos de `inicial`. Necesita el globo con
/// estadísticas (`Globo::con_estadisticas`) y el hilo del aviso (`escuchar`), que lo despierta cada segundo.
pub fn preparar_creciendo(tam: u64, inicial: u64) {
    preparar(tam);
    let ram = RAM_PAGINAS.load(Ordering::Acquire);
    let ini = (inicial / 4096).min(ram);
    INICIAL.store(ini, Ordering::Release);
    DISPONIBLE.store(0, Ordering::Release);
    HOLGADO.store(0, Ordering::Release);
    if ini > 0 && ini < ram {
        OBJETIVO.store((ram - ini).max(minimo()) as u32, Ordering::Release);
        INFORME.store(true, Ordering::Release);
        println!(
            "  [caja-linux] globo: el invitado arranca con {} MB de sus {} MB; crece cuando los necesita",
            (ini * 4096) >> 20,
            (ram * 4096) >> 20
        );
    }
}

pub fn preparar(tam: u64) {
    for m in &MAPA {
        m.store(0, Ordering::Relaxed);
    }
    // Lo que no cabe en el mapa no entra en el globo (el mapa dice qué páginas no tocan los aparatos).
    RAM_PAGINAS.store((tam / 4096).min(PAGINAS as u64), Ordering::Release);
    OBJETIVO.store(0, Ordering::Release);
    ACTUAL.store(0, Ordering::Release);
    INFORME.store(false, Ordering::Release);
    LISTO.store(false, Ordering::Release);
}

/// La página `i` de la RAM está en el globo.
fn en_globo(i: u64) -> bool {
    MAPA.get((i / 64) as usize).is_some_and(|m| m.load(Ordering::Acquire) & (1 << (i % 64)) != 0)
}

fn marcar(i: u64, si: bool) {
    if let Some(m) = MAPA.get((i / 64) as usize) {
        if si {
            m.fetch_or(1 << (i % 64), Ordering::AcqRel);
        } else {
            m.fetch_and(!(1 << (i % 64)), Ordering::AcqRel);
        }
    }
}

/// Para los aparatos: `[dir, dir + largo)` se puede tocar (el kernel tiene todas sus páginas). Si el invitado usa
/// páginas del mapa (no se pudieron reponer al desinflar, o un invitado que no avisa), se reponen ahora; falso solo si
/// no hay memoria para eso.
pub fn libre(dir: u64, largo: u64) -> bool {
    if largo == 0 || dir < GLOBO_RAM {
        return true;
    }
    let desde = (dir - GLOBO_RAM) / 4096;
    let hasta = ((dir - GLOBO_RAM).saturating_add(largo - 1) / 4096).min(RAM_PAGINAS.load(Ordering::Acquire).saturating_sub(1));
    if !(desde..=hasta).any(en_globo) {
        return true;
    }
    let mut v = [0u64; 64];
    let mut k = 0;
    for i in (desde..=hasta).filter(|&i| en_globo(i)) {
        v[k] = GLOBO_RAM + i * 4096;
        k += 1;
        if k == v.len() {
            if reponer(&v) < k {
                avisar_sin_memoria(k);
                return false;
            }
            k = 0;
        }
    }
    if reponer(&v[..k]) < k {
        avisar_sin_memoria(k);
        return false;
    }
    true
}

/// El número de página de la RAM de `dir`, si es una página de la RAM.
fn pagina(dir: u64) -> Option<u64> {
    let i = dir.checked_sub(GLOBO_RAM)? / 4096;
    (dir % 4096 == 0 && i < RAM_PAGINAS.load(Ordering::Acquire)).then_some(i)
}

/// `E_MEMORIA` de la llamada 55: no se pudo reponer ninguna (sin memoria o fuera del cupo del grupo).
const E_MEMORIA: i64 = -7;

/// Antes de un objetivo nuevo: lo soltado y lo que tiene el globo, para decir después lo que cambió.
fn apuntar_aviso() {
    SOLTADAS_AL_AVISO.store(SOLTADAS.load(Ordering::Acquire), Ordering::Release);
    ACTUAL_AL_AVISO.store(ACTUAL.load(Ordering::Acquire), Ordering::Release);
}

/// Suelta estas páginas con el kernel; devuelve cuántas soltó (las de un objeto que tiene alguien más se saltan: siguen
/// proyectadas).
fn soltar(dirs: &[u64]) -> u64 {
    let vm = COMPARTIDO.vcpu0.load(Ordering::Acquire);
    if vm == 0 || dirs.is_empty() {
        return 0;
    }
    let r = dashos::maquina_globo(vm, true, dirs);
    if r < 0 {
        if !ERROR_DICHO.swap(true, Ordering::AcqRel) {
            println!("  [caja-linux] globo: el kernel no quiere soltar {} páginas ({})", dirs.len(), r);
        }
        return 0;
    }
    r as u64
}

/// Repone con el kernel estas páginas de la RAM y saca del mapa las que ya tiene. Devuelve cuántas de las primeras
/// están ya (el kernel se para en la primera que no puede poner: sin memoria o fuera del cupo).
fn reponer(dirs: &[u64]) -> usize {
    let vm = COMPARTIDO.vcpu0.load(Ordering::Acquire);
    if vm == 0 || dirs.is_empty() {
        return 0;
    }
    let (r, nuevas) = dashos::maquina_globo_cuenta(vm, false, dirs);
    if r < 0 && r != E_MEMORIA && !ERROR_DICHO.swap(true, Ordering::AcqRel) {
        println!("  [caja-linux] globo: el kernel no quiere reponer {} páginas ({})", dirs.len(), r);
    }
    let hechas = if r < 0 { 0 } else { (r as usize).min(dirs.len()) };
    for &d in &dirs[..hechas] {
        if let Some(i) = pagina(d) {
            marcar(i, false);
        }
    }
    REPUESTAS.fetch_add(nuevas, Ordering::AcqRel);
    hechas
}

/// Faltan `n` páginas por reponer y no hay memoria: se dice una vez (hasta que vuelva a haber).
fn avisar_sin_memoria(n: usize) {
    if !SIN_MEMORIA.swap(true, Ordering::AcqRel) {
        println!("  [caja-linux] globo: no hay memoria para devolver al invitado {} páginas de su RAM; se reintenta hasta que la haya", n);
    }
}

/// Ya se repuso todo lo que se pedía: si antes faltaba memoria, se dice.
fn avisar_con_memoria() {
    if SIN_MEMORIA.swap(false, Ordering::AcqRel) {
        println!("  [caja-linux] globo: ya hay memoria; el invitado tiene otra vez las páginas que le faltaban");
    }
}

/// Al desinflar, intentos de reponer lo que falte antes de contestar al invitado, y lo que se espera entre uno y otro:
/// 100 ms como mucho (los aparatos y las demás vCPU esperan mientras tanto). Lo que quede, cuando lo toque.
const INTENTOS: u32 = 20;
const ESPERA_US: u64 = 5_000;

/// La salida `SIN_PAGINA` del kernel: el invitado tocó la página de `dir`, que el kernel no tiene. Se repone y el
/// invitado repite el acceso. Falso si no hay memoria: quien llama espera un poco y vuelve a entrar (saldrá otra vez).
pub fn falta(dir: u64) -> bool {
    if reponer(&[dir & !0xfff]) == 1 {
        avisar_con_memoria();
        return true;
    }
    avisar_sin_memoria(1);
    false
}

/// El lado de DashOS del globo del invitado.
pub struct GloboCaja;

impl ExtremoGlobo for GloboCaja {
    fn inflar(&mut self, dirs: &[u64]) {
        // Primero se marcan (los aparatos ya no las tocan) y después se sueltan. Las que no son de la RAM, o ya
        // estaban, se ignoran: el invitado puede mandar cualquier cosa.
        let mut v = [0u64; dashos::MAX_GLOBO];
        let mut n = 0;
        for &d in dirs.iter().take(dashos::MAX_GLOBO) {
            if let Some(i) = pagina(d).filter(|&i| !en_globo(i)) {
                marcar(i, true);
                v[n] = d;
                n += 1;
            }
        }
        SOLTADAS.fetch_add(soltar(&v[..n]), Ordering::AcqRel);
    }

    fn desinflar(&mut self, dirs: &[u64]) {
        let mut v = [0u64; dashos::MAX_GLOBO];
        let mut n = 0;
        for &d in dirs.iter().take(dashos::MAX_GLOBO) {
            if pagina(d).is_some_and(en_globo) {
                v[n] = d;
                n += 1;
            }
        }
        // En cuanto vuelva el búfer, el invitado las usa: antes, todas repuestas. Solo salen del mapa las que el kernel
        // dice que tiene; si falta memoria, se reintenta un rato, y lo que quede se repone cuando lo toque.
        let mut hechas = reponer(&v[..n]);
        let mut intentos = 0;
        while hechas < n && intentos < INTENTOS {
            avisar_sin_memoria(n - hechas);
            dashos::dormir_us(ESPERA_US);
            hechas += reponer(&v[hechas..n]);
            intentos += 1;
        }
        if hechas == n {
            avisar_con_memoria();
        }
    }

    fn objetivo(&self) -> u32 {
        OBJETIVO.load(Ordering::Acquire)
    }

    fn actual(&mut self, paginas: u32) {
        ACTUAL.store(paginas, Ordering::Release);
        let objetivo = OBJETIVO.load(Ordering::Acquire);
        // Se dice al llegar al objetivo: subiendo (el invitado da) o bajando (crece, `preparar_creciendo`).
        if objetivo > 0 && paginas == objetivo && INFORME.swap(false, Ordering::AcqRel) {
            let sueltas = SOLTADAS.load(Ordering::Acquire).saturating_sub(SOLTADAS_AL_AVISO.load(Ordering::Acquire));
            let dadas = paginas.saturating_sub(ACTUAL_AL_AVISO.load(Ordering::Acquire)) as u64;
            if sueltas > 0 {
                // Lo que da el invitado es lo que sube su globo desde el aviso; lo que recupera DashOS, lo que soltó el
                // kernel (las páginas de memoria que ve también otro programa, como el compositor por una ventana, no
                // se pueden soltar: siguen ocupadas).
                println!(
                    "  [caja-linux] globo: el invitado dio {} MB (su globo tiene {} MB); DashOS recuperó {} MB de su RAM{}",
                    (dadas * 4096) >> 20,
                    (paginas as u64 * 4096) >> 20,
                    (sueltas * 4096) >> 20,
                    if sueltas < dadas { "; lo demás lo ve también otro programa (el compositor, por las ventanas) y no se suelta" } else { "" }
                );
                decir_soltado(sueltas * 4096);
            } else {
                println!(
                    "  [caja-linux] globo: queda en {} MB; el invitado tiene {} MB",
                    (paginas as u64 * 4096) >> 20,
                    ((RAM_PAGINAS.load(Ordering::Acquire) - paginas as u64) * 4096) >> 20
                );
            }
        } else if objetivo == 0 && paginas == 0 && INFORME.swap(false, Ordering::AcqRel) {
            println!("  [caja-linux] globo: vacío; el invitado tiene otra vez toda su RAM ({} páginas repuestas)", REPUESTAS.load(Ordering::Acquire));
        }
    }

    fn estadisticas(&mut self, cifras: &[(u16, u64)]) {
        let disp = cifras
            .iter()
            .find(|c| c.0 == caja_vmm::virtio::globo::EST_DISPONIBLE)
            .or_else(|| cifras.iter().find(|c| c.0 == caja_vmm::virtio::globo::EST_LIBRE))
            .map(|c| c.1);
        let Some(disp) = disp else { return };
        if DISPONIBLE.swap(disp, Ordering::AcqRel) == 0 {
            println!("  [caja-linux] globo: las primeras cifras del invitado: {} MB disponibles", disp >> 20);
        }
        let inicial = INICIAL.load(Ordering::Acquire);
        if inicial == 0 || EN_PRUEBA.load(Ordering::Acquire) {
            return;
        }
        let ram = RAM_PAGINAS.load(Ordering::Acquire);
        let antes = OBJETIVO.load(Ordering::Acquire) as u64;
        let disp_p = disp / 4096;
        // Poca: menos de un octavo de su RAM (y de 128 MB). Mucha: el triple de eso.
        let poca = (ram / 8).max((128 << 20) / 4096);
        let nuevo = if disp_p < poca && antes > 0 {
            HOLGADO.store(0, Ordering::Release);
            antes.saturating_sub(ram / 4)
        } else if disp_p > 3 * poca && HOLGADO.fetch_add(1, Ordering::AcqRel) + 1 >= HOLGADO_ANTES {
            HOLGADO.store(0, Ordering::Release);
            (antes + ram / 16).min(ram - inicial).max(antes)
        } else {
            if disp_p <= 3 * poca {
                HOLGADO.store(0, Ordering::Release);
            }
            antes
        }
        .max(minimo());
        if nuevo == antes {
            return;
        }
        apuntar_aviso();
        INFORME.store(true, Ordering::Release);
        OBJETIVO.store(nuevo as u32, Ordering::Release);
        println!(
            "  [caja-linux] globo: el invitado tiene {} MB disponibles; {} hasta {} MB",
            disp >> 20,
            if nuevo < antes { "crece" } else { "devuelve memoria y se queda" },
            ((ram - nuevo) * 4096) >> 20
        );
        COMPARTIDO.avisar();
    }

    fn quiere_estadisticas(&mut self) -> bool {
        let ahora = dashos::ahora_us();
        if INICIAL.load(Ordering::Acquire) == 0 || ahora.saturating_sub(PEDIDA.load(Ordering::Acquire)) < CADA_US {
            return false;
        }
        PEDIDA.store(ahora, Ordering::Release);
        true
    }

    fn reiniciado(&mut self) {
        // El invitado ya no sabe qué había en el globo: se le devuelve todo. Lo que no se pueda reponer ahora (sin
        // memoria) sigue en el mapa y se repone cuando lo toque.
        let n = RAM_PAGINAS.load(Ordering::Acquire);
        let mut v = [0u64; dashos::MAX_GLOBO];
        let mut k = 0;
        let mut faltan = 0;
        for i in (0..n).filter(|&i| en_globo(i)) {
            v[k] = GLOBO_RAM + i * 4096;
            k += 1;
            if k == v.len() {
                faltan += k - reponer(&v);
                k = 0;
            }
        }
        faltan += k - reponer(&v[..k]);
        if faltan > 0 {
            avisar_sin_memoria(faltan);
        }
        ACTUAL.store(0, Ordering::Release);
    }
}

/// Dice a `sesiones` lo soltado (`SOLTADO`), para que mida el grupo.
fn decir_soltado(bytes: u64) {
    let ses = SESIONES.load(Ordering::Acquire);
    if ses == 0 {
        return;
    }
    let mut m = [0u8; 12];
    m[0..4].copy_from_slice(&s::SOLTADO.to_le_bytes());
    m[4..12].copy_from_slice(&bytes.to_le_bytes());
    let (lectura, suyo) = dashos::canal_crear();
    if dashos::canal_escribir(ses, &m, &[suyo]) != 0 {
        dashos::cerrar(suyo);
    }
    // La respuesta no hace falta: se cierra el lado de leer.
    dashos::cerrar(lectura);
}

/// El invitado está en marcha: a la prueba (una vez).
pub fn listo() {
    let p = PRESION.load(Ordering::Acquire);
    if p != 0 && !LISTO.swap(true, Ordering::AcqRel) {
        let _ = dashos::canal_escribir(p, b"caja-linux", &[]);
    }
}

/// Se apunta en `sesiones` para el aviso de memoria baja (`ESCUCHAR_MEMORIA`) y lo atiende en un hilo.
pub fn escuchar(sesiones: u32) {
    SESIONES.store(sesiones, Ordering::Release);
    let (lectura, escritura) = dashos::canal_crear();
    let mut m = [0u8; 4];
    m.copy_from_slice(&s::ESCUCHAR_MEMORIA.to_le_bytes());
    let (resp, suyo) = dashos::canal_crear();
    let r = if dashos::canal_escribir(sesiones, &m, &[suyo, escritura]) == 0 {
        let mut b = [0u8; 4];
        let (n, _, _) = dashos::canal_leer_plazo(resp, &mut b, &mut [], 5_000_000);
        if n == 4 { i32::from_le_bytes(b) as i64 } else { n }
    } else {
        dashos::cerrar(suyo);
        dashos::cerrar(escritura);
        -1
    };
    dashos::cerrar(resp);
    if r != 0 {
        println!("  [caja-linux] sesiones no le da el aviso de memoria baja ({})", r);
        dashos::cerrar(lectura);
        return;
    }
    let pila: &'static mut [u8] = Box::leak(alloc::vec![0u8; 32 * 1024].into_boxed_slice());
    if dashos::hilos::crear(hilo, lectura as u64, pila, 0) < 0 {
        println!("  [caja-linux] sin hilo para el aviso de memoria baja");
        return;
    }
    println!("  [caja-linux] escucha el aviso de memoria baja (globo de {} MB de RAM)", (RAM_PAGINAS.load(Ordering::Acquire) * 4096) >> 20);
}

/// El hilo del aviso: con memoria baja, el globo crece una cuarta parte de la RAM del invitado (hasta la mitad);
/// con memoria otra vez normal, se devuelve lo que quepa sin volver a bajar del 15 % libre (así no se avisa otra vez
/// en el acto). Como el kernel solo avisa al cambiar de nivel, con el globo lleno y memoria normal se mira cada
/// segundo cuánto hay libre (llamada 29, contadores 15 y 16), para devolver lo demás cuando lo haya.
fn hilo(lectura: u64) -> u64 {
    let mut b = [0u8; s::LARGO_SOLTAR];
    let mut nivel = 0;
    loop {
        let (n, _, _) = dashos::canal_leer_plazo(lectura as u32, &mut b, &mut [], 1_000_000);
        if n == dashos::E_CERRADO {
            return 0;
        }
        // Creciendo: que la vCPU 0 salga a sondear, y el globo pida cifras al invitado cuando toque.
        let creciendo = INICIAL.load(Ordering::Acquire) > 0;
        if creciendo && n == dashos::E_PLAZO {
            COMPARTIDO.avisar();
        }
        if n == s::LARGO_SOLTAR as i64 && u32::from_le_bytes(b[0..4].try_into().unwrap()) == s::TOPE_LINUX {
            poner_tope(u64::from_le_bytes(b[8..16].try_into().unwrap()));
            continue;
        }
        let (libres, total) = if n == s::LARGO_SOLTAR as i64 && u32::from_le_bytes(b[0..4].try_into().unwrap()) == s::SOLTAR {
            nivel = u32::from_le_bytes(b[4..8].try_into().unwrap());
            (u64::from_le_bytes(b[8..16].try_into().unwrap()), u64::from_le_bytes(b[16..24].try_into().unwrap()))
        } else if n == dashos::E_PLAZO && nivel == 0 && OBJETIVO.load(Ordering::Acquire) > 0 && !creciendo {
            (dashos::medir(15, 0).max(0) as u64, dashos::medir(16, 0).max(0) as u64)
        } else {
            continue;
        };
        if COMPARTIDO.vcpu0.load(Ordering::Acquire) == 0 || EN_PRUEBA.load(Ordering::Acquire) {
            continue;
        }
        let ram = RAM_PAGINAS.load(Ordering::Acquire);
        let antes = OBJETIVO.load(Ordering::Acquire) as u64;
        let objetivo = if nivel == 1 {
            (antes + ram / 4).min(ram / 2).max(antes)
        } else if creciendo {
            // Con memoria otra vez normal, el globo no baja solo: el invitado lo saca cuando lo necesita (sus cifras).
            antes
        } else {
            // Lo que se puede devolver sin bajar del 15 % de lo que había libre al arrancar.
            let sobra = libres.saturating_sub(total * 15 / 100) / 4096;
            antes.saturating_sub(sobra)
        };
        let objetivo = objetivo.max(minimo());
        if objetivo == antes || n == dashos::E_PLAZO && objetivo != 0 && antes - objetivo < ram / 16 {
            // Sin cambios (o, mirando cada segundo, poca cosa: se espera a poder devolver más de una vez).
            continue;
        }
        apuntar_aviso();
        INFORME.store(true, Ordering::Release);
        OBJETIVO.store(objetivo as u32, Ordering::Release);
        if nivel == 1 {
            println!("  [caja-linux] memoria baja: se pide al invitado un globo de {} MB (de {} MB de RAM)", (objetivo * 4096) >> 20, (ram * 4096) >> 20);
        } else {
            println!("  [caja-linux] memoria otra vez normal: el globo baja a {} MB", (objetivo * 4096) >> 20);
        }
        // Que la vCPU 0 salga a mirarlo: el aparato ve el objetivo nuevo y avisa al invitado.
        COMPARTIDO.avisar();
    }
}

/// El tope del usuario (`bytes`; 0, sin tope): el globo crece en el acto lo que haga falta para cumplirlo. Si sube, el
/// globo no baja solo: lo saca el invitado cuando lo necesita (sus cifras) o la regla de la memoria otra vez normal.
fn poner_tope(bytes: u64) {
    TOPE.store(bytes / 4096, Ordering::Release);
    let ram = RAM_PAGINAS.load(Ordering::Acquire);
    let antes = OBJETIVO.load(Ordering::Acquire) as u64;
    let nuevo = antes.max(minimo());
    if bytes == 0 || bytes / 4096 >= ram {
        println!("  [caja-linux] globo: sin tope (el invitado puede llegar a sus {} MB)", (ram * 4096) >> 20);
    } else {
        println!("  [caja-linux] globo: tope de {} MB para el invitado (de sus {} MB)", bytes >> 20, (ram * 4096) >> 20);
    }
    if nuevo == antes || COMPARTIDO.vcpu0.load(Ordering::Acquire) == 0 || EN_PRUEBA.load(Ordering::Acquire) {
        return;
    }
    apuntar_aviso();
    INFORME.store(true, Ordering::Release);
    OBJETIVO.store(nuevo as u32, Ordering::Release);
    COMPARTIDO.avisar();
}

/// La prueba del globo (`DASHOS_CAJA_GLOBO_PRUEBA` al compilar la caja): `PRUEBA_S` segundos después de arrancar, pide
/// al invitado un globo de `PRUEBA_MB` MB, como con memoria baja; cuando lo da (o al minuto), dice cuánta memoria libre
/// ganó DashOS, y lo vacía otra vez.
pub fn probar() {
    let pila: &'static mut [u8] = Box::leak(alloc::vec![0u8; 16 * 1024].into_boxed_slice());
    if dashos::hilos::crear(hilo_prueba, 0, pila, 0) < 0 {
        println!("  [caja-linux] globo: sin hilo para la prueba");
    }
}

const PRUEBA_S: u64 = 90;
const PRUEBA_MB: u64 = 64;

/// Espera hasta `segundos` a que el invitado diga que tiene `paginas` en el globo.
fn esperar_actual(paginas: u32, segundos: u64) -> bool {
    for _ in 0..segundos * 10 {
        if ACTUAL.load(Ordering::Acquire) == paginas {
            return true;
        }
        dashos::dormir_us(100_000);
    }
    false
}

fn hilo_prueba(_: u64) -> u64 {
    dashos::dormir_us(PRUEBA_S * 1_000_000);
    if COMPARTIDO.vcpu0.load(Ordering::Acquire) == 0 {
        println!("  [caja-linux] globo, prueba: sin máquina");
        return 0;
    }
    EN_PRUEBA.store(true, Ordering::Release);
    let paginas = (PRUEBA_MB << 20) / 4096;
    let libres_antes = dashos::medir(15, 0).max(0) as u64;
    apuntar_aviso();
    INFORME.store(true, Ordering::Release);
    OBJETIVO.store(paginas as u32, Ordering::Release);
    println!("  [caja-linux] globo, prueba: se pide al invitado un globo de {} MB", PRUEBA_MB);
    COMPARTIDO.avisar();
    let dado = esperar_actual(paginas as u32, 60);
    let libres_despues = dashos::medir(15, 0).max(0) as u64;
    println!(
        "  [caja-linux] globo, prueba: {}; {} páginas soltadas; DashOS tiene {} MB libres más",
        if dado { "el invitado lo dio" } else { "el invitado no lo dio en un minuto" },
        SOLTADAS.load(Ordering::Acquire) - SOLTADAS_AL_AVISO.load(Ordering::Acquire),
        (libres_despues.saturating_sub(libres_antes)) >> 20
    );
    dashos::dormir_us(5_000_000);
    INFORME.store(true, Ordering::Release);
    OBJETIVO.store(0, Ordering::Release);
    COMPARTIDO.avisar();
    let vacio = esperar_actual(0, 60);
    EN_PRUEBA.store(false, Ordering::Release);
    println!(
        "  [caja-linux] globo, prueba: {} ({} páginas repuestas)",
        if vacio { "vacío otra vez" } else { "el invitado no lo vació en un minuto" },
        REPUESTAS.load(Ordering::Acquire)
    );
    0
}
