//! `Admin`: una tanda de acciones de administrador (S6, S6b y S36, decisión 1 del 2026-11-16: "una tanda es una
//! acción"). La ventana del sistema (`guardian`) enseña la lista entera, en llano, y pide la contraseña de un
//! administrador una vez; se hacen solo las de la lista, en orden, y se para en la primera que falle.
//!
//! `admin check "kill 65540" log`, o `admin --file plan.txt` (una acción por línea; S54, opciones al estilo GNU: `-f`,
//! `--help`). Las acciones
//! son las de la lista cerrada de S6b que existen hoy: `comprobar` (el disco), `matar <proceso>` (de otra persona o del
//! sistema) y `registro` (leer el de todos, mientras viva la orden). Lo que no es de administrador no se enseña ni se
//! hace: ni esa ni ninguna de la lista.

use crate::{di, Orden};
use alloc::string::String;
use dashos::protocolo::sesiones as s;
use dashos::tanda;

/// Dónde se pone la lista para mandarla (una memoria que se da a `sesiones`, solo para leer).
const VA_LISTA: usize = 0x46_0000_0000;
/// Lo que tarda el usuario en contestar (la ventana espera dos minutos) y lo que tardan las acciones (comprobar el
/// disco, hasta 20 s; las de Paq, hasta 15 minutos: `sesiones_paq::PLAZO_US`, la imagen de `SYS:` de Paq-sistema).
const PLAZO_US: u64 = 1_080_000_000;

/// Manda la tanda `lista` a `sesiones` y espera su respuesta. `None` si no contesta.
pub fn pedir_tanda(lista: &[u8]) -> Option<tanda::Resultado> {
    let mem = dashos::memoria_crear(lista.len().max(1));
    if (mem as i32) <= 0 {
        return None;
    }
    if dashos::memoria_proyectar(mem, VA_LISTA, true) != 0 {
        dashos::cerrar(mem);
        return None;
    }
    // SAFETY: recién proyectada aquí con al menos `lista.len()` bytes; se quita en la línea siguiente.
    unsafe { core::slice::from_raw_parts_mut(VA_LISTA as *mut u8, lista.len()) }.copy_from_slice(lista);
    dashos::memoria_quitar(VA_LISTA);
    let (lectura, suyo) = dashos::canal_crear();
    let mut m = [0u8; 8];
    m[0..4].copy_from_slice(&s::TANDA.to_le_bytes());
    m[4..8].copy_from_slice(&(lista.len() as u32).to_le_bytes());
    let r = if dashos::canal_escribir(crate::SESIONES, &m, &[suyo, mem]) == 0 {
        let mut r = [0u8; 256];
        let (n, _, _) = dashos::canal_leer_plazo(lectura, &mut r, &mut [], PLAZO_US);
        if n > 0 { tanda::Resultado::de_bytes(&r[..n as usize]) } else { None }
    } else {
        dashos::cerrar(suyo);
        dashos::cerrar(mem);
        None
    };
    dashos::cerrar(lectura);
    r
}

/// Lo que dice un estado de `sesiones` o de una acción.
fn que_paso(e: i32) -> &'static str {
    match e {
        0 => crate::tr(152, "done"),
        s::NO_EXISTE => crate::tr(26, "not found"),
        s::PROTEGIDO => crate::tr(102, "not confirmed with an administrator password"),
        s::OCUPADO => crate::tr(153, "it already has another batch waiting"),
        tanda::NO_HECHA => crate::tr(154, "not done"),
        // Rama `cuentas`: lo que dice `cuentas::Fallo` (una cuenta repetida, la propia, el último administrador...).
        e => match dashos::cuentas::Fallo::de_estado(e) {
            Some(f) => f.texto(),
            None => crate::texto_error(e),
        },
    }
}

pub fn principal(o: &mut Orden) -> u64 {
    let l = o.opciones(&shell::ordenes::ADMINISTRAR);
    let mut lista = String::new();
    if let Some(desde) = l.valor("file") {
        match o.s.leer_entero(desde, tanda::MAX_TEXTO + 1) {
            Ok(b) => lista.push_str(&String::from_utf8_lossy(&b)),
            Err(e) => {
                o.error_de(e, desde);
                return o.fin(shell::RC_ERROR);
            }
        }
    }
    for a in &l.args {
        if !lista.is_empty() && !lista.ends_with('\n') {
            lista.push('\n');
        }
        lista.push_str(a);
    }
    // Se lee aquí también, para decir en llano qué se pide y qué no vale sin molestar a nadie; `sesiones` la vuelve a
    // leer (esta lectura no le vale de nada a la seguridad).
    let mut acciones = [tanda::Accion::default(); tanda::MAX_ACCIONES];
    let n = match tanda::leer(lista.as_bytes(), &mut acciones) {
        Ok(n) => n,
        Err(mala) => {
            o.error(format_args!("{}", crate::trf(155, "nothing requested: {}", &[&mala])));
            return o.fin(shell::RC_ERROR);
        }
    };
    di!(o, "{}\n", if n == 1 { crate::tr(156, "Asking for an administrator password in the system window for 1 action...").into() } else { crate::trf(157, "Asking for an administrator password in the system window for {} actions...", &[&n]) });
    o.vaciar();
    let Some(r) = pedir_tanda(lista.as_bytes()) else {
        o.error(format_args!("{}", crate::tr(99, "sesiones is not answering")));
        return o.fin(shell::RC_ERROR);
    };
    if r.total == 0 || r.hechas == 0 && r.parada == 0 {
        o.error(format_args!("{}", crate::trf(158, "none done: {}", &[&(que_paso(r.estado))])));
        return o.fin(shell::RC_ERROR);
    }
    for (i, a) in acciones[..n].iter().enumerate() {
        let (e, dato) = r.de_cada[i];
        let frase = tanda::Frase::nueva(*a, "", "").traducida(crate::tr);
        match e {
            0 if a.nombre() == "check" && dato == 0 => di!(o, "{}. {}\n", i + 1, crate::trf(159, "{}: done, no problems", &[&frase])),
            0 if a.nombre() == "check" => di!(o, "{}. {}\n", i + 1, crate::trf(160, "{}: done, {} problems", &[&frase, &dato])),
            0 => di!(o, "{}. {}\n", i + 1, crate::trf(161, "{}: done", &[&frase])),
            e => di!(o, "{}. {}: {}\n", i + 1, frase, que_paso(e)),
        }
    }
    if r.estado == 0 {
        di!(o, "{}\n", crate::trf(162, "All {} done.", &[&r.hechas]));
        o.fin(shell::RC_BIEN)
    } else {
        o.error(format_args!("{}", crate::trf(163, "stopped at number {}: {}; {} done, {} not done", &[&r.parada, &(que_paso(r.estado)), &r.hechas, &(r.total - r.hechas - 1)])));
        o.fin(shell::RC_ERROR)
    }
}
