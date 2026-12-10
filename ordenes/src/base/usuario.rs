//! `User`: las cuentas de usuario (S6b, "Dónde se guardan las cuentas"). Verlas es libre; crear, borrar, devolver y
//! cambiar grupos es una acción de administrador: la orden arma la tanda y la pide a `sesiones`, y la ventana del
//! sistema (`guardian`) enseña la lista entera y pide la contraseña de un administrador una vez (S36, decisión 1).
//!
//! Subórdenes y opciones al estilo GNU (S54; `user --help`); las subórdenes no distinguen mayúsculas (`User LIST`
//! sigue valiendo):
//!
//! - `user` o `user list [nombre]`: las cuentas de `State:Accounts/usuarios`, con su número, su nombre completo, sus
//!   grupos y si están borradas (y hasta cuándo se pueden devolver).
//! - `user create berta "Berta Gil" -G admin`: una cuenta nueva con su volumen cifrado (su `Home:`) y, si se pide
//!   (`-G`/`--groups`, separados por comas), en unos grupos, todo en la misma tanda. Su contraseña se teclea en la
//!   ventana del sistema, y allí sale su código de recuperación para apuntar en papel (esta orden no ve ninguno de los
//!   dos). `-u`/`--uid N` pide un número; sin él, el siguiente libre.
//! - `user delete carla`: la cuenta queda borrada (no entra), con su volumen cerrado; se puede devolver durante
//!   unos días (`cuentas::PLAZO_RETIRADA_S`), y pasado el plazo se borra del todo. Ni la propia ni la del último
//!   administrador.
//! - `user restore carla`: la vuelve a dejar como estaba.
//! - `user groups carla`: sus grupos; `user join carla fotos` y `user leave carla admin`: la pone y la quita (antes,
//!   `GROUPS Carla +fotos -admin`: con opciones al estilo GNU, `-admin` sería una opción).
//! - `user password` (rama `cuentas-2`): cambiar la propia contraseña. No es acción de administrador: la ventana del
//!   sistema pide la de ahora y la nueva dos veces (esta orden no ve ninguna). Solo la propia: `user password carla`,
//!   siendo otra persona, no se pregunta. Cambia la llave de su volumen sin reescribir lo que hay dentro.

use crate::{di, Orden};
use alloc::string::String;
use alloc::vec::Vec;
use dashos::cuentas as cu;
use dashos::tanda;

/// Dónde están las cuentas, para leerlas (todos las leen; solo `sesiones` las escribe).
const USUARIOS: &str = "SYS:State/Accounts/usuarios";
const GRUPOS: &str = "SYS:State/Accounts/grupos";

/// Las cuentas de `State:Accounts/`, como las lee `sesiones`. `None` si no se pueden leer.
fn leer(o: &mut Orden) -> Option<cu::Cuentas> {
    let u = match o.s.leer_entero(USUARIOS, cu::MAX_FICHERO + 1) {
        Ok(b) => b,
        Err(e) => {
            o.error_de(e, USUARIOS);
            return None;
        }
    };
    let g = o.s.leer_entero(GRUPOS, cu::MAX_FICHERO + 1).unwrap_or_default();
    let (c, iu, ig) = cu::Cuentas::leer(&u, &g);
    if iu.malas + ig.malas > 0 {
        di!(o, "{}\n", crate::trf(273, "Warning: {} lines of the accounts cannot be understood; they do not count.", &[&(iu.malas + ig.malas)]));
    }
    Some(c)
}

/// Lo que dice un estado de una acción de la tanda.
fn que_paso(e: i32) -> String {
    match e {
        0 => String::from(crate::tr(152, "done")),
        dashos::protocolo::sesiones::NO_EXISTE => String::from(crate::tr(26, "not found")),
        dashos::protocolo::sesiones::PROTEGIDO => String::from(crate::tr(102, "not confirmed with an administrator password")),
        dashos::protocolo::sesiones::OCUPADO => String::from(crate::tr(153, "it already has another batch waiting")),
        tanda::NO_HECHA => String::from(crate::tr(154, "not done")),
        e => match cu::Fallo::de_estado(e) {
            Some(f) => alloc::format!("{}", f),
            None => String::from(crate::texto_error(e)),
        },
    }
}

/// Rama `cuentas-2`: lo que tarda el usuario en la ventana (dos minutos) y un poco más.
const PLAZO_CLAVE_US: u64 = 150_000_000;

/// `user password [nombre]`: pide a `sesiones` cambiar la contraseña de la propia cuenta; la ventana del sistema la pide.
fn clave(o: &mut Orden, nombre: Option<&str>) -> u64 {
    use dashos::protocolo::sesiones as s;
    let n = nombre.unwrap_or("").as_bytes();
    if n.len() > cu::MAX_NOMBRE {
        o.error(format_args!("{}", crate::tr(274, "that name does not belong to any account")));
        return o.fin(shell::RC_ERROR);
    }
    di!(o, "{}\n", crate::tr(275, "Asking in the system window for your current password and the new one..."));
    o.vaciar();
    let mut m = [0u8; 8 + cu::MAX_NOMBRE];
    m[0..4].copy_from_slice(&s::CLAVE_PROPIA.to_le_bytes());
    m[4..8].copy_from_slice(&(n.len() as u32).to_le_bytes());
    m[8..8 + n.len()].copy_from_slice(n);
    let (lectura, suyo) = dashos::canal_crear();
    let estado = if dashos::canal_escribir(crate::SESIONES, &m[..8 + n.len()], &[suyo]) == 0 {
        let mut r = [0u8; 4];
        let (leidos, _, _) = dashos::canal_leer_plazo(lectura, &mut r, &mut [], PLAZO_CLAVE_US);
        (leidos == 4).then(|| i32::from_le_bytes(r))
    } else {
        dashos::cerrar(suyo);
        None
    };
    dashos::cerrar(lectura);
    match estado {
        Some(0) => {
            di!(o, "{}\n", crate::tr(276, "Password changed. Your Home: is unchanged; the old password no longer works."));
            o.fin(shell::RC_BIEN)
        }
        Some(s::PROTEGIDO) if !n.is_empty() => {
            o.error(format_args!("{}", crate::tr(277, "you can only change your own: another account's, with its recovery code")));
            o.fin(shell::RC_ERROR)
        }
        Some(s::PROTEGIDO) => {
            o.error(format_args!("{}", crate::tr(278, "not changed (it was refused, or your session is not in front)")));
            o.fin(shell::RC_ERROR)
        }
        Some(s::NO_EXISTE) => {
            o.error(format_args!("{}", crate::tr(279, "this program does not belong to a person with an account")));
            o.fin(shell::RC_ERROR)
        }
        Some(s::OCUPADO) => {
            o.error(format_args!("{}", crate::tr(280, "another password change is already waiting in the system window")));
            o.fin(shell::RC_ERROR)
        }
        Some(e) => {
            o.error(format_args!("{}", crate::trf(281, "not changed: {}", &[&(que_paso(e))])));
            o.fin(shell::RC_ERROR)
        }
        None => {
            o.error(format_args!("{}", crate::tr(99, "sesiones is not answering")));
            o.fin(shell::RC_ERROR)
        }
    }
}

fn listar(o: &mut Orden, solo: Option<&str>) -> u64 {
    let Some(c) = leer(o) else { return o.fin(shell::RC_ERROR) };
    let mut vistas = 0;
    for x in c.todas().filter(|x| solo.is_none_or(|n| x.nombre.igual(n.as_bytes()))) {
        vistas += 1;
        let grupos: Vec<&str> = c.grupos().filter(|g| g.miembros().contains(&x.uid)).map(|g| g.nombre.as_str()).collect();
        let estado = match x.estado {
            cu::Estado::Activa => String::new(),
            cu::Estado::Retirada(desde) => {
                let (a, m, d, ..) = shell::fecha::partes(desde + cu::PLAZO_RETIRADA_S);
                crate::trf(282, "  deleted: can be restored until {}", &[&alloc::format!("{}-{:02}-{:02}", a, m, d)])
            }
        };
        di!(
            o,
            "{:<16} {:>5}  {:<24} {}{}\n",
            x.nombre.as_str(),
            x.uid,
            x.completo.as_str(),
            if grupos.is_empty() { String::from("-") } else { grupos.join(",") },
            estado
        );
    }
    if vistas == 0 {
        o.error(format_args!("{}", crate::trf(283, "there is no account \"{}\"", &[&(solo.unwrap_or(""))])));
        return o.fin(shell::RC_AVISO);
    }
    o.fin(shell::RC_BIEN)
}

pub fn principal(o: &mut Orden) -> u64 {
    let t = &shell::ordenes::USUARIO;
    let l = o.opciones(t);
    let accion = match l.args.first() {
        None => "list",
        Some(x) => match crate::opciones::suborden(t, x) {
            Some(s) => s.nombre,
            None => o.mal_uso(t, format_args!("{}", crate::trf(80, "unknown command: {}", &[x]))),
        },
    };
    let nombre = l.args.get(1).map(String::as_str);
    let mas: Vec<String> = l.args.iter().skip(2).cloned().collect();
    if accion != "create" && (l.si("uid") || l.si("groups")) {
        o.mal_uso(t, format_args!("{}", crate::tr(449, "--uid and --groups go with create")));
    }
    let uid = match l.valor("uid").map(|n| n.parse::<u32>()) {
        None => 0,
        Some(Ok(n)) => n,
        Some(Err(_)) => o.mal_uso(t, format_args!("{}", crate::tr(450, "--uid: a number from 0 up"))),
    };
    let de_mas = |o: &mut Orden, desde: usize| {
        if let Some(x) = mas.get(desde) {
            o.mal_uso(t, format_args!("{}", crate::trf(338, "too many words: {} (a value with spaces goes in quotes)", &[x])));
        }
    };
    let lineas: Vec<String> = match (accion, nombre) {
        ("list", n) => {
            de_mas(o, 0);
            return listar(o, n);
        }
        ("password", n) => {
            de_mas(o, 0);
            return clave(o, n);
        }
        ("groups", Some(n)) => {
            de_mas(o, 0);
            return listar(o, Some(n));
        }
        ("create", Some(n)) => {
            de_mas(o, 1);
            let mut v = alloc::vec![match mas.first() {
                None => alloc::format!("create {} {}", n, uid),
                Some(completo) => alloc::format!("create {} {} {}", n, uid, completo),
            }];
            for g in l.valores("groups").iter().flat_map(|g| g.split(',')).map(str::trim).filter(|g| !g.is_empty()) {
                v.push(alloc::format!("join {} {}", n, g));
            }
            v
        }
        ("delete", Some(n)) => {
            de_mas(o, 0);
            alloc::vec![alloc::format!("delete {}", n)]
        }
        ("restore", Some(n)) => {
            de_mas(o, 0);
            alloc::vec![alloc::format!("restore {}", n)]
        }
        (a @ ("join" | "leave"), Some(n)) => {
            if mas.is_empty() {
                o.mal_uso(t, format_args!("{}", crate::trf(451, "missing the groups: user {} {} <groups...>", &[&a, &n])));
            }
            mas.iter().map(|g| alloc::format!("{} {} {}", a, n, g)).collect()
        }
        (a, _) => o.mal_uso(t, format_args!("{}", crate::trf(452, "missing account name: user {} <name>", &[&a]))),
    };
    let lista = lineas.join("\n");
    // Se lee aquí también para decir en llano qué no vale sin molestar a nadie; `sesiones` la vuelve a leer, y prueba
    // cada cambio con sus cuentas (esto no le vale de nada a la seguridad).
    let mut acciones = [tanda::Accion::default(); tanda::MAX_ACCIONES];
    let n = match tanda::leer(lista.as_bytes(), &mut acciones) {
        Ok(n) => n,
        Err(mala) => {
            let por = match nombre {
                Some(x) if cu::Nombre::de(x.as_bytes()).is_none() && !cu::RESERVADOS.iter().any(|r| r.eq_ignore_ascii_case(x)) => alloc::format!("{}", cu::Fallo::NombreMalo),
                _ => alloc::format!("{}", mala),
            };
            o.error(format_args!("{}", crate::trf(155, "nothing requested: {}", &[&por])));
            return o.fin(shell::RC_ERROR);
        }
    };
    if n == 0 {
        return listar(o, nombre);
    }
    di!(o, "{}\n", if n == 1 { crate::tr(156, "Asking for an administrator password in the system window for 1 action...").into() } else { crate::trf(157, "Asking for an administrator password in the system window for {} actions...", &[&n]) });
    o.vaciar();
    let Some(r) = crate::base::administrar::pedir_tanda(lista.as_bytes()) else {
        o.error(format_args!("{}", crate::tr(99, "sesiones is not answering")));
        return o.fin(shell::RC_ERROR);
    };
    if r.total == 0 || r.hechas == 0 && r.parada == 0 {
        o.error(format_args!("{}", crate::trf(288, "nothing done: {}", &[&(que_paso(r.estado))])));
        return o.fin(shell::RC_ERROR);
    }
    for (i, a) in acciones[..n].iter().enumerate() {
        let (e, dato) = r.de_cada[i];
        let frase = tanda::Frase { accion: *a, programa: "", persona: "" };
        match (e, a.nombre()) {
            (0, "create") => di!(o, "{}. {}\n", i + 1, crate::trf(289, "{}: done, number {}; its recovery code was shown in the system window", &[&frase, &dato])),
            (0, _) => di!(o, "{}. {}\n", i + 1, crate::trf(161, "{}: done", &[&frase])),
            (e, _) => di!(o, "{}. {}: {}\n", i + 1, frase, que_paso(e)),
        }
    }
    if r.estado == 0 {
        o.fin(shell::RC_BIEN)
    } else {
        o.error(format_args!("{}", crate::trf(290, "stopped at number {}: {}", &[&r.parada, &(que_paso(r.estado))])));
        o.fin(shell::RC_ERROR)
    }
}
