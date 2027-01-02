//! `Admin`: una tanda de acciones de administrador (S6, S6b y S36, decisión 1 del 2026-11-16: "una tanda es una
//! acción"). La ventana del sistema (`guardian`) enseña la lista entera, en llano, y pide la contraseña de un
//! administrador una vez; se hacen solo las de la lista, en orden, y se para en la primera que falle.
//!
//! `admin check "kill 65540" log`, o `admin --file plan.txt` (una acción por línea; S54, opciones al estilo GNU: `-f`,
//! `--help`). Las acciones
//! son las de la lista cerrada de `dashos::tanda`: `check` (el disco), `repair-plan` y `repair <plan>` (dar por perdidos los
//! sectores que el disco no devuelve), `kill <proceso>` (de otra persona o del sistema), `log` (leer el de todos, mientras
//! viva la orden)... Lo que no es de administrador no se enseña ni se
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

/// Dónde se ve la lista que traen las de reparar, y lo más que mide.
const VA_PERDIDAS: usize = 0x46_1000_0000;

/// Manda la tanda `lista` a `sesiones` y espera su respuesta. `None` si no contesta.
pub fn pedir_tanda(lista: &[u8]) -> Option<tanda::Resultado> {
    pedir_tanda_con_lista(lista).map(|r| r.0)
}

/// Como `pedir_tanda`, con la lista que traen las de reparar (`dashos::protocolo::archivos::REPARAR`), si la hay.
fn pedir_tanda_con_lista(lista: &[u8]) -> Option<(tanda::Resultado, Option<String>)> {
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
    let r = if dashos::canal_pedir(crate::SESIONES, &m, &[suyo, mem]) == 0 {
        let mut r = [0u8; 256];
        let mut ll = [0u32; 1];
        let (n, k, _) = dashos::canal_leer_plazo(lectura, &mut r, &mut ll, PLAZO_US);
        let texto = if n > 0 && k > 0 { leer_lista(ll[0]) } else { None };
        if n > 0 { tanda::Resultado::de_bytes(&r[..n as usize]).map(|r| (r, texto)) } else { None }
    } else {
        dashos::cerrar(suyo);
        dashos::cerrar(mem);
        None
    };
    dashos::cerrar(lectura);
    r
}

/// El texto de la memoria `llave` (su largo, u32, y detrás el texto), que se cierra.
fn leer_lista(llave: u32) -> Option<String> {
    use dashos::protocolo::comprobar::MAX_LISTA;
    let mut texto = None;
    if dashos::memoria_proyectar(llave, VA_PERDIDAS, false) == 0 {
        // SAFETY: recién proyectada aquí, solo para leer; una memoria tiene al menos una página.
        let largo = unsafe { core::ptr::read_volatile(VA_PERDIDAS as *const u32) } as usize;
        let cabe = usize::try_from(dashos::memoria_tamano(llave)).unwrap_or(0).min(MAX_LISTA);
        if largo + 4 <= cabe {
            // SAFETY: dentro de lo que mide la memoria.
            let b = unsafe { core::slice::from_raw_parts((VA_PERDIDAS + 4) as *const u8, largo) };
            texto = Some(String::from_utf8_lossy(b).into_owned());
        }
        dashos::memoria_quitar(VA_PERDIDAS);
    }
    dashos::cerrar(llave);
    texto
}

/// Enseña la lista de `repair-plan` y `repair`: lo que se pierde (o se perdió) y lo que no se puede arreglar.
fn ensenar_lista(o: &mut Orden, lista: &str) {
    let (mut dichas, mut total) = (0, 0);
    for l in lista.lines() {
        let mut p = l.split('\t');
        let (que, uno, dos) = (p.next().unwrap_or(""), p.next().unwrap_or(""), p.next().unwrap_or(""));
        let donde = if uno.is_empty() { String::from(dos) } else { alloc::format!("{uno}:{dos}") };
        let frase = match que {
            "sectors" => crate::trf(2183, "Sectors the disk cannot read: {}", &[&uno]),
            "moved" if uno == "0" => continue,
            "moved" => crate::trf(2184, "Files and drawers that lose their place and go to the drawer \"Perdidos\": {}", &[&uno]),
            "left" => crate::trf(2185, "This cannot be repaired: {}", &[&uno]),
            _ => {
                total += 1;
                if total > MAX_PERDIDAS {
                    continue;
                }
                dichas += 1;
                match que {
                    "gone" => crate::trf(2186, "Lost: {}", &[&donde]),
                    "names" => crate::trf(2187, "Lost, the names of what is in {}", &[&donde]),
                    "part" => crate::trf(2188, "Lost, a part of {}", &[&donde]),
                    "attributes" => crate::trf(2189, "Lost, the comment and the attributes of {}", &[&donde]),
                    "snapshot" if dos.is_empty() => crate::tr(2190, "Lost: all the snapshots").into(),
                    "snapshot" => crate::trf(2191, "Lost: the snapshot {}", &[&donde]),
                    _ => crate::tr(2192, "Lost: files whose names cannot be read either").into(),
                }
            }
        };
        di!(o, "   {}\n", frase);
    }
    if total > dichas {
        di!(o, "   {}\n", crate::trf(2193, "And {} more.", &[&(total - dichas)]));
    }
}

/// Lo que dice el estado de la acción `nombre`. Las del disco traen los de `archivos`, que tienen otros números.
fn que_paso_con(nombre: &str, e: i32) -> &'static str {
    use dashos::protocolo::archivos::NO_EXISTE;
    match nombre {
        _ if e == tanda::NO_HECHA => que_paso(e),
        "repair" if e == NO_EXISTE => crate::tr(2198, "that is not the plan any more, ask for another with repair-plan"),
        "check" | "repair" | "repair-plan" => crate::texto_error(e),
        _ => que_paso(e),
    }
}

/// Las pérdidas que se enseñan, una por línea.
const MAX_PERDIDAS: usize = 200;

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
    let Some((r, perdidas)) = pedir_tanda_con_lista(lista.as_bytes()) else {
        o.error(format_args!("{}", crate::tr(99, "sesiones is not answering")));
        return o.fin(shell::RC_ERROR);
    };
    // La lista es de la última de reparar que se hizo.
    let ultima = acciones[..n].iter().zip(&r.de_cada).rposition(|(a, d)| tanda::es_de_reparar(a.nombre()) && d.0 == 0);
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
            0 if tanda::es_de_reparar(a.nombre()) => {
                let plan = a.nombre() == "repair-plan";
                di!(o, "{}. {}\n", i + 1, match (plan, dato) {
                    (true, 0) => crate::trf(2194, "{}: done, the disk is well", &[&frase]),
                    (false, 1..) => crate::trf(2195, "{}: done, but {} problems are left: the disk is still read-only", &[&frase, &dato]),
                    _ => crate::trf(161, "{}: done", &[&frase]),
                });
                if let Some(lista) = perdidas.as_ref().filter(|_| Some(i) == ultima && !(plan && dato == 0)) {
                    ensenar_lista(o, lista);
                }
                if plan && dato != 0 {
                    di!(o, "   {}\n", crate::trf(2196, "Nothing has been changed. To repair and lose that: {}", &[&alloc::format!("admin \"repair {dato}\"")]));
                } else if !plan && dato == 0 {
                    di!(o, "   {}\n", crate::tr(2197, "The disk can be written again. Restart the computer, so that every program starts with it repaired."));
                }
            }
            0 => di!(o, "{}. {}\n", i + 1, crate::trf(161, "{}: done", &[&frase])),
            e => di!(o, "{}. {}: {}\n", i + 1, frase, que_paso_con(a.nombre(), e)),
        }
    }
    if r.estado == 0 {
        di!(o, "{}\n", crate::trf(162, "All {} done.", &[&r.hechas]));
        o.fin(shell::RC_BIEN)
    } else {
        let en_la_parada = match (r.parada as usize).checked_sub(1).filter(|&i| i < n) {
            Some(i) => que_paso_con(acciones[i].nombre(), r.estado),
            None => que_paso(r.estado),
        };
        o.error(format_args!("{}", crate::trf(163, "stopped at number {}: {}; {} done, {} not done", &[&r.parada, &(en_la_parada), &r.hechas, &(r.total - r.hechas - 1)])));
        o.fin(shell::RC_ERROR)
    }
}
