//! M7 (`docs/CHIPS_LOOP.md`): la ROM de la máquina entera elegida en Ajustes. Al arrancar, `caja-maquina`
//! (`maquina_comun.c`, `cargar_rom`) pregunta aquí antes de tomar la ROM de AROS de la imagen (la llave "rom-amiga").
//!
//! Lee `ENVARC:Amiga/machine` (`usuario/src/rom_amiga.rs`; S53: si no está, el de antes, `Amiga/maquina`) por el
//! servicio de archivos y, si dice
//! `kickstart = <camino>`, abre ese fichero, mira que mida 256 KB, 512 KB o 1 MB y lo lee tal cual en la memoria del
//! Amiga (no lo mira por dentro: `AGENTS.md`, regla 2). Sin ajuste, con uno que no se entiende, o si el fichero ya no
//! está o no mide lo que una ROM, la de AROS, y lo dice.
//!
//! Sus nombres (provisional, como `FICHAS` de `inicio`): a `caja-maquina` la lanza `inicio`, no `sesiones`, así que
//! no tiene tabla de nombres de una sesión. Se usa una fija: `SYS:` es su raíz 1 (el disco, solo para leer), `Home:` su
//! raíz 0 (su cajón, `Estado/Servicios/caja-maquina`: la lanza el kernel antes de que entre nadie, así que no tiene el
//! `Home:` de una persona; S44, parte 2) y `ENVARC:` es `Home:Prefs/Env-Archive` sobre `SYS:Prefs/Env-Archive` (lo de
//! fábrica), como en una sesión (`dashos::asignaciones::DE_SESION`).

use alloc::string::String;
use alloc::vec::Vec;
use dashos::asignaciones::{self as asig, Fs, Resp, Tabla};
use dashos::protocolo::archivos as a;

#[path = "../../../usuario/src/rom_amiga.rs"]
mod rom_amiga;

/// Dónde se proyecta la ventana del servicio de archivos: libre en `caja-maquina` (la máquina usa 0x6_0000_0000, la
/// ventana del compositor 0x5_0000_0000 y las llaves de datos 0x7_0000_0000). Se quita al acabar.
const VA: usize = 0x0000_0004_0000_0000;

const TABLA: &[u8] = b"*SYS=@1\n*Home=@0\nENVARC=Home:Prefs/Env-Archive,SYS:Prefs/Env-Archive\n";

struct Sesion {
    canal: u32,
    lectura: u32,
}

impl Sesion {
    fn abrir(canal: u32) -> Option<Sesion> {
        let (lectura, suyo) = dashos::canal_crear();
        let mut cab = [0u8; a::CABECERA];
        cab[0..4].copy_from_slice(&a::SESION.to_le_bytes());
        let mut r = [0u8; 32];
        let mut ll = [0u32; 1];
        let (n, k, _) = if dashos::canal_escribir(canal, &cab, &[suyo]) == 0 {
            dashos::canal_leer_plazo(lectura, &mut r, &mut ll, 5_000_000)
        } else {
            dashos::cerrar(suyo);
            (-1, 0, 0)
        };
        let tam = u64::from_le_bytes(r[8..16].try_into().unwrap()) as usize;
        if n != 32 || k != 1 || i32::from_le_bytes(r[0..4].try_into().unwrap()) != a::BIEN || tam < a::VENTANA
            || dashos::memoria_proyectar(ll[0], VA, false) != 0
        {
            if k == 1 {
                dashos::cerrar(ll[0]);
            }
            dashos::cerrar(lectura);
            return None;
        }
        dashos::cerrar(ll[0]);
        Some(Sesion { canal, lectura })
    }
}

impl Fs for Sesion {
    fn pedir(&mut self, orden: u32, asa: u32, x: u64, y: u64, nombre: &[u8]) -> Resp {
        let mut p = [0u8; 32 + 256];
        let n = nombre.len().min(256);
        p[0..4].copy_from_slice(&orden.to_le_bytes());
        p[4..8].copy_from_slice(&asa.to_le_bytes());
        p[8..16].copy_from_slice(&x.to_le_bytes());
        p[16..24].copy_from_slice(&y.to_le_bytes());
        p[24..28].copy_from_slice(&(n as u32).to_le_bytes());
        p[32..32 + n].copy_from_slice(&nombre[..n]);
        let mut r = [0u8; 32];
        if dashos::canal_escribir(self.canal, &p[..32 + n], &[]) != 0
            || dashos::canal_leer_plazo(self.lectura, &mut r, &mut [], 5_000_000).0 != 32
        {
            return Resp { e: -1, ..Resp::default() };
        }
        let u = |i: usize| u64::from_le_bytes(r[i..i + 8].try_into().unwrap());
        Resp { e: i32::from_le_bytes(r[0..4].try_into().unwrap()), asa: u32::from_le_bytes(r[4..8].try_into().unwrap()), a: u(8), b: u(16), c: u(24) }
    }

    fn ventana(&self) -> &[u8] {
        // SAFETY: proyectada en `abrir` (solo para leer, `a::VENTANA` bytes por lo menos) y quitada en `drop`.
        unsafe { core::slice::from_raw_parts(VA as *const u8, a::VENTANA) }
    }
}

impl Drop for Sesion {
    fn drop(&mut self) {
        dashos::memoria_quitar(VA);
        dashos::cerrar(self.lectura);
    }
}

/// Lee la asa `asa` (de `largo` bytes) entera en `destino`. `Err` con el estado.
fn leer(s: &mut Sesion, asa: u32, largo: usize, destino: &mut [u8]) -> Result<(), i32> {
    let mut van = 0usize;
    while van < largo {
        let cuanto = (largo - van).min(a::VENTANA);
        let r = s.pedir(a::LEER, asa, van as u64, cuanto as u64, b"");
        if r.e != a::BIEN || r.a == 0 {
            return Err(if r.e != a::BIEN { r.e } else { a::NO_EXISTE });
        }
        let n = (r.a as usize).min(cuanto);
        destino[van..van + n].copy_from_slice(&s.ventana()[..n]);
        van += n;
    }
    Ok(())
}

/// Lo que sale de mirar el ajuste: la ROM leída (su largo y su camino) o la de AROS, con el porqué.
enum Fin {
    Rom(usize, String),
    Aros(String),
}

fn mirar(destino: &mut [u8]) -> Fin {
    let Some(canal) = dashos::llaves::buscar("archivos") else {
        return Fin::Aros(String::from("sin el servicio de archivos (no tiene el canal \"archivos\"): la ROM de AROS"));
    };
    let Some(mut s) = Sesion::abrir(canal) else {
        return Fin::Aros(String::from("el servicio de archivos no le abre sesión: la ROM de AROS"));
    };
    let tabla = Tabla::desde(TABLA).expect("la tabla fija vale");
    let mut ajuste = alloc::format!("ENVARC:{}", rom_amiga::FICHERO);
    let mut abierto = asig::abrir(&mut s, &tabla, ajuste.as_bytes());
    // S53, paso 4: `ENVARC:` no pasa por la traducción de lo guardado (esa va a `ENV:`); sin el nuevo, el de antes, que
    // tiene la misma clave.
    if matches!(&abierto, Err(e) if *e == a::NO_EXISTE) {
        let antes = alloc::format!("ENVARC:{}", rom_amiga::FICHERO_ANTES);
        let otro = asig::abrir(&mut s, &tabla, antes.as_bytes());
        if !matches!(&otro, Err(e) if *e == a::NO_EXISTE) {
            ajuste = antes;
            abierto = otro;
        }
    }
    // El ajuste: como mucho lo de un fichero de ajustes.
    let texto = match abierto {
        Ok((r, _)) => {
            let largo = r.a as usize;
            let mut b = Vec::new();
            let leido = if largo > kit::idioma::texto::MAX_FICHERO { Err(a::LLENO) } else {
                b.resize(largo, 0);
                leer(&mut s, r.asa, largo, &mut b)
            };
            s.pedir(a::CERRAR, r.asa, 0, 0, b"");
            if let Err(e) = leido {
                return Fin::Aros(alloc::format!("{}: no se deja leer ({}): la ROM de AROS", ajuste, e));
            }
            b
        }
        Err(e) if e == a::NO_EXISTE => return Fin::Aros(alloc::format!("sin ROM elegida en Ajustes (no hay {}): la ROM de AROS", ajuste)),
        Err(e) => return Fin::Aros(alloc::format!("{}: no se deja leer ({}): la ROM de AROS", ajuste, e)),
    };
    let Ok(x) = kit::idioma::texto::Ajustes::leer(&texto) else {
        return Fin::Aros(alloc::format!("{}: no es texto: la ROM de AROS", ajuste));
    };
    let pares: Vec<(String, String)> = x.todos().map(|(c, v)| (String::from(c), String::from(v))).collect();
    let (eleccion, problemas) = rom_amiga::de_pares(pares.iter().map(|(c, v)| (c.as_str(), v.as_str())));
    // Lo que no se entendió, delante de lo que se dice al final.
    let avisos: String = problemas.iter().map(|p| alloc::format!("{}: {}; ", ajuste, p.texto())).collect();
    let camino = match eleccion {
        rom_amiga::Eleccion::Aros => return Fin::Aros(alloc::format!("{}{} no elige ROM: la ROM de AROS", avisos, ajuste)),
        rom_amiga::Eleccion::Rom(c) => c,
    };
    let (r, _) = match asig::abrir(&mut s, &tabla, camino.as_bytes()) {
        Ok(x) => x,
        Err(e) if e == a::NO_EXISTE => return Fin::Aros(alloc::format!("la ROM elegida en Ajustes, {}, ya no está: la ROM de AROS", camino)),
        Err(e) => return Fin::Aros(alloc::format!("la ROM elegida en Ajustes, {}, no se deja abrir ({}): la ROM de AROS", camino, e)),
    };
    let tipo = ((r.c >> 16) & 0xff) as u8;
    let largo = r.a;
    let fin = if tipo != a::FICHERO {
        Fin::Aros(alloc::format!("la ROM elegida en Ajustes, {}, no es un fichero: la ROM de AROS", camino))
    } else if !rom_amiga::largo_valido(largo) || largo as usize > destino.len() {
        Fin::Aros(alloc::format!("la ROM elegida en Ajustes, {}, mide {}, y una ROM mide 256 KB, 512 KB o 1 MB: la ROM de AROS", camino, rom_amiga::tamano_visible(largo)))
    } else {
        match leer(&mut s, r.asa, largo as usize, destino) {
            Ok(()) => Fin::Rom(largo as usize, camino),
            Err(e) => Fin::Aros(alloc::format!("la ROM elegida en Ajustes, {}, no se deja leer ({}): la ROM de AROS", camino, e)),
        }
    };
    s.pedir(a::CERRAR, r.asa, 0, 0, b"");
    fin
}

/// Copia `t` a `d` (hasta `max` - 1 bytes, sin partir una letra) con un 0 detrás.
fn a_c(t: &str, d: *mut u8, max: usize) {
    if d.is_null() || max == 0 {
        return;
    }
    let mut n = t.len().min(max - 1);
    while !t.is_char_boundary(n) {
        n -= 1;
    }
    // SAFETY: quien llama da `max` bytes en `d`.
    let d = unsafe { core::slice::from_raw_parts_mut(d, max) };
    d[..n].copy_from_slice(&t.as_bytes()[..n]);
    d[n] = 0;
}

/// La ROM elegida en Ajustes, leída en `destino` (`max` bytes). Devuelve su largo (y su camino en `camino`), o 0 si
/// va la de AROS; en `mensaje`, lo que se dice en los dos casos.
///
/// # Safety
/// `destino`, `camino` y `mensaje` apuntan a `max`, `max_camino` y `max_mensaje` bytes que se pueden escribir.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn caja_maquina_rom_ajuste(destino: *mut u8, max: usize, camino: *mut u8, max_camino: usize, mensaje: *mut u8, max_mensaje: usize) -> i64 {
    // SAFETY: lo de arriba.
    let destino = unsafe { core::slice::from_raw_parts_mut(destino, max) };
    match mirar(destino) {
        Fin::Rom(largo, c) => {
            a_c(&c, camino, max_camino);
            a_c(&alloc::format!("la ROM elegida en Ajustes: {} ({})", c, rom_amiga::tamano_visible(largo as u64)), mensaje, max_mensaje);
            largo as i64
        }
        Fin::Aros(porque) => {
            a_c("", camino, max_camino);
            a_c(&porque, mensaje, max_mensaje);
            0
        }
    }
}
