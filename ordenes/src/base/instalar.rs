//! `install`: el instalador de DashOS desde el Shell (S32), lo mismo que la ventana "Instalar DashOS". Solo hay
//! instalador en vivo (arrancado del pendrive); el trabajo lo hace el servicio `instalador`. Opciones al estilo GNU
//! (S54): `install --help`.
//!
//! - `install`: los discos del ordenador y lo que tienen (Windows, Linux, la partición de arranque EFI...), y lo que
//!   no se toca y por qué.
//! - `install nvme0 free-space` (o `whole-disk`, `reinstall`, `shrink 3`): el plan, con el dibujo del disco antes y
//!   después. No escribe nada. Se puede guardar: `install nvme0 free-space >RAM:plan`. Los modos de antes, en
//!   castellano (`hueco`, `disco-entero`, `reinstalar`, `encoger`), siguen valiendo: son los que entiende el servicio.
//!   En la Raspberry Pi 5, junto a Linux, arranca Linux por omisión y DashOS una vez con `sudo reboot "0 tryboot"`
//!   desde Linux; con `--dashos-first` (`install nvme0 shrink 2 --dashos-first`), al revés.
//! - `install --plan RAM:plan` (`-p`): aplica ese plan (que no haya cambiado el disco desde que se hizo). Antes, la
//!   ventana del sistema enseña "Instalar DashOS con el plan N" y pide la contraseña de un administrador (S6b): una sola
//!   pregunta. Escribe el registro de lo hecho.

use crate::{di, Orden};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use dashos::protocolo::sesiones as s;

const VA_TEXTO: usize = 0x47_0000_0000;
const MAX_TEXTO: usize = 64 * 1024;
const VER: u32 = 1;
const PLAN: u32 = 2;
const INSTALAR: u32 = 3;
/// Instalar puede tardar (copiar el sistema, crecerlo): diez minutos.
const PLAZO_US: u64 = 600_000_000;

/// La llave del servicio `instalador`, pedida a `sesiones`.
fn servicio(o: &mut Orden) -> Option<u32> {
    let nombre = b"instalador";
    let mut p = [0u8; 32];
    p[0..4].copy_from_slice(&s::SERVICIO.to_le_bytes());
    p[4..8].copy_from_slice(&(nombre.len() as u32).to_le_bytes());
    p[12..12 + nombre.len()].copy_from_slice(nombre);
    let (lectura, suyo) = dashos::canal_crear();
    let mut r = [0u8; 4];
    let mut ll = [0u32; 1];
    let (n, k, _) = if dashos::canal_escribir(crate::SESIONES, &p[..12 + nombre.len()], &[suyo]) == 0 {
        dashos::canal_leer_plazo(lectura, &mut r, &mut ll, 130_000_000)
    } else {
        (-1, 0, 0)
    };
    dashos::cerrar(lectura);
    if n != 4 || k != 1 {
        di!(o, "{}\n", crate::tr(234, "No installer: it is only there when DashOS starts from the USB stick (live)."));
        return None;
    }
    Some(ll[0])
}

/// Una orden al instalador con `entrada`: (estado, texto de salida).
fn pedir(llave: u32, orden: u32, entrada: &str, plazo: u64) -> Option<(i32, String)> {
    let m = dashos::memoria_crear(MAX_TEXTO);
    if (m as i32) <= 0 || dashos::memoria_proyectar(m, VA_TEXTO, true) != 0 {
        return None;
    }
    let n = entrada.len().min(MAX_TEXTO);
    // SAFETY: recién proyectada aquí con `MAX_TEXTO` bytes.
    unsafe { core::slice::from_raw_parts_mut(VA_TEXTO as *mut u8, n) }.copy_from_slice(&entrada.as_bytes()[..n]);
    let copia = dashos::llave_duplicar(m, dashos::LEER | dashos::ESCRIBIR | dashos::TRANSFERIR, 0);
    let (lectura, suyo) = dashos::canal_crear();
    let mut p = [0u8; 8];
    p[0..4].copy_from_slice(&orden.to_le_bytes());
    p[4..8].copy_from_slice(&(n as u32).to_le_bytes());
    let mut r = [0u8; 8];
    let res = if copia > 0 && dashos::canal_escribir(llave, &p, &[suyo, copia as u32]) == 0 {
        let (k, _, _) = dashos::canal_leer_plazo(lectura, &mut r, &mut [], plazo);
        (k == 8).then(|| {
            let estado = i32::from_le_bytes(r[0..4].try_into().unwrap());
            let largo = (u32::from_le_bytes(r[4..8].try_into().unwrap()) as usize).min(MAX_TEXTO);
            // SAFETY: sigue proyectada; el servicio ya escribió (contestó después).
            let t = unsafe { core::slice::from_raw_parts(VA_TEXTO as *const u8, largo) };
            (estado, String::from_utf8_lossy(t).into_owned())
        })
    } else {
        None
    };
    dashos::cerrar(lectura);
    dashos::memoria_quitar(VA_TEXTO);
    dashos::cerrar(m);
    res
}

/// Los modos en inglés (S53, S54), en la palabra que entiende el servicio `instalador`; lo demás, tal cual.
fn modo_del_servicio(m: &str) -> &str {
    match m.to_ascii_lowercase().as_str() {
        "free-space" => "hueco",
        "whole-disk" => "disco-entero",
        "reinstall" => "reinstalar",
        "shrink" => "encoger",
        _ => m,
    }
}

/// El número del plan para la tanda: su CRC-32 (el instalador hace lo mismo y solo aplica el plan autorizado).
pub fn numero_del_plan(texto: &str) -> u32 {
    let mut c = !0u32;
    for &b in texto.as_bytes() {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
        }
    }
    !c
}

pub fn principal(o: &mut Orden) -> u64 {
    let t = &shell::ordenes::INSTALAR;
    let l = o.opciones(t);
    let plan = l.valor("plan").map(String::from);
    let disco = l.args.first().cloned();
    // El modo, en la palabra que entiende el servicio (los de antes, en castellano, también valen).
    let modo: Vec<String> = l.args.iter().skip(1).map(|m| String::from(modo_del_servicio(m))).collect();
    let primero = l.si("dashos-first") || modo.last().is_some_and(|m| m.eq_ignore_ascii_case("dashos-primero"));
    let modo: Vec<String> = modo.into_iter().filter(|m| !m.eq_ignore_ascii_case("dashos-primero")).collect();
    if plan.is_some() && disco.is_some() {
        o.mal_uso(t, format_args!("{}", crate::tr(441, "--plan goes alone, without a disk")));
    }
    let Some(llave) = servicio(o) else { return o.fin(shell::RC_ERROR) };
    let r = if let Some(f) = plan {
        let texto = match o.s.leer_entero(&f, MAX_TEXTO) {
            Ok(b) => String::from_utf8_lossy(&b).into_owned(),
            Err(e) => {
                o.error_de(e, &f);
                return o.fin(shell::RC_ERROR);
            }
        };
        let n = numero_del_plan(&texto);
        di!(o, "{}\n", crate::trf(235, "Asking an administrator to confirm installing with plan {} ...", &[&n]));
        match crate::base::administrar::pedir_tanda(format!("install-system {}\n", n).as_bytes()) {
            Some(r) if r.estado == 0 => {}
            Some(r) => {
                di!(o, "{}\n", crate::trf(236, "Not installing: not confirmed ({}).", &[&r.estado]));
                return o.fin(shell::RC_ERROR);
            }
            None => {
                di!(o, "{}\n", crate::tr(237, "Not installing: sesiones is not answering."));
                return o.fin(shell::RC_ERROR);
            }
        }
        di!(o, "{}\n", crate::tr(238, "Installing (do not turn off the computer) ..."));
        pedir(llave, INSTALAR, &texto, PLAZO_US)
    } else if let Some(d) = disco {
        if modo.is_empty() {
            o.mal_uso(t, format_args!("{}", crate::tr(442, "missing what to do: free-space, whole-disk, reinstall or shrink <partition>")));
        }
        pedir(llave, PLAN, &format!("disco {}\npedido {}\n{}", d, modo.join(" "), if primero { "defecto dashos\n" } else { "" }), 30_000_000)
    } else {
        pedir(llave, VER, "", 30_000_000)
    };
    dashos::cerrar(llave);
    match r {
        Some((0, t)) => {
            // Sin las líneas "#=" (el sitio exacto de cada partición, para la ventana; el plan las ignora al leerlo).
            for l in t.lines().filter(|l| !l.starts_with("#=")) {
                di!(o, "{}\n", l);
            }
            o.fin(shell::RC_BIEN)
        }
        Some((_, t)) => {
            di!(o, "{}\n", crate::trf(240, "No: {}", &[&t]));
            o.fin(shell::RC_ERROR)
        }
        None => {
            di!(o, "{}\n", crate::tr(241, "The installer is not answering."));
            o.fin(shell::RC_ERROR)
        }
    }
}
