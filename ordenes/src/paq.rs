//! `Paq`, el gestor de paquetes (S8): la orden (`SYS:C/Paq`) y el servicio `paq` (lo lanza `inicio`). Lo de dentro es la
//! biblioteca `paq` (`paq/`); aquí, el disco de DashOS (`Sistema` sobre el servicio de archivos), lo que se escribe y
//! cómo se pide.
//!
//! - Lo de cada usuario (`Home:Packages`, con `--home`) lo hace la orden, con los permisos de quien la usa: es suyo.
//! - Lo de todos (`Packages:`) solo lo escribe el servicio `paq`. La orden hace el plan y lo pide como una tanda de
//!   acciones de administrador (S6b, "un plan, una contraseña"): `guardian` enseña la lista entera y pide la contraseña
//!   una vez, y `sesiones` pasa al servicio las líneas confirmadas, que hace solo esas. El servicio solo atiende a
//!   `sesiones` (las llaves de su canal no las tiene nadie más) y lo vuelve a comprobar todo: firmas, huellas, el plan.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use dashos::asignaciones::Tabla;
use dashos::protocolo::archivos as a;
use paq::cambio::{self, Cambio};
use paq::config;
use paq::disco::{self as d, Disco};
use paq::generacion::Motivo;
use paq::motor::{self, Conservar, Estado, Nivel, Repos};
use paq::texto::{bonita, fecha_corta};
use paq::{Fallo, fallo};
use pkg2::plan::Maquina;

use crate::{Archivos, Orden, Sistema, di, tr, trf};
use dashos::mundos_linux::{self as ml, Mundo};

use crate::opciones as op;

/// La red, para los repositorios `http://`.
#[path = "paq_red.rs"]
pub mod red;

/// S54: las subórdenes y las opciones, al estilo de apt (`paq install --home x`). De aquí salen el reparto y la ayuda.
/// Los nombres, en inglés, como las demás órdenes del Shell (lo pidió el usuario, 2026-12-09); lo que dice, en el
/// idioma del sistema.
pub const TABLA: op::Tabla = shell::ordenes::PAQ;

// ---------------------------------------------------------------------------------------------------------------
// El disco de DashOS.

impl Disco for Sistema {
    fn leer(&mut self, ruta: &str, tope: usize) -> Result<Vec<u8>, i32> {
        self.leer_entero(ruta, tope).map_err(|e| if e == a::SIN_SITIO { d::LLENO } else { e })
    }

    fn guardar(&mut self, ruta: &str, datos: &[u8]) -> Result<(), i32> {
        if datos.len() <= self.ventana() {
            return Sistema::guardar(self, ruta, datos);
        }
        // Más que la ventana (un manifiesto enorme): por trozos. Lo que se guarda así va siempre antes de su ficha,
        // que sí es de una vez, y sin ficha no cuenta.
        Disco::escribir(self, ruta, datos, 0o644)
    }

    fn escribir(&mut self, ruta: &str, datos: &[u8], modo: u16) -> Result<(), i32> {
        if self.mirar(ruta).is_ok() {
            return Err(a::YA_EXISTE);
        }
        let asa = self.crear(ruta, a::FICHERO)?;
        let r = Sistema::escribir(self, asa, 0, datos);
        self.cerrar(asa);
        r?;
        if modo & 0o777 != 0o644 {
            self.proteger(ruta, 0, modo & 0o777)?;
        }
        Ok(())
    }

    fn hacer_cajon(&mut self, ruta: &str) -> Result<(), i32> {
        let asa = self.crear(ruta, a::CAJON)?;
        self.cerrar(asa);
        Ok(())
    }

    fn listar(&mut self, ruta: &str) -> Result<Vec<(String, bool)>, i32> {
        Sistema::listar(self, ruta).map(|v| v.into_iter().map(|e| (e.nombre, e.datos.cajon())).collect())
    }

    fn renombrar(&mut self, de: &str, hacia: &str) -> Result<(), i32> {
        Sistema::renombrar(self, de, hacia)
    }

    fn borrar(&mut self, ruta: &str) -> Result<(), i32> {
        Sistema::borrar(self, ruta)
    }

    fn mirar(&mut self, ruta: &str) -> Result<Option<bool>, i32> {
        match Sistema::mirar(self, ruta) {
            Ok(x) => Ok(Some(x.cajon())),
            Err(a::NO_EXISTE) => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn libre(&mut self, ruta: &str) -> Option<u64> {
        self.volumen(ruta).ok().map(|v| v.1)
    }

    fn hora(&mut self) -> Option<u64> {
        hora_s()
    }

    fn bajar(&mut self, url: &str, tope: usize) -> Result<Vec<u8>, paq::http::Error> {
        red::bajar(url, tope)
    }

    fn vaciar(&mut self) {
        self.fs.orden(a::VACIAR, 0, 0, 0, b"");
    }
}

fn hora_s() -> Option<u64> {
    Some(dashos::hora_ns() / 1_000_000_000).filter(|h| *h >= paq::texto::CREIBLE_DESDE)
}

/// Lo que dice un cerrojo, para saber luego si es de un Paq que ya no está: quién, cuándo arrancó la máquina y cuándo
/// se cogió (segundos desde que arrancó).
fn texto_cerrojo(quien: &str) -> String {
    let desde = dashos::ahora_us() / 1_000_000;
    let arranque = hora_s().map_or(0, |h| h.saturating_sub(desde));
    format!("{quien}; arranque {arranque}; desde {desde}")
}

/// Si el cerrojo `t` es de un Paq que ya no puede estar trabajando: de otro arranque, o de hace más de diez minutos
/// (lo que hace Paq en `Home:` dura segundos). Sin hora creíble no se sabe de qué arranque es: solo por el tiempo.
fn cerrojo_viejo(t: &str) -> bool {
    let num = |clave: &str| t.split("; ").find_map(|p| p.strip_prefix(clave)).and_then(|x| x.trim().parse::<u64>().ok());
    let ahora = dashos::ahora_us() / 1_000_000;
    let (Some(arranque), Some(desde)) = (num("arranque "), num("desde ")) else { return true };
    let otro_arranque = match hora_s() {
        Some(h) if arranque > 0 => h.saturating_sub(ahora).abs_diff(arranque) > 5,
        _ => false,
    };
    otro_arranque || desde > ahora || ahora - desde > 600
}

// ---------------------------------------------------------------------------------------------------------------
// La orden.

/// La máquina, para los requisitos de máquina de `aarch64-dashos` (`hypervisor`, la memoria). Pendiente: saberla de
/// verdad (el kernel no lo dice aún a los programas); sin eso, un paquete que pide alguna de las dos no se instala.
///
/// S48, punto 7: y la de los programas Amiga, que es la caja (formato 2, sección 3; sus palabras no son las de
/// DashOS): exec 40 (3.1) y un 68040 con FPU, lo que dice su `ExecBase` (`caja/exec`), sin chips AGA ni ECS, sin MMU ni
/// RTG. Pendiente: preguntárselo a la caja (con las bibliotecas que tiene: MUI, TCP/IP) y su memoria.
fn maquina() -> Maquina {
    Maquina { os: 40, cpu: 68040, fpu: true, ..Maquina::default() }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Que {
    Instalar,
    Quitar,
    Buscar,
    Info,
    Leer,
    Actualizar,
    Generaciones,
    Volver,
    Limpiar,
    Repos,
    Claves,
    Lista,
    Ayuda,
}

/// La suborden, por su nombre de la tabla.
fn que_es(nombre: &str) -> Option<Que> {
    Some(match nombre {
        "install" => Que::Instalar,
        "remove" => Que::Quitar,
        "search" => Que::Buscar,
        "info" => Que::Info,
        "update" => Que::Leer,
        "upgrade" => Que::Actualizar,
        "generations" => Que::Generaciones,
        "rollback" => Que::Volver,
        "clean" => Que::Limpiar,
        "repos" => Que::Repos,
        "keys" => Que::Claves,
        "list" => Que::Lista,
        "help" => Que::Ayuda,
        _ => return None,
    })
}

/// Cómo se pidió: `--quiet` y `--dry-run`.
#[derive(Clone, Copy)]
struct Modo {
    callado: bool,
    probar: bool,
}

fn donde(home: bool) -> (Nivel, &'static str) {
    if home { (Nivel::del_usuario(), tr(75, "for you (Home:Packages)")) } else { (Nivel::de_todos(), tr(76, "for everyone (Packages:)")) }
}

fn avisos(o: &mut Orden, v: &[String]) {
    for x in v {
        di!(o, "{}\n", trf(77, "Warning: {}.", &[x]));
    }
}

fn repos_avisando(o: &mut Orden, nivel: &Nivel) -> Option<Repos> {
    let vistas = motor::leer_series(&mut o.s, nivel);
    match motor::cargar_repos(&mut o.s, &vistas) {
        Ok(rs) => {
            avisos(o, &rs.avisos);
            for (r, por) in &rs.malos {
                di!(o, "{}\n", trf(78, "Warning: repository {} is not used: {}.", &[r, por]));
            }
            Some(rs)
        }
        Err(f) => {
            o.error(format_args!("{}", f));
            None
        }
    }
}

fn fallar(o: &mut Orden, f: &Fallo) -> u64 {
    let rc = fallo_rc(o, f);
    o.fin(rc)
}

/// Como `fallar`, sin acabar: para lo que hace más de una cosa (`paq upgrade`, que pone al día los dos niveles).
fn fallo_rc(o: &mut Orden, f: &Fallo) -> i32 {
    o.error(format_args!("{}", f));
    o.resultado2 = f.estado();
    shell::RC_ERROR
}

pub fn principal(o: &mut Orden) -> u64 {
    let l = o.opciones(&TABLA);
    let Some(primera) = l.args.first() else {
        o.mal_uso(&TABLA, format_args!("{}", tr(79, "missing command: install, remove, search, list, upgrade...")));
    };
    let Some(que) = op::suborden(&TABLA, primera).and_then(|x| que_es(x.nombre)) else {
        o.mal_uso(&TABLA, format_args!("{}", trf(80, "unknown command: {}", &[primera])));
    };
    let nombres: Vec<String> = l.args[1..].to_vec();
    let (home, todo, linux, flathub, elegir) = (l.si("home"), l.si("all"), l.si("linux"), l.si("flathub"), l.si("choose"));
    let modo = Modo { callado: l.si("quiet"), probar: l.si("dry-run") };
    let (nivel, para) = donde(home);
    match que {
        Que::Ayuda => {
            let a = op::ayuda(&TABLA, &crate::traducir);
            di!(o, "{}", a);
            o.fin(shell::RC_BIEN)
        }
        Que::Repos => repos(o),
        Que::Claves => claves(o),
        Que::Buscar => buscar(o, &nombres.join(" ")),
        Que::Info => info(o, &nombres),
        Que::Lista => lista(o),
        Que::Leer => leer_indices(o),
        Que::Generaciones => generaciones(o, &nivel, para),
        Que::Instalar | Que::Quitar | Que::Actualizar | Que::Volver | Que::Limpiar => {
            if matches!(que, Que::Instalar | Que::Quitar) && nombres.is_empty() {
                o.mal_uso(&TABLA, format_args!("{}", trf(81, "which package? paq {} <name>", &[&primera.to_ascii_lowercase()])));
            }
            // `--linux` es Arch (pacman) y `--flathub`, Flathub (Flatpak): el mundo dicho, sin elegir.
            if (linux || flathub) && matches!(que, Que::Instalar | Que::Quitar) {
                let mundo = if flathub { Mundo::Flathub } else { Mundo::Arch };
                let pedidos: Vec<(Mundo, String)> = nombres.iter().map(|n| (mundo, n.clone())).collect();
                let rc = en_linux(o, que == Que::Instalar, &pedidos, modo);
                return o.fin(rc);
            }
            if linux && que == Que::Actualizar && nombres.is_empty() && !home {
                let rc = actualizar_todo(o, modo, true);
                return o.fin(rc);
            }
            if linux && que == Que::Volver && nombres.is_empty() && !home {
                let rc = volver_linux(o, modo);
                return o.fin(rc);
            }
            if linux || flathub {
                o.error(format_args!("{}", tr(82, "with --linux, Paq installs, removes, upgrades everything (paq upgrade --linux) and goes back to the snapshot (paq rollback --linux); --flathub only installs and removes")));
                return o.fin(shell::RC_ERROR);
            }
            // S48: sin decir el mundo, Paq lo elige (DashOS, después Flathub, después Arch), o pregunta con `--choose`.
            if matches!(que, Que::Instalar | Que::Quitar)
                && !home
                && let Some(rc) = repartir_mundos(o, que, &nombres, elegir, modo)
            {
                return o.fin(rc);
            }
            // Con nombres (`paq upgrade x`, Hangar), solo esos, en su nivel; sin ellos, todo y la imagen de `SYS:`.
            if que == Que::Actualizar && !home && nombres.is_empty() {
                let rc = actualizar_todo(o, modo, false);
                return o.fin(rc);
            }
            let rc = if modo.probar {
                probar(o, que, &nivel, para, &nombres)
            } else if home {
                en_home(o, que, &nombres, todo, modo)
            } else {
                para_todos(o, que, &nombres, todo, modo)
            };
            o.fin(rc)
        }
    }
}

/// `--dry-run`: el plan, sin cerrojo ni tanda, y nada más. Solo lee (lo que dejó a medias una transacción cortada se
/// arregla en la de verdad).
fn probar(o: &mut Orden, que: Que, nivel: &Nivel, para: &str, nombres: &[String]) -> i32 {
    if que == Que::Limpiar {
        o.error(format_args!("{}", tr(83, "clean has no --dry-run")));
        return shell::RC_ERROR;
    }
    let r = motor::cargar(&mut o.s, nivel).and_then(|e| {
        avisos(o, &e.avisos);
        planear(o, que, &e, nivel, nombres)
    });
    match r {
        Ok(p) if p.cambios.is_empty() => nada_que_cambiar(o, que, para),
        Ok(p) => {
            plan_en_pantalla(o, para, &p);
            di!(o, "{}\n", tr(85, "Nothing done (--dry-run)."));
        }
        Err(f) => return fallo_rc(o, &f),
    }
    shell::RC_BIEN
}

/// Lo que se dice cuando el plan sale vacío: al actualizar, que lo de ese nivel está al día.
fn nada_que_cambiar(o: &mut Orden, que: Que, para: &str) {
    if que == Que::Actualizar {
        di!(o, "{}\n", trf(90, "Everything installed {} is up to date.", &[&para]));
    } else {
        di!(o, "{}\n", tr(84, "Nothing to change."));
    }
}

/// `paq upgrade` (sin `--home`): todo al día, como `pacman -Syu` (S8: "una sola orden que pone al día las dos cosas";
/// S49: lo de todos y lo de cada uno). Primero lo de todos, con su tanda (la contraseña de un administrador, una vez), y
/// después lo tuyo, sin contraseña. Un nivel sin nada instalado no se mira; lo que falle en uno no para el otro, y el
/// código es el peor de los dos. Con `--dry-run`, los dos planes.
///
/// S48: y la caja Linux, si la hay, en la misma tanda: Arch (`pacman -Syu`, con una instantánea de la caja antes) y los
/// programas de Flathub (`flatpak update`). Con `solo_linux` (`paq upgrade --linux`), solo la caja.
fn actualizar_todo(o: &mut Orden, modo: Modo, solo_linux: bool) -> i32 {
    let antes = estado_linux();
    if solo_linux {
        let Some(antes) = antes else {
            o.error(format_args!("{}", tr(111, "there is no Linux box")));
            return shell::RC_ERROR;
        };
        if modo.probar {
            plan_linux_al_dia(o);
            di!(o, "{}\n", tr(85, "Nothing done (--dry-run)."));
            return shell::RC_BIEN;
        }
        return con_sistema(o, Que::Actualizar, &[], false, modo, false, None, Some(antes));
    }
    let mut rc = shell::RC_BIEN;
    let con_algo = |o: &mut Orden, home: bool| motor::cargar(&mut o.s, &donde(home).0).is_ok_and(|e| !e.generacion.paquetes.is_empty());
    // Sin `Home:` (un Shell sin persona) o sin `Packages:`, nada que poner al día ahí.
    let (todos, tuyo) = (con_algo(o, false), con_algo(o, true));
    let con_origen = paq::sistema::origen(&mut o.s).is_some();
    // La imagen de `SYS:` va en la misma tanda que lo de todos.
    let sistema = mirar_sistema(o, &mut rc);
    if modo.probar {
        if todos {
            let (nivel, para) = donde(false);
            rc = rc.max(probar(o, Que::Actualizar, &nivel, para, &[]));
        }
        if antes.is_some() {
            plan_linux_al_dia(o);
        }
        if !todos && (sistema.is_some() || antes.is_some()) {
            di!(o, "{}\n", tr(85, "Nothing done (--dry-run)."));
        }
    } else if todos || sistema.is_some() || antes.is_some() {
        rc = rc.max(con_sistema(o, Que::Actualizar, &[], false, modo, todos, sistema, antes));
    }
    if tuyo {
        let (nivel, para) = donde(true);
        let r = if modo.probar { probar(o, Que::Actualizar, &nivel, para, &[]) } else { en_home(o, Que::Actualizar, &[], false, modo) };
        rc = rc.max(r);
    }
    if !todos && !tuyo && !con_origen && antes.is_none() {
        di!(o, "{}\n", tr(2058, "Nothing installed with Paq: nothing to upgrade."));
    }
    rc
}

/// `update`, como `apt update`: lee y comprueba los índices de los repositorios (las firmas, la serie) y dice
/// cuántos de lo instalado tienen versión nueva. Paq los lee en cada transacción, así que no guarda nada.
fn leer_indices(o: &mut Orden) -> u64 {
    let Some(rs) = repos_avisando(o, &Nivel::de_todos()) else { return o.fin(shell::RC_ERROR) };
    for f in &rs.fuentes {
        // S48, punto 7: el índice de los programas Amiga de un repositorio, con su nombre y "(Amiga)".
        let de = if f.amiga { format!("{} (Amiga)", f.repo.nombre) } else { f.repo.nombre.clone() };
        di!(o, "{}\n", trf(86, "Read {}: series {}, {} packages.", &[&de, &f.indice.serie, &f.indice.entradas.len()]));
    }
    let mut rc = shell::RC_BIEN;
    mirar_sistema(o, &mut rc);
    // `paq upgrade` pone al día los dos niveles: la pista es la misma para los dos.
    for (nivel, para, opcion) in [(Nivel::de_todos(), tr(87, "for everyone"), ""), (Nivel::del_usuario(), tr(88, "for you"), "")] {
        let Ok(e) = motor::cargar(&mut o.s, &nivel) else { continue };
        if e.generacion.paquetes.is_empty() {
            continue;
        }
        let n = match pendientes(&mut o.s, &nivel, &e) {
            Ok(p) => p.len(),
            Err(f) => {
                di!(o, "{}\n", trf(89, "Warning: {}: {}.", &[&para, &f]));
                continue;
            }
        };
        if n == 0 {
            di!(o, "{}\n", trf(90, "Everything installed {} is up to date.", &[&para]));
        } else {
            di!(o, "{}\n", trf(91, "Upgradable {}: {} (paq upgrade{}).", &[&para, &n, &opcion]));
        }
    }
    o.fin(rc)
}

/// El plan de `que` sobre lo que hay.
fn planear(o: &mut Orden, que: Que, e: &Estado, nivel: &Nivel, nombres: &[String]) -> Result<motor::Propuesta, Fallo> {
    match que {
        Que::Instalar => {
            let rs = repos_avisando(o, nivel).ok_or_else(|| Fallo::AunNo(tr(690, "read the repositories").into()))?;
            motor::plan_instalar(e, &rs, &maquina(), nivel, nombres)
        }
        Que::Actualizar => {
            let rs = repos_avisando(o, nivel).ok_or_else(|| Fallo::AunNo(tr(690, "read the repositories").into()))?;
            if nombres.is_empty() { motor::plan_actualizar(e, &rs, &maquina(), nivel) } else { motor::plan_actualizar_solo(e, &rs, &maquina(), nivel, nombres) }
        }
        Que::Quitar => motor::plan_quitar(e, nivel, nombres),
        Que::Volver => {
            let n = match nombres.first() {
                None => None,
                Some(x) => Some(x.parse::<u32>().map_err(|_| Fallo::Plan(alloc::vec![trf(92, "{} is not a generation number", &[x])]))?),
            };
            Ok(motor::plan_volver(e, nivel, n)?.0)
        }
        _ => unreachable!(),
    }
}

fn plan_en_pantalla(o: &mut Orden, para: &str, p: &motor::Propuesta) {
    avisos(o, &p.avisos);
    di!(o, "{}\n", trf(93, "Plan {}:", &[&para]));
    for (i, c) in p.cambios.iter().enumerate() {
        di!(o, "  {}. {}\n", i + 1, c.frase());
    }
}

/// Lo del usuario: lo hace la orden, con su cerrojo.
fn en_home(o: &mut Orden, que: Que, nombres: &[String], todo: bool, modo: Modo) -> i32 {
    let (nivel, para) = donde(true);
    let quien = texto_cerrojo("Paq");
    if let Err(Fallo::Ocupado(_)) = motor::cerrar(&mut o.s, &nivel, &quien) {
        match motor::quien_cierra(&mut o.s, &nivel) {
            Some(t) if cerrojo_viejo(&t) => {
                di!(o, "{}\n", tr(94, "Warning: a previous Paq did not finish (its lock is stale): going on."));
                motor::abrir(&mut o.s, &nivel);
                if let Err(f) = motor::cerrar(&mut o.s, &nivel, &quien) {
                    return fallo_rc(o, &f);
                }
            }
            _ => return fallo_rc(o, &Fallo::Ocupado(nivel.raiz.clone())),
        }
    }
    let r = (|| -> Result<Option<String>, Fallo> {
        let (mut e, arreglo) = motor::poner_en_orden(&mut o.s, &nivel)?;
        avisos(o, &e.avisos);
        if arreglo.borrados + arreglo.movidos > 0 {
            di!(o, "{}\n", trf(95, "Warning: a previous transaction was cut short: finishing generation {} ({} directories moved, {} leftovers deleted).", &[&e.generacion.numero, &arreglo.movidos, &arreglo.borrados]));
        }
        if que == Que::Limpiar {
            let l = motor::limpiar(&mut o.s, &nivel, &mut e, if todo { Conservar::Actual } else { Conservar::Anterior })?;
            return Ok(Some(trf(96, "Cleaned: {} generations and {} stored versions removed ({} KB).", &[&l.generaciones, &l.versiones, &(l.bytes / 1024)])));
        }
        let p = planear(o, que, &e, &nivel, nombres)?;
        if p.cambios.is_empty() {
            return Ok(None);
        }
        // Lo que cambió, como en lo de todos: sus líneas, que `Paq generations` dice en el idioma de quien mira.
        let frase = cambio::para_generacion(&p.cambios);
        if modo.callado {
            avisos(o, &p.avisos);
        } else {
            plan_en_pantalla(o, para, &p);
        }
        let vistas = motor::leer_series(&mut o.s, &nivel);
        let rs = motor::cargar_repos(&mut o.s, &vistas)?;
        let n = motor::aplicar(&mut o.s, &nivel, &mut e, &rs, &maquina(), &p.cambios, &p.pedidos, &frase)?;
        motor::guardar_series(&mut o.s, &nivel, &vistas, &rs.series)?;
        motor::limpiar(&mut o.s, &nivel, &mut e, Conservar::Solo)?;
        Ok(Some(trf(97, "Done: generation {} of Home:Packages.", &[&n])))
    })();
    motor::abrir(&mut o.s, &nivel);
    match r {
        Ok(Some(t)) => {
            di!(o, "{}\n", t);
            shell::RC_BIEN
        }
        Ok(None) => {
            nada_que_cambiar(o, que, para);
            shell::RC_BIEN
        }
        Err(f) => fallo_rc(o, &f),
    }
}

/// Lo de todos: el plan aquí, y lo hace el servicio tras la contraseña de un administrador.
fn para_todos(o: &mut Orden, que: Que, nombres: &[String], todo: bool, modo: Modo) -> i32 {
    con_sistema(o, que, nombres, todo, modo, true, None, None)
}

/// Lo de todos (los paquetes, si `paquetes`) y, si se da, la imagen de `SYS:` nueva (su versión y su serie) y la puesta
/// al día de la caja Linux (con cómo estaba antes): todo en una tanda, con una contraseña (S6b, "un plan, una
/// contraseña").
#[allow(clippy::too_many_arguments)]
fn con_sistema(o: &mut Orden, que: Que, nombres: &[String], todo: bool, modo: Modo, paquetes: bool, sistema: Option<(String, u64)>, linux: Option<ml::Estado>) -> i32 {
    let (nivel, para) = donde(false);
    let mut lineas: Vec<String> = if que == Que::Limpiar {
        alloc::vec![format!("clean {}", if todo { "all" } else { "previous" })]
    } else if paquetes {
        let e = match motor::cargar(&mut o.s, &nivel) {
            Ok(e) => e,
            Err(f) => return fallo_rc(o, &f),
        };
        avisos(o, &e.avisos);
        let p = match planear(o, que, &e, &nivel, nombres) {
            Ok(x) => x,
            Err(f) => return fallo_rc(o, &f),
        };
        if p.cambios.is_empty() {
            nada_que_cambiar(o, que, para);
        } else if modo.callado {
            avisos(o, &p.avisos);
        } else {
            plan_en_pantalla(o, para, &p);
        }
        p.cambios.iter().map(Cambio::linea).collect()
    } else {
        Vec::new()
    };
    let con_paquetes = !lineas.is_empty();
    if let Some((v, serie)) = &sistema {
        lineas.push(format!("system-upgrade {v} {serie}"));
    }
    if linux.is_some() {
        if !modo.callado {
            plan_linux_al_dia(o);
        }
        lineas.push("linux-upgrade".into());
    }
    if lineas.is_empty() {
        return shell::RC_BIEN;
    }
    if let Some(l) = lineas.iter().find(|l| l.len() > cambio::MAX_LINEA) {
        return fallo_rc(o, &Fallo::AunNo(trf(691, "ask for such a long change ({} characters)", &[&l.len()])));
    }
    if !modo.callado {
        di!(o, "{}\n", tr(98, "Asking for an administrator password in the system window..."));
    }
    o.vaciar();
    let texto = lineas.join("\n");
    let Some(r) = crate::base::administrar::pedir_tanda(texto.as_bytes()) else {
        o.error(format_args!("{}", tr(99, "sesiones is not answering")));
        return shell::RC_ERROR;
    };
    if r.estado == 0 && r.hechas == r.total && r.total > 0 {
        let n = r.de_cada[0].1;
        if que == Que::Limpiar {
            di!(o, "{}\n", tr(100, "Done: cleaned."));
        } else if con_paquetes {
            di!(o, "{}\n", trf(101, "Done: generation {} of Packages:.", &[&n]));
        }
        if let Some((v, _)) = &sistema {
            // Se avisa, nunca se fuerza (S8).
            di!(o, "{}\n", trf(2081, "Done: DashOS {} is ready and is used from the next restart. Restart the computer when it suits you.", &[v]));
        }
        if let Some(antes) = linux {
            return esperar_linux_al_dia(o, &antes);
        }
        return shell::RC_BIEN;
    }
    let e = r.estado;
    let por = fallo::texto_de_estado(e).unwrap_or(match e {
        dashos::protocolo::sesiones::PROTEGIDO => tr(102, "not confirmed with an administrator password"),
        dashos::protocolo::sesiones::OCUPADO => tr(103, "another batch is already waiting"),
        dashos::protocolo::sesiones::NO_EXISTE => tr(104, "sesiones does not know that action"),
        _ => tr(105, "it could not be done"),
    });
    o.error(format_args!("{}", trf(106, "nothing done: {} (details in Log)", &[&por])));
    o.resultado2 = e;
    shell::RC_ERROR
}

/// Cómo está la imagen de `SYS:` respecto a la publicada (`SYS:State/Paq/System`), dicho en pantalla. `None` si no hay
/// de dónde bajarla o no se pudo mirar (con su error, en `rc`); la versión y la serie si hay una nueva que preparar.
fn mirar_sistema(o: &mut Orden, rc: &mut i32) -> Option<(String, u64)> {
    use paq::sistema::{self as sis, Estado as E};
    let url = sis::origen(&mut o.s)?;
    if let Some((fallo, ahora)) = sis::vuelta_atras(&mut o.s, sis::CAJON) {
        di!(o, "{}\n", trf(2086, "The update to DashOS {} did not start well, so DashOS {} is back. paq upgrade tries it again.", &[&fallo, &ahora]));
    }
    match sis::mirar(&mut o.s, &url, sis::CAJON) {
        Ok(E::AlDia { version }) => di!(o, "{}\n", trf(2082, "The system is up to date (DashOS {}).", &[&version])),
        Ok(E::Preparada { version }) => di!(o, "{}\n", trf(2083, "DashOS {} is ready: restart the computer to use it.", &[&version])),
        Ok(E::Nueva { de, a, serie, ficheros, bytes }) => {
            let de = de.unwrap_or_else(|| tr(2084, "the current one").into());
            di!(o, "{}\n", trf(2085, "System update: DashOS {} to {} ({} files change, {} KB to download at most).", &[&de, &a, &ficheros, &bytes.div_ceil(1024)]));
            return Some((a, serie));
        }
        Err(f) => {
            *rc = (*rc).max(fallo_rc(o, &f));
        }
    }
    None
}

/// S48, paso 5: instalar o quitar en la caja Linux paquetes de Arch (`pacman`) y programas de Flathub (Flatpak), cada
/// uno de su mundo. Como lo de todos: la tanda, con la contraseña de un administrador (`linux-install`,
/// `flathub-install`...); `sesiones` se la pasa a la caja, cuyo agente lo hace. Luego se espera a verlo en la lista de
/// lo instalado (el gancho de `pacman` y la vigilancia de Flatpak, `PAQUETES_LINUX`).
fn en_linux(o: &mut Orden, instalar: bool, pedidos: &[(Mundo, String)], modo: Modo) -> i32 {
    if let Some((m, malo)) = pedidos.iter().find(|(m, n)| !ml::nombre_vale(*m, n)) {
        match m {
            Mundo::Arch => o.error(format_args!("{}", trf(107, "\"{}\" is not an Arch package name (lowercase letters, digits and @ . _ + -)", &[malo]))),
            Mundo::Flathub => o.error(format_args!("{}", trf(2133, "\"{}\" is not a Flathub program (its ID, like org.gnome.Calculator)", &[malo]))),
        }
        return shell::RC_ERROR;
    }
    let accion = |m: Mundo| match (m, instalar) {
        (Mundo::Arch, true) => "linux-install",
        (Mundo::Arch, false) => "linux-remove",
        (Mundo::Flathub, true) => "flathub-install",
        (Mundo::Flathub, false) => "flathub-remove",
    };
    let texto = pedidos.iter().map(|(m, n)| format!("{} {n}", accion(*m))).collect::<Vec<_>>().join("\n");
    if !modo.callado || modo.probar {
        di!(o, "{}\n", tr(2134, "Plan for the Linux box:"));
        for (i, (m, n)) in pedidos.iter().enumerate() {
            di!(o, "  {}. {} {} ({})\n", i + 1, if instalar { tr(109, "Install") } else { tr(110, "Remove") }, n, m.nombre());
        }
    }
    if modo.probar {
        di!(o, "{}\n", tr(85, "Nothing done (--dry-run)."));
        return shell::RC_BIEN;
    }
    if !tanda_linux(o, &texto) {
        return shell::RC_ERROR;
    }
    if !modo.callado {
        // Lo hace pacman (Arch), Flatpak (Flathub) o los dos, según lo pedido.
        let (arch, flathub) = (pedidos.iter().any(|(m, _)| *m == Mundo::Arch), pedidos.iter().any(|(m, _)| *m == Mundo::Flathub));
        let dicho = match (arch, flathub) {
            (true, true) => tr(2174, "Sent to the Linux box: pacman and Flatpak are doing it now (their output goes to the box's log)."),
            (false, true) => tr(2175, "Sent to the Linux box: Flatpak is doing it now (its output goes to the box's log)."),
            _ => tr(112, "Sent to the Linux box: pacman is doing it now (its output goes to the box's log)."),
        };
        di!(o, "{}\n", dicho);
    }
    o.vaciar();
    // Se mira cada 2 s, hasta 15 minutos (la caja puede estar arrancando, y pacman y Flatpak bajan de la red: un programa
    // de Flathub trae su runtime, de cientos de MB).
    let esta = |t: &str, m: Mundo, n: &str| t.lines().filter_map(ml::paquete).any(|p| p.mundo == m && p.nombre == n);
    let hasta = dashos::ahora_us() + 900_000_000;
    loop {
        let t = paquetes_linux().unwrap_or_default();
        if pedidos.iter().all(|(m, n)| esta(&t, *m, n) == instalar) {
            for (m, n) in pedidos {
                match t.lines().filter_map(ml::paquete).find(|p| p.mundo == *m && p.nombre == n.as_str()) {
                    Some(p) => di!(o, "{}\n", trf(2135, "Done: {} {} in the Linux box ({}).", &[n, &p.version, &m.nombre()])),
                    None => di!(o, "{}\n", trf(2136, "Done: {} removed from the Linux box ({}).", &[n, &m.nombre()])),
                }
            }
            return shell::RC_BIEN;
        }
        if dashos::ahora_us() >= hasta {
            o.error(format_args!("{}", tr(2137, "pacman or Flatpak did not finish within 15 minutes or failed (does it exist?): check paq list later")));
            return shell::RC_ERROR;
        }
        o.pulso();
        dashos::dormir_us(2_000_000);
    }
}

/// Pide la tanda `texto` (líneas de la caja Linux) y dice qué pasó si no se hizo. Verdadero si se confirmó y se mandó.
fn tanda_linux(o: &mut Orden, texto: &str) -> bool {
    di!(o, "{}\n", tr(98, "Asking for an administrator password in the system window..."));
    o.vaciar();
    let Some(r) = crate::base::administrar::pedir_tanda(texto.as_bytes()) else {
        o.error(format_args!("{}", tr(99, "sesiones is not answering")));
        return false;
    };
    if r.estado == 0 && r.hechas == r.total && r.total > 0 {
        return true;
    }
    let por = match r.estado {
        dashos::protocolo::sesiones::PROTEGIDO => tr(102, "not confirmed with an administrator password"),
        dashos::protocolo::sesiones::OCUPADO => tr(103, "another batch is already waiting"),
        dashos::protocolo::sesiones::NO_EXISTE => tr(111, "there is no Linux box"),
        _ => tr(105, "it could not be done"),
    };
    o.error(format_args!("{}", trf(106, "nothing done: {} (details in Log)", &[&por])));
    o.resultado2 = r.estado;
    false
}

/// S48: sin `--linux` ni `--flathub`, dónde instalar o quitar cada nombre. `None` si todo es de DashOS (o no hay caja
/// Linux): sigue como siempre. Al instalar, el orden decidido (S48): DashOS si está en sus repositorios; si no, Flathub
/// si hay un programa que se llame así (los que tienen ventana); si no, Arch. Con `--choose`, se enseña dónde está y se
/// pregunta. Al quitar, donde esté instalado.
fn repartir_mundos(o: &mut Orden, que: Que, nombres: &[String], elegir: bool, modo: Modo) -> Option<i32> {
    estado_linux()?;
    let lista = paquetes_linux().unwrap_or_default();
    let instalados: Vec<ml::Paquete> = lista.lines().filter_map(ml::paquete).collect();
    let instalado = |n: &str| instalados.iter().copied().find(|p| p.nombre == n || (p.mundo == Mundo::Flathub && ml::casa_flathub(&n.to_lowercase(), p.nombre, "")));
    let vistas = motor::leer_series(&mut o.s, &Nivel::de_todos());
    let en_repos: Vec<String> = motor::cargar_repos(&mut o.s, &vistas).map(|rs| rs.entradas().map(|(_, x)| x.nombre.clone()).collect()).unwrap_or_default();
    let (mut dashos, mut linux, mut rc) = (Vec::new(), Vec::new(), shell::RC_BIEN);
    for n in nombres {
        if que == Que::Quitar {
            if !instalado_en(o, n).is_empty() {
                dashos.push(n.clone());
            } else if let Some(p) = instalado(n) {
                linux.push((p.mundo, p.nombre.into()));
            } else {
                dashos.push(n.clone());
            }
            continue;
        }
        let de_dashos = en_repos.iter().any(|x| x == n);
        if de_dashos && !elegir {
            dashos.push(n.clone());
            continue;
        }
        if let Some(p) = instalado(n) {
            di!(o, "{}\n", trf(2138, "{} is already installed in the Linux box ({} {}).", &[n, &p.mundo.nombre(), &p.version]));
            continue;
        }
        let t = n.to_lowercase();
        let mut opciones: Vec<(Option<Mundo>, String, String)> = Vec::new();
        if de_dashos {
            opciones.push((None, n.clone(), String::new()));
        }
        if dashos::tanda::texto_de_busqueda_linux(&t) {
            di!(o, "{}\n", trf(2139, "Looking for {} in the Linux box (Flathub and Arch)...", &[n]));
            o.vaciar();
            match pregunta_linux(dashos::protocolo::sesiones::PREGUNTA_BUSCAR, &t, PLAZO_BUSCAR_US) {
                Ok(r) => {
                    let hallados: Vec<ml::Resultado> = r.lines().filter_map(ml::resultado).collect();
                    for x in hallados.iter().filter(|x| x.mundo == Mundo::Flathub && ml::casa_flathub(&t, x.id, x.nombre)).take(3) {
                        opciones.push((Some(Mundo::Flathub), x.id.into(), format!("{} {}", x.version, x.nombre)));
                    }
                    if let Some(x) = hallados.iter().find(|x| x.mundo == Mundo::Arch && x.id == t) {
                        opciones.push((Some(Mundo::Arch), x.id.into(), x.version.into()));
                    }
                }
                Err(e) => di!(o, "{}\n", trf(2140, "Warning: the Linux box did not answer ({}): only DashOS is searched.", &[&e])),
            }
        }
        let elegida = if opciones.len() > 1 && elegir {
            di!(o, "{}\n", trf(2141, "{} is in several places:", &[n]));
            for (i, (m, id, v)) in opciones.iter().enumerate() {
                di!(o, "  {}. {} {} ({})\n", i + 1, id, v, m.map_or("DashOS", |m| m.nombre()));
            }
            di!(o, "{}", trf(2142, "Which one (1-{}, or nothing to skip it)? ", &[&opciones.len()]));
            let l = o.leer_linea().unwrap_or_default();
            l.trim().parse::<usize>().ok().filter(|&i| (1..=opciones.len()).contains(&i)).map(|i| opciones.swap_remove(i - 1))
        } else {
            opciones.into_iter().next()
        };
        match elegida {
            Some((None, id, _)) => dashos.push(id),
            Some((Some(m), id, _)) => linux.push((m, id)),
            None if elegir => {}
            None => {
                o.error(format_args!("{}", trf(2143, "there is no package {} in DashOS, Flathub or Arch", &[n])));
                rc = shell::RC_ERROR;
            }
        }
    }
    if rc != shell::RC_BIEN {
        return Some(rc);
    }
    if linux.is_empty() && !elegir {
        // Todo es de DashOS: como siempre (lo que no exista, lo dice el plan).
        return None;
    }
    if !dashos.is_empty() {
        let (nivel, para) = donde(false);
        rc = if modo.probar { probar(o, que, &nivel, para, &dashos) } else { para_todos(o, que, &dashos, false, modo) };
    }
    if !linux.is_empty() {
        rc = rc.max(en_linux(o, que == Que::Instalar, &linux, modo));
    }
    Some(rc)
}

/// Lo que se espera a que la caja busque (puede tener que arrancar).
const PLAZO_BUSCAR_US: u64 = 180_000_000;

/// Lo que dice el plan de la caja Linux al ponerla al día.
fn plan_linux_al_dia(o: &mut Orden) {
    di!(o, "{}\n", tr(2144, "Plan for the Linux box: upgrade Arch (pacman -Syu, with a snapshot of the box first) and the Flathub programs (flatpak update)."));
}

/// Tras la tanda: espera a que la caja diga que acabó de ponerse al día (hasta 2 horas) y lo dice, con la instantánea.
fn esperar_linux_al_dia(o: &mut Orden, antes: &ml::Estado) -> i32 {
    let t0 = dashos::hora_ns() / 1_000_000_000;
    di!(o, "{}\n", tr(2145, "The Linux box is upgrading (its output goes to the box's log); this can take a while..."));
    o.vaciar();
    let hasta = dashos::ahora_us() + 7_200_000_000;
    loop {
        o.pulso();
        dashos::dormir_us(3_000_000);
        let Some(e) = estado_linux() else { continue };
        if e.acabada > antes.pedidas {
            if let ml::Instantanea::Tomada(f) = e.instantanea
                && f >= t0
            {
                di!(o, "{}\n", trf(2146, "Snapshot of the Linux box taken on {} (UTC), before upgrading Arch: paq rollback --linux goes back to it.", &[&fecha_corta(f)]));
            } else if e.instantanea == ml::Instantanea::SinSitio {
                di!(o, "{}\n", tr(2147, "Warning: the disk of the Linux box has no room for snapshots: Arch was upgraded without one."));
            }
            let mut rc = shell::RC_BIEN;
            if e.pacman == 0 {
                di!(o, "{}\n", tr(2148, "Done: Arch is up to date."));
            } else {
                o.error(format_args!("{}", trf(2149, "pacman -Syu failed (code {}): details in the box's log", &[&e.pacman])));
                rc = shell::RC_ERROR;
            }
            match e.flatpak {
                -1 => {}
                0 => di!(o, "{}\n", tr(2150, "Done: the Flathub programs are up to date.")),
                c => {
                    o.error(format_args!("{}", trf(2151, "flatpak update failed (code {}): details in the box's log", &[&c])));
                    rc = shell::RC_ERROR;
                }
            }
            return rc;
        }
        if dashos::ahora_us() >= hasta {
            o.error(format_args!("{}", tr(2152, "the Linux box did not finish upgrading within 2 hours: look at its log")));
            return shell::RC_ERROR;
        }
    }
}

/// `paq rollback --linux`: la caja, como estaba en su instantánea (la de antes de su última puesta al día). Con Linux
/// apagado se hace ya; si no, al arrancar DashOS otra vez.
fn volver_linux(o: &mut Orden, modo: Modo) -> i32 {
    let Some(e) = estado_linux() else {
        o.error(format_args!("{}", tr(111, "there is no Linux box")));
        return shell::RC_ERROR;
    };
    let ml::Instantanea::Tomada(f) = e.instantanea else {
        let por = match e.instantanea {
            ml::Instantanea::SinSitio => tr(2153, "its disk has no room for snapshots"),
            ml::Instantanea::Llena => tr(2154, "its last snapshot filled up and is no longer valid"),
            _ => tr(2155, "it has no snapshot (one is taken before each upgrade of Arch)"),
        };
        o.error(format_args!("{}", trf(2156, "the Linux box cannot go back: {}", &[&por])));
        return shell::RC_ERROR;
    };
    di!(o, "{}\n", trf(2157, "Plan for the Linux box: go back to its snapshot of {} (UTC). What changed in the box since then is lost.", &[&fecha_corta(f)]));
    if modo.probar {
        di!(o, "{}\n", tr(85, "Nothing done (--dry-run)."));
        return shell::RC_BIEN;
    }
    if !tanda_linux(o, "linux-rollback") {
        return shell::RC_ERROR;
    }
    match estado_linux().map(|e| e.vuelta) {
        Some(ml::Vuelta::Hecha(_)) => {
            di!(o, "{}\n", trf(2158, "Done: the Linux box is back as it was on {} (UTC).", &[&fecha_corta(f)]));
            shell::RC_BIEN
        }
        Some(ml::Vuelta::AlArrancar) => {
            di!(o, "{}\n", tr(2159, "Done: the Linux box is running, so it goes back the next time DashOS starts. Restart the computer when it suits you."));
            shell::RC_BIEN
        }
        _ => {
            o.error(format_args!("{}", tr(2160, "the Linux box could not go back (details in Log)")));
            shell::RC_ERROR
        }
    }
}

fn generaciones(o: &mut Orden, nivel: &Nivel, para: &str) -> u64 {
    let e = match motor::cargar(&mut o.s, nivel) {
        Ok(e) => e,
        Err(f) => return fallar(o, &f),
    };
    avisos(o, &e.avisos);
    if e.generaciones.is_empty() {
        di!(o, "{}\n", trf(116, "No generations yet {}.", &[&para]));
        return o.fin(shell::RC_BIEN);
    }
    di!(o, "{}\n", trf(117, "Generations {}:", &[&para]));
    for g in &e.generaciones {
        let cuando = g.fecha.map_or_else(|| tr(118, "no date").to_string(), fecha_corta);
        let marca = if g.numero == e.generacion.numero { tr(119, " (in use)") } else { "" };
        di!(o, "  {:>3}  {}  {}\n", g.numero, cuando, trf(120, "{}: {} packages{}", &[&cambio::describir(&g.cambio), &g.paquetes.len(), &marca]));
    }
    o.fin(shell::RC_BIEN)
}

/// S48: lo instalado en los mundos, junto: lo de DashOS para todos y para ti (de su generación en uso) y lo de la caja
/// Linux (los paquetes de Arch instalados a petición, que dice la caja: la base es la de pacman). Lo traído por otro
/// paquete no sale (como `pacman -Qe`).
fn lista(o: &mut Orden) -> u64 {
    for (nivel, para) in [(Nivel::de_todos(), tr(121, "DashOS, for everyone (Packages:)")), (Nivel::del_usuario(), tr(122, "DashOS, for you (Home:Packages)"))] {
        let Ok(e) = motor::cargar(&mut o.s, &nivel) else { continue };
        // S48, punto 7: los programas Amiga, aparte (su cajón está en `Amiga/`).
        let amiga = |p: &&paq::generacion::Instalado| e.guardada(&p.nombre, &p.version).is_some_and(|g| motor::es_amiga(&g.ficha.cajon));
        let pedidos: Vec<_> = e.generacion.paquetes.iter().filter(|p| p.motivo == Motivo::Pedido).collect();
        let (de_amiga, de_dashos): (Vec<_>, Vec<_>) = pedidos.into_iter().partition(amiga);
        di!(o, "{}: {}\n", para, de_dashos.len());
        for p in de_dashos {
            di!(o, "  {} {}\n", p.nombre, bonita(&p.version));
        }
        if !de_amiga.is_empty() {
            di!(o, "{}\n", trf(2172, "Amiga, for everyone (Packages:Amiga): {}", &[&de_amiga.len()]));
            for p in de_amiga {
                di!(o, "  {} {}\n", p.nombre, bonita(&p.version));
            }
        }
    }
    match paquetes_linux() {
        Some(t) => {
            let todos: Vec<ml::Paquete> = t.lines().filter_map(ml::paquete).collect();
            for m in [Mundo::Arch, Mundo::Flathub] {
                let de: Vec<&ml::Paquete> = todos.iter().filter(|p| p.mundo == m).collect();
                if m == Mundo::Flathub && de.is_empty() {
                    continue;
                }
                let titulo = match m {
                    Mundo::Arch => trf(123, "Linux (Arch, in the Linux box): {}", &[&de.len()]),
                    Mundo::Flathub => trf(2161, "Linux (Flathub, in the Linux box): {}", &[&de.len()]),
                };
                di!(o, "{}\n", titulo);
                for p in de {
                    di!(o, "  {} {}\n", p.nombre, p.version);
                }
            }
        }
        None => di!(o, "{}\n", tr(124, "Linux: the Linux box has not said yet (it is not there, or it has never started).")),
    }
    o.fin(shell::RC_BIEN)
}

/// S48, paso 3: lo instalado en la caja Linux (una línea por paquete, `mundos_linux::paquete`: de Arch y de Flathub),
/// por `sesiones`. `None` si la caja no lo ha dicho (no está, o nunca arrancó).
pub fn paquetes_linux() -> Option<String> {
    pedir_a_la_caja(&dashos::protocolo::sesiones::PAQUETES_LINUX.to_le_bytes(), 2_000_000).ok()
}

/// S48: una pregunta a la caja Linux (`PREGUNTA_LINUX`): buscar en Arch y en Flathub, o cómo va. Lo que contesta, o el
/// estado (-1 si no contestó en `plazo_us`).
pub fn pregunta_linux(que: u32, texto: &str, plazo_us: u64) -> Result<String, i32> {
    let mut m = Vec::with_capacity(12 + texto.len());
    m.extend_from_slice(&dashos::protocolo::sesiones::PREGUNTA_LINUX.to_le_bytes());
    m.extend_from_slice(&que.to_le_bytes());
    m.extend_from_slice(&(texto.len() as u32).to_le_bytes());
    m.extend_from_slice(texto.as_bytes());
    pedir_a_la_caja(&m, plazo_us)
}

/// Cómo va la caja Linux (`None` si no hay caja).
pub fn estado_linux() -> Option<ml::Estado> {
    pregunta_linux(dashos::protocolo::sesiones::PREGUNTA_ESTADO, "", 2_000_000).ok().map(|t| ml::Estado::de_texto(&t))
}

/// Manda `pedido` a `sesiones` (que lo pasa a la caja) y lee lo que contesta la caja: un i32 (0) y lo que mide, con una
/// memoria solo de leer.
fn pedir_a_la_caja(pedido: &[u8], plazo_us: u64) -> Result<String, i32> {
    const VA_PAQUETES_LINUX: usize = 0x4B_0000_0000;
    let (lectura, suyo) = dashos::canal_crear();
    if dashos::canal_escribir(crate::SESIONES, pedido, &[suyo]) != 0 {
        dashos::cerrar(lectura);
        return Err(-1);
    }
    let mut r = [0u8; 8];
    let mut ll = [0u32; 1];
    let (n, k, _) = dashos::canal_leer_plazo(lectura, &mut r, &mut ll, plazo_us);
    dashos::cerrar(lectura);
    let estado = if n >= 4 { i32::from_le_bytes(r[0..4].try_into().unwrap()) } else { -1 };
    if n != 8 || k != 1 || estado != 0 {
        if k == 1 {
            dashos::cerrar(ll[0]);
        }
        return Err(if estado == 0 { -1 } else { estado });
    }
    let largo = u32::from_le_bytes(r[4..8].try_into().unwrap()) as usize;
    let proyectada = largo <= 4 << 20 && dashos::memoria_proyectar(ll[0], VA_PAQUETES_LINUX, false) == 0;
    dashos::cerrar(ll[0]);
    if !proyectada {
        return Err(-1);
    }
    // SAFETY: la memoria que da la caja, proyectada aquí para leer, de al menos `largo` bytes (lo dice ella).
    let b = unsafe { core::slice::from_raw_parts(VA_PAQUETES_LINUX as *const u8, largo) };
    let t = core::str::from_utf8(b).ok().map(String::from);
    dashos::memoria_quitar(VA_PAQUETES_LINUX);
    t.ok_or(-1)
}

fn repos(o: &mut Orden) -> u64 {
    let Some(rs) = repos_avisando(o, &Nivel::de_todos()) else { return o.fin(shell::RC_ERROR) };
    if rs.repos.is_empty() {
        di!(o, "{}\n", trf(125, "No repositories in {}.", &[&config::REPOSITORIOS]));
    }
    for r in &rs.repos {
        let estado = match rs.fuentes.iter().find(|f| f.repo.nombre == r.nombre) {
            Some(f) => trf(126, "index properly signed, series {}, {} packages", &[&f.indice.serie, &f.indice.entradas.len()]),
            None => tr(127, "its index is not used").to_string(),
        };
        di!(o, "{}  {}  {}\n", r.nombre, r.url, trf(128, "priority {}{}: {}", &[&r.prioridad, &if r.protegido { tr(129, ", protected") } else { "" }, &estado]));
    }
    di!(o, "{}\n", trf(130, "(Adding or removing a repository is an administrator action: the list is {}.)", &[&config::REPOSITORIOS]));
    o.fin(shell::RC_BIEN)
}

fn claves(o: &mut Orden) -> u64 {
    let Some(rs) = repos_avisando(o, &Nivel::de_todos()) else { return o.fin(shell::RC_ERROR) };
    if rs.claves.is_empty() {
        di!(o, "{}\n", trf(131, "No trusted keys in {}.", &[&config::CLAVES]));
    }
    for k in &rs.claves {
        di!(o, "{}  {}\n", k.id, trf(132, "{} for {} ({}): {}", &[&k.uso, &k.repo, &k.fichero, &k.nota]));
    }
    o.fin(shell::RC_BIEN)
}

fn instalado_en(o: &mut Orden, nombre: &str) -> Vec<(&'static str, motor::Guardada, Motivo)> {
    let mut v = Vec::new();
    for (nivel, donde) in [(Nivel::de_todos(), tr(87, "for everyone")), (Nivel::del_usuario(), tr(88, "for you"))] {
        let Ok(e) = motor::cargar(&mut o.s, &nivel) else { continue };
        if let Some(i) = e.instalado(nombre)
            && let Some(g) = e.guardada(nombre, &i.version)
        {
            v.push((donde, g.clone(), i.motivo));
        }
    }
    v
}

fn buscar(o: &mut Orden, texto: &str) -> u64 {
    let Some(rs) = repos_avisando(o, &Nivel::de_todos()) else { return o.fin(shell::RC_ERROR) };
    let t = texto.to_lowercase();
    let mut n = 0;
    let hallados: Vec<(String, String, String, String)> = rs
        .entradas()
        .filter(|(_, x)| casa(&t, &x.nombre, &x.corto))
        // S48, punto 7: los programas Amiga, con su origen a la vista ("Amiga, repositorio").
        .map(|(f, x)| (x.nombre.clone(), bonita(&x.version), if f.amiga { format!("Amiga, {}", f.repo.nombre) } else { f.repo.nombre.clone() }, x.corto.clone()))
        .collect();
    for (nombre, version, repo, corto) in hallados {
        let donde: Vec<&str> = instalado_en(o, &nombre).iter().filter(|x| bonita(&x.1.ficha.version) == version).map(|x| x.0).collect();
        let marca = if donde.is_empty() { String::new() } else { trf(133, " [installed {}]", &[&donde.join(tr(134, " and "))]) };
        di!(o, "{} {} ({}){}: {}\n", nombre, version, repo, marca, corto);
        n += 1;
    }
    // S48: y en la caja Linux (Arch y Flathub), con su origen a la vista. Sin caja, o sin texto, no.
    if dashos::tanda::texto_de_busqueda_linux(&t) && estado_linux().is_some() {
        di!(o, "{}\n", tr(2162, "Searching in the Linux box (Arch and Flathub)..."));
        o.vaciar();
        match pregunta_linux(dashos::protocolo::sesiones::PREGUNTA_BUSCAR, &t, PLAZO_BUSCAR_US) {
            Ok(r) => {
                for x in r.lines().filter_map(ml::resultado) {
                    let marca = if x.instalado { tr(2163, " [installed]") } else { "" };
                    match x.mundo {
                        Mundo::Arch => di!(o, "{} {} (Arch){}: {}\n", x.id, x.version, marca, x.descripcion),
                        Mundo::Flathub => di!(o, "{} {} (Flathub){}: {} - {}\n", x.id, x.version, marca, x.nombre, x.descripcion),
                    }
                    n += 1;
                }
            }
            Err(e) => di!(o, "{}\n", trf(2164, "Warning: the Linux box did not answer ({}).", &[&e])),
        }
    }
    if n == 0 {
        di!(o, "{}\n", trf(135, "Nothing matches \"{}\".", &[&texto]));
    }
    o.fin(shell::RC_BIEN)
}

fn info(o: &mut Orden, nombres: &[String]) -> u64 {
    let Some(rs) = repos_avisando(o, &Nivel::de_todos()) else { return o.fin(shell::RC_ERROR) };
    for nombre in nombres {
        let en_repos: Vec<_> = rs.entradas().filter(|(_, x)| x.nombre == *nombre).map(|(f, x)| (f.repo.nombre.clone(), x.clone())).collect();
        let instalados = instalado_en(o, nombre);
        if en_repos.is_empty() && instalados.is_empty() {
            o.error(format_args!("{}", trf(136, "there is no package {}", &[nombre])));
            continue;
        }
        di!(o, "{}\n", nombre);
        for (repo, x) in &en_repos {
            let tam = if x.tamano < 1024 { format!("{} bytes", x.tamano) } else { format!("{} KB", x.tamano / 1024) };
            di!(o, "  {}\n", trf(137, "In {}: {} ({}): {}", &[repo, &bonita(&x.version), &tam, &x.corto]));
        }
        for (donde, g, motivo) in &instalados {
            let m = &g.manifiesto;
            let de = if *motivo == Motivo::Dependencia { trf(144, "{}; another package needs it", &[&g.ficha.repo]) } else { g.ficha.repo.clone() };
            di!(o, "  {}\n", trf(145, "Installed {}: {} (from {}), in directory {}", &[donde, &bonita(&g.ficha.version), &de, &g.ficha.cajon]));
            di!(o, "  {}\n", trf(140, "Permissions it asks for: {}", &[&if m.permisos.is_empty() { tr(141, "none").to_string() } else { m.permisos.join(", ") }]));
            if !m.assigns.is_empty() {
                let a: Vec<String> = m.assigns.iter().map(|(n, c)| format!("{n} {c}")).collect();
                di!(o, "  {}\n", trf(142, "Assigns: {}", &[&a.join(", ")]));
            }
            di!(o, "  {}\n", tr(143, "Files:"));
            for f in &g.ficha.ficheros {
                di!(o, "    {} ({} bytes)\n", f.ruta, f.tamano);
            }
        }
    }
    o.fin(shell::RC_BIEN)
}

// ---------------------------------------------------------------------------------------------------------------
// Para Hangar (S48, S8: "Hangar es el catálogo y `Paq` es el motor"): lo que lee la ventana, con lo mismo que usan
// `search`, `list` y `update`; y lo que cambia, con la orden misma (`ejecutar`).

/// Si un paquete casa con lo buscado (`t`, ya en minúsculas; vacío, todos): por su nombre o por su descripción.
pub fn casa(t: &str, nombre: &str, corto: &str) -> bool {
    t.is_empty() || nombre.contains(t) || corto.to_lowercase().contains(t)
}

/// Un paquete de los repositorios.
#[derive(Clone, Debug, Default)]
pub struct Disponible {
    pub nombre: String,
    pub version: String,
    pub repo: String,
    pub corto: String,
    pub autor: String,
    /// Lo que se baja y lo que ocupa instalado (0 si el índice no lo dice).
    pub bajada: u64,
    pub ocupa: u64,
    pub permisos: Vec<String>,
    pub seguridad: bool,
    /// S48, punto 7: un programa Amiga (de su índice `m68k-amigaos`).
    pub amiga: bool,
}

/// Lo que hay en los repositorios (los índices comprobados, como `paq search`), y lo que conviene decir: avisos y los
/// repositorios que no se usan, con su porqué.
pub fn disponibles(s: &mut Sistema) -> Result<(Vec<Disponible>, Vec<String>), Fallo> {
    let nivel = Nivel::de_todos();
    let vistas = motor::leer_series(s, &nivel);
    let rs = motor::cargar_repos(s, &vistas)?;
    let mut avisos = rs.avisos.clone();
    for (r, por) in &rs.malos {
        avisos.push(trf(78, "Warning: repository {} is not used: {}.", &[r, por]));
    }
    let v = rs
        .entradas()
        .map(|(f, x)| Disponible {
            nombre: x.nombre.clone(),
            version: bonita(&x.version),
            repo: f.repo.nombre.clone(),
            corto: x.corto.clone(),
            autor: x.autor.clone(),
            bajada: x.tamano,
            ocupa: x.instalado,
            permisos: x.permisos.clone(),
            seguridad: x.seguridad,
            amiga: f.amiga,
        })
        .collect();
    Ok((v, avisos))
}

/// Un paquete instalado con Paq, en un nivel.
#[derive(Clone, Debug, Default)]
pub struct Puesto {
    pub nombre: String,
    pub version: String,
    /// En `Home:Packages` (si no, en `Packages:`).
    pub home: bool,
    /// Pedido por su nombre (si no, lo trajo otro).
    pub pedido: bool,
    pub repo: String,
    pub cajon: String,
    pub corto: String,
    pub permisos: Vec<String>,
    /// Lo que suman sus ficheros.
    pub bytes: u64,
}

/// Lo instalado en los dos niveles (de su generación en uso), como `paq list` y `paq info`.
pub fn instalados(s: &mut Sistema) -> Vec<Puesto> {
    let mut v = Vec::new();
    for home in [false, true] {
        let Ok(e) = motor::cargar(s, &donde(home).0) else { continue };
        for p in &e.generacion.paquetes {
            let g = e.guardada(&p.nombre, &p.version);
            v.push(Puesto {
                nombre: p.nombre.clone(),
                version: bonita(&p.version),
                home,
                pedido: p.motivo == Motivo::Pedido,
                repo: p.repo.clone(),
                cajon: g.map(|g| g.ficha.cajon.clone()).unwrap_or_default(),
                corto: g.map(|g| g.manifiesto.corto.clone()).unwrap_or_default(),
                permisos: g.map(|g| g.manifiesto.permisos.clone()).unwrap_or_default(),
                bytes: g.map_or(0, |g| g.ficha.ficheros.iter().map(|f| f.tamano).sum()),
            });
        }
    }
    v
}

/// Lo que `paq upgrade` subiría en `nivel` (con lo que hay, `e`): sus cambios de versión.
fn pendientes(s: &mut Sistema, nivel: &Nivel, e: &Estado) -> Result<Vec<Cambio>, Fallo> {
    let vistas = motor::leer_series(s, nivel);
    let rs = motor::cargar_repos(s, &vistas)?;
    let p = motor::plan_actualizar(e, &rs, &maquina(), nivel)?;
    Ok(p.cambios.into_iter().filter(|c| matches!(c, Cambio::Actualizar { .. })).collect())
}

/// Una actualización que haría `paq upgrade`.
#[derive(Clone, Debug, Default)]
pub struct Nueva {
    pub nombre: String,
    pub de: String,
    pub a: String,
    pub repo: String,
    pub home: bool,
}

/// Lo que haría `paq upgrade` con los paquetes, en los dos niveles (un nivel sin nada no se mira), y lo que no se pudo
/// mirar, en llano.
pub fn actualizables(s: &mut Sistema) -> (Vec<Nueva>, Vec<String>) {
    let (mut v, mut malos) = (Vec::new(), Vec::new());
    for home in [false, true] {
        let nivel = donde(home).0;
        let Ok(e) = motor::cargar(s, &nivel) else { continue };
        if e.generacion.paquetes.is_empty() {
            continue;
        }
        match pendientes(s, &nivel, &e) {
            Ok(cs) => {
                for c in cs {
                    if let Cambio::Actualizar { nombre, de, a, repo } = c {
                        v.push(Nueva { nombre, de: bonita(&de), a: bonita(&a), repo, home });
                    }
                }
            }
            Err(f) => malos.push(format!("{}", f)),
        }
    }
    (v, malos)
}

/// La imagen de `SYS:` respecto a la publicada, como la mira `paq upgrade`; `None` si no hay de dónde bajarla. Y, si
/// el último arranque volvió a la de antes, cuál falló y cuál está.
pub fn estado_sistema(s: &mut Sistema) -> Option<(Result<paq::sistema::Estado, Fallo>, Option<(String, String)>)> {
    use paq::sistema as sis;
    let url = sis::origen(s)?;
    let vuelta = sis::vuelta_atras(s, sis::CAJON);
    Some((sis::mirar(s, &url, sis::CAJON), vuelta))
}

/// Hace `paq <args>` en `o` (sin Shell: lo que dice va a `o.salida`), por la misma vía que la orden: lo de todos con
/// la tanda de `guardian`, lo de cada uno aquí. Devuelve su código (`shell::RC_BIEN` si salió bien).
pub fn ejecutar(o: &mut Orden, args: &str) -> u64 {
    o.args = args.into();
    o.resultado2 = 0;
    principal(o)
}

// ---------------------------------------------------------------------------------------------------------------
// El servicio.

/// Lo que le manda `sesiones` (sin marca, por la copia del canal que le da `inicio`): aplicar las líneas confirmadas
/// de una tanda. Cabecera de 32 bytes: orden (u32), lo que mide el texto (u32), el usuario que la pidió (u32) y el
/// nombre del programa (16); llaves: por dónde contestar y la memoria con el texto (las líneas, solo para leer).
pub const APLICAR: u32 = 1;
/// Lo más que mide el texto de una tanda (`dashos::tanda::MAX_TEXTO`).
const MAX_TEXTO: usize = 4096;
const VA_TEXTO: usize = 0x4A_0000_0000;

/// La respuesta: estado (i32: 0 o el de `Fallo`), cuántas líneas (u32), la generación nueva (u64) y, detrás, el
/// porqué en llano si no se hizo (hasta 200 bytes).
fn contestar(llave: u32, estado: i32, lineas: u32, generacion: u64, por: &str) {
    let mut r = [0u8; 224];
    r[0..4].copy_from_slice(&estado.to_le_bytes());
    r[4..8].copy_from_slice(&lineas.to_le_bytes());
    r[8..16].copy_from_slice(&generacion.to_le_bytes());
    let mut n = por.len().min(200);
    while !por.is_char_boundary(n) {
        n -= 1;
    }
    r[24..24 + n].copy_from_slice(&por.as_bytes()[..n]);
    dashos::canal_escribir(llave, &r[..24 + n], &[]);
    dashos::cerrar(llave);
}

/// Una tanda confirmada: sus líneas de paquetes, en el nivel de todos, y después la de la imagen de `SYS:`, si la hay
/// (`system-upgrade <versión> <serie>`). Si los paquetes fallan, la imagen no se prepara.
fn hacer_tanda(s: &mut Sistema, texto: &str, quien: &str) -> Result<u32, Fallo> {
    let (de_sistema, de_paquetes): (Vec<&str>, Vec<&str>) = texto.lines().filter(|l| !l.trim().is_empty()).partition(|l| l.starts_with("system-upgrade "));
    let n = if de_paquetes.is_empty() {
        motor::cargar(s, &Nivel::de_todos()).map(|e| e.generacion.numero).unwrap_or(0)
    } else {
        hacer_paquetes(s, &de_paquetes.join("\n"), quien)?
    };
    for l in de_sistema {
        let mut p = l.split(' ').skip(1);
        let (Some(version), Some(serie), None) = (p.next(), p.next().and_then(|x| x.parse::<u64>().ok()), p.next()) else {
            return Err(Fallo::Plan(alloc::vec!["una línea de la tanda no se entiende".into()]));
        };
        preparar_sistema(s, version, serie)?;
    }
    Ok(n)
}

/// El cajón de las imágenes de `SYS:` para el servicio (`State/System`, su raíz 2, para escribir).
const CAJON_SISTEMA: &str = "SystemUpdate:";

/// Prepara la imagen de `SYS:` de la serie `serie` para el siguiente arranque (`paq::sistema::preparar`).
fn preparar_sistema(s: &mut Sistema, version: &str, serie: u64) -> Result<(), Fallo> {
    let url = paq::sistema::origen(s).ok_or_else(|| Fallo::AunNo(format!("know where to download the system image from ({})", paq::sistema::ORIGEN)))?;
    let t0 = dashos::ahora_us();
    let p = paq::sistema::preparar(s, CAJON_SISTEMA, &url, serie)?;
    dashos::println!(
        "  [paq] SYS: la versión {} ({}) queda preparada para el siguiente arranque: {} ficheros copiados de SYS:, {} bajados ({} KB), en {} ms",
        p.version,
        version,
        p.copiados,
        p.bajados,
        p.bytes_bajados / 1024,
        (dashos::ahora_us() - t0) / 1000
    );
    Ok(())
}

/// Las líneas de paquetes de una tanda, en el nivel de todos.
fn hacer_paquetes(s: &mut Sistema, texto: &str, quien: &str) -> Result<u32, Fallo> {
    let nivel = Nivel::de_todos();
    let primera = texto.lines().next().unwrap_or("");
    let limpiar = match primera {
        "clean all" => Some(Conservar::Actual),
        "clean previous" => Some(Conservar::Anterior),
        _ => None,
    };
    let cambios = match limpiar {
        Some(_) if texto.lines().filter(|l| !l.trim().is_empty()).count() == 1 => Vec::new(),
        Some(_) => return Err(Fallo::Plan(alloc::vec!["clean va solo en su tanda".into()])),
        None => cambio::leer_lineas(texto).ok_or_else(|| Fallo::Plan(alloc::vec!["una línea de la tanda no se entiende".into()]))?,
    };
    motor::cerrar(s, &nivel, &texto_cerrojo(quien))?;
    let r = (|| -> Result<u32, Fallo> {
        let (mut e, _) = motor::poner_en_orden(s, &nivel)?;
        if let Some(c) = limpiar {
            let l = motor::limpiar(s, &nivel, &mut e, c)?;
            dashos::println!("  [paq] limpio: {} generaciones y {} versiones fuera ({} KB)", l.generaciones, l.versiones, l.bytes / 1024);
            return Ok(e.generacion.numero);
        }
        let vistas = motor::leer_series(s, &nivel);
        let rs = motor::cargar_repos(s, &vistas)?;
        for (r, por) in &rs.malos {
            dashos::println!("  [paq] el repositorio {} no se usa: {}", r, por);
        }
        let pedidos: Vec<String> = cambios
            .iter()
            .filter(|c| matches!(c, Cambio::Volver { .. } | Cambio::Instalar { motivo: Motivo::Pedido, .. }))
            .map(|c| c.nombre().to_string())
            .collect();
        let frase = cambio::para_generacion(&cambios);
        let n = motor::aplicar(s, &nivel, &mut e, &rs, &maquina(), &cambios, &pedidos, &frase)?;
        motor::guardar_series(s, &nivel, &vistas, &rs.series)?;
        motor::limpiar(s, &nivel, &mut e, Conservar::Solo)?;
        Ok(n)
    })();
    motor::abrir(s, &nivel);
    r
}

/// El servicio `paq`: `archivos`, la llave del servicio de archivos (raíz 0, `Packages`, para leer y escribir; raíz 1,
/// el disco, para leer: `SYS:`); `canal`, la de su canal, que solo tiene `sesiones`; `red`, la del servicio de red, si
/// la hay (para los repositorios `http://`).
pub fn servicio(archivos: u32, canal: u32, red_: Option<u32>) -> u64 {
    red::poner_llave(red_);
    let Some(fs) = Archivos::abrir_por(archivos) else {
        // Sin disco (o sin `Packages` en él) no hay nada que hacer; pero no se acaba, para que `inicio` no lo relance
        // una y otra vez: se queda contestando que no a lo que llegue.
        dashos::println!("  [paq] sin el servicio de archivos (o sin Packages en el disco): no instala nada");
        let mut m = [0u8; 256];
        let mut ll = [0u32; 4];
        loop {
            let (n, k, _) = dashos::canal_leer_marca(canal, &mut m, &mut ll);
            if n < 0 {
                dashos::dormir_us(1_000_000);
                continue;
            }
            for (i, &l) in ll[..k].iter().enumerate() {
                if i == 0 {
                    contestar(l, Fallo::Disco(a::NO_EXISTE, String::new()).estado(), 0, 0, "no hay disco para los paquetes");
                } else {
                    dashos::cerrar(l);
                }
            }
        }
    };
    let tabla = Tabla::desde(b"*Packages=@0\n*SYS=@1\n*SystemUpdate=@2\n").unwrap_or_default();
    let mut s = Sistema::con(fs, tabla, "Packages:");
    let nivel = Nivel::de_todos();
    // Al arrancar: nadie más escribe en `Packages:`, así que un cerrojo que haya es de antes de reiniciar.
    if let Some(q) = motor::quien_cierra(&mut s, &nivel) {
        dashos::println!("  [paq] el cerrojo de antes de arrancar ({}) se quita", q);
        motor::abrir(&mut s, &nivel);
    }
    match motor::poner_en_orden(&mut s, &nivel) {
        Ok((e, ar)) => {
            for x in &e.avisos {
                dashos::println!("  [paq] aviso: {}", x);
            }
            dashos::println!(
                "  [paq] Packages: en orden: generación {}, {} paquetes; de una transacción cortada, {} restos borrados y {} cajones movidos",
                e.generacion.numero,
                e.generacion.paquetes.len(),
                ar.borrados,
                ar.movidos
            );
        }
        Err(f) => dashos::println!("  [paq] Packages: no se puede poner en orden: {}", f),
    }
    // La imagen de `SYS:`: cuál está en uso y cuál preparada; lo que dejó a medias una preparación cortada se tira.
    if paq::sistema::barrer(&mut s, CAJON_SISTEMA) {
        dashos::println!("  [paq] SYS: se tira una imagen a medio preparar (de antes de apagar)");
    }
    match (paq::sistema::en_uso(&mut s), paq::sistema::preparada(&mut s, CAJON_SISTEMA)) {
        (Some(u), Some(p)) => dashos::println!("  [paq] SYS: versión {} (serie {}); preparada la {} (serie {}) para el siguiente arranque", u.version, u.serie, p.version, p.serie),
        (Some(u), None) => dashos::println!("  [paq] SYS: versión {} (serie {})", u.version, u.serie),
        (None, _) => {}
    }
    let mut m = [0u8; 256];
    let mut ll = [0u32; 4];
    loop {
        let (n, k, marca) = dashos::canal_leer_marca(canal, &mut m, &mut ll);
        if n < 0 {
            dashos::dormir_us(10_000);
            continue;
        }
        let (n, k) = (n as usize, k);
        // Solo `sesiones`, sin marca, con su cabecera y sus dos llaves.
        let de_sesiones = marca == 0 && n >= 32 && k == 2 && u32::from_le_bytes(m[0..4].try_into().unwrap()) == APLICAR;
        if !de_sesiones {
            dashos::println!("  [paq] un mensaje que no es de sesiones (marca {}): no se atiende", marca);
            for &l in &ll[..k] {
                dashos::cerrar(l);
            }
            continue;
        }
        let largo = u32::from_le_bytes(m[4..8].try_into().unwrap()) as usize;
        let uid = u32::from_le_bytes(m[8..12].try_into().unwrap());
        let programa = String::from_utf8_lossy(&m[12..28]).trim_end_matches('\0').to_string();
        let (respuesta, memoria) = (ll[0], ll[1]);
        let mut texto = alloc::vec![0u8; largo.min(MAX_TEXTO)];
        let leido = largo <= MAX_TEXTO && dashos::memoria_proyectar(memoria, VA_TEXTO, false) == 0 && {
            // SAFETY: recién proyectada aquí, para leer, con al menos `largo` bytes (lo comprobó `sesiones` al
            // copiarla); se quita en seguida.
            let n = texto.len();
            texto.copy_from_slice(unsafe { core::slice::from_raw_parts(VA_TEXTO as *const u8, n) });
            dashos::memoria_quitar(VA_TEXTO);
            true
        };
        dashos::cerrar(memoria);
        let lineas = String::from_utf8_lossy(&texto).lines().filter(|l| !l.trim().is_empty()).count() as u32;
        let r = match (leido, core::str::from_utf8(&texto)) {
            (true, Ok(t)) => hacer_tanda(&mut s, t, &format!("tanda de {programa}")),
            _ => Err(Fallo::Plan(alloc::vec!["la tanda no se pudo leer".into()])),
        };
        match r {
            Ok(g) => {
                dashos::println!("  [paq] tanda de {} (usuario {}): hecha, generación {}", programa, uid, g);
                contestar(respuesta, 0, lineas, g as u64, "");
            }
            Err(f) => {
                let por = format!("{}", f);
                dashos::println!("  [paq] tanda de {} (usuario {}): no se hace: {}", programa, uid, por);
                contestar(respuesta, f.estado(), lineas, 0, &por);
            }
        }
    }
}
