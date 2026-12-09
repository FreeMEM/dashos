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

use crate::{Archivos, Orden, Sistema, di};

use crate::opciones::{self as op, Opcion, Suborden};

/// S54: las subórdenes y las opciones, al estilo de apt (`paq install --home x`). De aquí salen el reparto y la ayuda.
/// Los nombres, en inglés, como las demás órdenes del Shell (lo pidió el usuario, 2026-12-09); lo que dice, en el
/// idioma del sistema.
pub const TABLA: op::Tabla = op::Tabla {
    orden: "paq",
    uso: "<orden> [opciones] [nombres...]",
    resumen: "Paq, el gestor de paquetes de DashOS.",
    subordenes: &[
        Suborden { nombre: "install", alias: &["in"], args: "<nombres...>", ayuda: "instala paquetes" },
        Suborden { nombre: "remove", alias: &["rm"], args: "<nombres...>", ayuda: "quita paquetes y lo que ya no haga falta" },
        Suborden { nombre: "search", alias: &["se"], args: "[texto]", ayuda: "busca en los repositorios" },
        Suborden { nombre: "info", alias: &[], args: "<nombres...>", ayuda: "versión, permisos y ficheros de un paquete" },
        Suborden { nombre: "list", alias: &["ls"], args: "", ayuda: "lo instalado a petición, en DashOS y en la caja Linux" },
        Suborden { nombre: "update", alias: &[], args: "", ayuda: "lee los índices y dice cuántos se pueden actualizar" },
        Suborden { nombre: "upgrade", alias: &["up"], args: "", ayuda: "pone al día lo instalado" },
        Suborden { nombre: "generations", alias: &["gen"], args: "", ayuda: "la lista de generaciones" },
        Suborden { nombre: "rollback", alias: &["back"], args: "[N]", ayuda: "vuelve a la generación de antes, o a la N" },
        Suborden { nombre: "clean", alias: &[], args: "", ayuda: "borra las versiones viejas (menos la de ahora y la de antes)" },
        Suborden { nombre: "repos", alias: &[], args: "", ayuda: "los repositorios" },
        Suborden { nombre: "keys", alias: &[], args: "", ayuda: "las claves de confianza" },
        Suborden { nombre: "help", alias: &[], args: "", ayuda: "esta ayuda" },
    ],
    opciones: &[
        Opcion { corta: None, larga: "home", valor: "", ayuda: "para ti (Home:Packages), sin administrador" },
        Opcion { corta: None, larga: "linux", valor: "", ayuda: "con install y remove: en la caja Linux (pacman)" },
        Opcion { corta: Some('a'), larga: "all", valor: "", ayuda: "con clean: guarda solo la generación de ahora" },
        Opcion { corta: Some('n'), larga: "dry-run", valor: "", ayuda: "enseña el plan y no hace nada" },
        Opcion { corta: Some('q'), larga: "quiet", valor: "", ayuda: "sin el plan: solo los avisos y el resultado" },
        Opcion { corta: Some('y'), larga: "yes", valor: "", ayuda: "no hace falta: Paq no pregunta en la terminal (como apt -y)" },
    ],
};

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
fn maquina() -> Maquina {
    Maquina::default()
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
    if home { (Nivel::del_usuario(), "para ti (Home:Packages)") } else { (Nivel::de_todos(), "para todos (Packages:)") }
}

fn avisos(o: &mut Orden, v: &[String]) {
    for x in v {
        di!(o, "Aviso: {}.\n", x);
    }
}

fn repos_avisando(o: &mut Orden, nivel: &Nivel) -> Option<Repos> {
    let vistas = motor::leer_series(&mut o.s, nivel);
    match motor::cargar_repos(&mut o.s, &vistas) {
        Ok(rs) => {
            avisos(o, &rs.avisos);
            for (r, por) in &rs.malos {
                di!(o, "Aviso: el repositorio {} no se usa: {}.\n", r, por);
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
    o.error(format_args!("{}", f));
    o.resultado2 = f.estado();
    o.fin(shell::RC_ERROR)
}

pub fn principal(o: &mut Orden) -> u64 {
    let l = o.opciones(&TABLA);
    let Some(primera) = l.args.first() else {
        o.mal_uso(&TABLA, format_args!("falta qué hacer: install, remove, search, list, upgrade..."));
    };
    let Some(que) = op::suborden(&TABLA, primera).and_then(|x| que_es(x.nombre)) else {
        o.mal_uso(&TABLA, format_args!("orden desconocida: {}", primera));
    };
    let nombres: Vec<String> = l.args[1..].to_vec();
    let (home, todo, linux) = (l.si("home"), l.si("all"), l.si("linux"));
    let modo = Modo { callado: l.si("quiet"), probar: l.si("dry-run") };
    let (nivel, para) = donde(home);
    match que {
        Que::Ayuda => {
            let a = op::ayuda(&TABLA);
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
                o.mal_uso(&TABLA, format_args!("¿qué paquete? paq {} <nombre>", primera.to_ascii_lowercase()));
            }
            if linux && matches!(que, Que::Instalar | Que::Quitar) {
                return en_linux(o, que == Que::Instalar, &nombres, modo);
            }
            if linux {
                o.error(format_args!("en la caja Linux, Paq solo instala y quita (actualizar es pacman -Syu, con su instantánea: aún no)"));
                return o.fin(shell::RC_ERROR);
            }
            if modo.probar {
                return probar(o, que, &nivel, para, &nombres);
            }
            if home { en_home(o, que, &nombres, todo, modo) } else { para_todos(o, que, &nombres, todo, modo) }
        }
    }
}

/// `--dry-run`: el plan, sin cerrojo ni tanda, y nada más. Solo lee (lo que dejó a medias una transacción cortada se
/// arregla en la de verdad).
fn probar(o: &mut Orden, que: Que, nivel: &Nivel, para: &str, nombres: &[String]) -> u64 {
    if que == Que::Limpiar {
        o.error(format_args!("clean no tiene --dry-run"));
        return o.fin(shell::RC_ERROR);
    }
    let r = motor::cargar(&mut o.s, nivel).and_then(|e| {
        avisos(o, &e.avisos);
        planear(o, que, &e, nivel, nombres)
    });
    match r {
        Ok((p, _)) if p.cambios.is_empty() => di!(o, "No hay nada que cambiar.\n"),
        Ok((p, _)) => {
            plan_en_pantalla(o, para, &p);
            di!(o, "No se hace nada (--dry-run).\n");
        }
        Err(f) => return fallar(o, &f),
    }
    o.fin(shell::RC_BIEN)
}

/// `update`, como `apt update`: lee y comprueba los índices de los repositorios (las firmas, la serie) y dice
/// cuántos de lo instalado tienen versión nueva. Paq los lee en cada transacción, así que no guarda nada.
fn leer_indices(o: &mut Orden) -> u64 {
    let Some(rs) = repos_avisando(o, &Nivel::de_todos()) else { return o.fin(shell::RC_ERROR) };
    for f in &rs.fuentes {
        di!(o, "Leído {}: serie {}, {} paquetes.\n", f.repo.nombre, f.indice.serie, f.indice.entradas.len());
    }
    for (nivel, para, opcion) in [(Nivel::de_todos(), "para todos", ""), (Nivel::del_usuario(), "para ti", " --home")] {
        let Ok(e) = motor::cargar(&mut o.s, &nivel) else { continue };
        if e.generacion.paquetes.is_empty() {
            continue;
        }
        let vistas = motor::leer_series(&mut o.s, &nivel);
        let n = match motor::cargar_repos(&mut o.s, &vistas).and_then(|rs| motor::plan_actualizar(&e, &rs, &maquina(), &nivel)) {
            Ok(p) => p.cambios.iter().filter(|c| matches!(c, Cambio::Actualizar { .. })).count(),
            Err(f) => {
                di!(o, "Aviso: {}: {}.\n", para, f);
                continue;
            }
        };
        if n == 0 {
            di!(o, "Lo instalado {} está al día.\n", para);
        } else {
            di!(o, "Con versión nueva {}: {} (paq upgrade{}).\n", para, n, opcion);
        }
    }
    o.fin(shell::RC_BIEN)
}

/// El plan de `que` sobre lo que hay: la propuesta y la frase de la generación.
fn planear(o: &mut Orden, que: Que, e: &Estado, nivel: &Nivel, nombres: &[String]) -> Result<(motor::Propuesta, String), Fallo> {
    match que {
        Que::Instalar => {
            let rs = repos_avisando(o, nivel).ok_or(Fallo::AunNo("leer los repositorios".into()))?;
            let p = motor::plan_instalar(e, &rs, &maquina(), nivel, nombres)?;
            Ok((p, format!("Instalar {}", nombres.join(", "))))
        }
        Que::Actualizar => {
            let rs = repos_avisando(o, nivel).ok_or(Fallo::AunNo("leer los repositorios".into()))?;
            Ok((motor::plan_actualizar(e, &rs, &maquina(), nivel)?, "Actualizar".into()))
        }
        Que::Quitar => Ok((motor::plan_quitar(e, nivel, nombres)?, format!("Quitar {}", nombres.join(", ")))),
        Que::Volver => {
            let n = match nombres.first() {
                None => None,
                Some(x) => Some(x.parse::<u32>().map_err(|_| Fallo::Plan(alloc::vec![format!("{x} no es el número de una generación")]))?),
            };
            let (p, a) = motor::plan_volver(e, nivel, n)?;
            Ok((p, format!("Volver a la generación {a}")))
        }
        _ => unreachable!(),
    }
}

fn plan_en_pantalla(o: &mut Orden, para: &str, p: &motor::Propuesta) {
    avisos(o, &p.avisos);
    di!(o, "Plan {}:\n", para);
    for (i, c) in p.cambios.iter().enumerate() {
        di!(o, "  {}. {}\n", i + 1, c.frase());
    }
}

/// Lo del usuario: lo hace la orden, con su cerrojo.
fn en_home(o: &mut Orden, que: Que, nombres: &[String], todo: bool, modo: Modo) -> u64 {
    let (nivel, para) = donde(true);
    let quien = texto_cerrojo("Paq");
    if let Err(Fallo::Ocupado(_)) = motor::cerrar(&mut o.s, &nivel, &quien) {
        match motor::quien_cierra(&mut o.s, &nivel) {
            Some(t) if cerrojo_viejo(&t) => {
                di!(o, "Aviso: un Paq anterior no acabó (su cerrojo es viejo): se sigue.\n");
                motor::abrir(&mut o.s, &nivel);
                if let Err(f) = motor::cerrar(&mut o.s, &nivel, &quien) {
                    return fallar(o, &f);
                }
            }
            _ => return fallar(o, &Fallo::Ocupado(nivel.raiz.clone())),
        }
    }
    let r = (|| -> Result<String, Fallo> {
        let (mut e, arreglo) = motor::poner_en_orden(&mut o.s, &nivel)?;
        avisos(o, &e.avisos);
        if arreglo.borrados + arreglo.movidos > 0 {
            di!(o, "Aviso: una transacción anterior se cortó: se termina la generación {} ({} cajones movidos, {} restos borrados).\n", e.generacion.numero, arreglo.movidos, arreglo.borrados);
        }
        if que == Que::Limpiar {
            let l = motor::limpiar(&mut o.s, &nivel, &mut e, if todo { Conservar::Actual } else { Conservar::Anterior })?;
            return Ok(format!("Limpio: {} generaciones y {} versiones guardadas fuera ({} KB).", l.generaciones, l.versiones, l.bytes / 1024));
        }
        let (p, _) = planear(o, que, &e, &nivel, nombres)?;
        if p.cambios.is_empty() {
            return Ok("No hay nada que cambiar.".into());
        }
        // Lo que cambió, como en lo de todos: una frase por cambio.
        let frase = p.cambios.iter().map(Cambio::frase).collect::<Vec<_>>().join("; ");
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
        Ok(format!("Hecho: generación {n} de Home:Packages."))
    })();
    motor::abrir(&mut o.s, &nivel);
    match r {
        Ok(t) => {
            di!(o, "{}\n", t);
            o.fin(shell::RC_BIEN)
        }
        Err(f) => fallar(o, &f),
    }
}

/// Lo de todos: el plan aquí, y lo hace el servicio tras la contraseña de un administrador.
fn para_todos(o: &mut Orden, que: Que, nombres: &[String], todo: bool, modo: Modo) -> u64 {
    let (nivel, para) = donde(false);
    let lineas: Vec<String> = if que == Que::Limpiar {
        alloc::vec![format!("clean {}", if todo { "all" } else { "previous" })]
    } else {
        let e = match motor::cargar(&mut o.s, &nivel) {
            Ok(e) => e,
            Err(f) => return fallar(o, &f),
        };
        avisos(o, &e.avisos);
        let (p, _) = match planear(o, que, &e, &nivel, nombres) {
            Ok(x) => x,
            Err(f) => return fallar(o, &f),
        };
        if p.cambios.is_empty() {
            avisos(o, &[]);
            di!(o, "No hay nada que cambiar.\n");
            return o.fin(shell::RC_BIEN);
        }
        if modo.callado {
            avisos(o, &p.avisos);
        } else {
            plan_en_pantalla(o, para, &p);
        }
        p.cambios.iter().map(Cambio::linea).collect()
    };
    if let Some(l) = lineas.iter().find(|l| l.len() > cambio::MAX_LINEA) {
        return fallar(o, &Fallo::AunNo(format!("pedir un cambio tan largo ({} letras)", l.len())));
    }
    if !modo.callado {
        di!(o, "Se pide en la ventana del sistema la contraseña de un administrador...\n");
    }
    o.vaciar();
    let texto = lineas.join("\n");
    let Some(r) = crate::base::administrar::pedir_tanda(texto.as_bytes()) else {
        o.error(format_args!("sesiones no contesta"));
        return o.fin(shell::RC_ERROR);
    };
    if r.estado == 0 && r.hechas == r.total && r.total > 0 {
        let n = r.de_cada[0].1;
        if que == Que::Limpiar {
            di!(o, "Hecho: limpio.\n");
        } else {
            di!(o, "Hecho: generación {} de Packages:.\n", n);
        }
        return o.fin(shell::RC_BIEN);
    }
    let e = r.estado;
    let por = fallo::texto_de_estado(e).unwrap_or(match e {
        dashos::protocolo::sesiones::PROTEGIDO => "no se confirmó con la contraseña de un administrador",
        dashos::protocolo::sesiones::OCUPADO => "ya hay otra tanda esperando",
        dashos::protocolo::sesiones::NO_EXISTE => "sesiones no conoce esa acción",
        _ => "no se pudo",
    });
    o.error(format_args!("no se hace nada: {} (el detalle, en Registro)", por));
    o.resultado2 = e;
    o.fin(shell::RC_ERROR)
}

/// S48, paso 5: instalar o quitar paquetes de Arch en la caja Linux (`--linux`). Como lo de todos: la tanda, con la
/// contraseña de un administrador (`linux-install`, `linux-remove`); `sesiones` se la pasa a la caja, cuyo agente lo
/// hace con `pacman`. Luego se espera a verlo en lo que dice el gancho de `pacman` (`PAQUETES_LINUX`).
fn en_linux(o: &mut Orden, instalar: bool, nombres: &[String], modo: Modo) -> u64 {
    if let Some(malo) = nombres.iter().find(|n| !dashos::tanda::palabra_de_pacman(n)) {
        o.error(format_args!("\"{}\" no es el nombre de un paquete de Arch (letras minúsculas, cifras y @ . _ + -)", malo));
        return o.fin(shell::RC_ERROR);
    }
    let accion = if instalar { "linux-install" } else { "linux-remove" };
    let texto = nombres.iter().map(|n| format!("{accion} {n}")).collect::<Vec<_>>().join("\n");
    if !modo.callado || modo.probar {
        di!(o, "Plan para la caja Linux (Arch, con pacman):\n");
        for (i, n) in nombres.iter().enumerate() {
            di!(o, "  {}. {} {}\n", i + 1, if instalar { "Instalar" } else { "Quitar" }, n);
        }
    }
    if modo.probar {
        di!(o, "No se hace nada (--dry-run).\n");
        return o.fin(shell::RC_BIEN);
    }
    if !modo.callado {
        di!(o, "Se pide en la ventana del sistema la contraseña de un administrador...\n");
    }
    o.vaciar();
    let Some(r) = crate::base::administrar::pedir_tanda(texto.as_bytes()) else {
        o.error(format_args!("sesiones no contesta"));
        return o.fin(shell::RC_ERROR);
    };
    if !(r.estado == 0 && r.hechas == r.total && r.total > 0) {
        let por = match r.estado {
            dashos::protocolo::sesiones::PROTEGIDO => "no se confirmó con la contraseña de un administrador",
            dashos::protocolo::sesiones::OCUPADO => "ya hay otra tanda esperando",
            dashos::protocolo::sesiones::NO_EXISTE => "no hay caja Linux",
            _ => "no se pudo",
        };
        o.error(format_args!("no se hace nada: {} (el detalle, en Registro)", por));
        o.resultado2 = r.estado;
        return o.fin(shell::RC_ERROR);
    }
    if !modo.callado {
        di!(o, "Pedido a la caja Linux: pacman lo hace ahora (lo que dice, en el registro de la caja).\n");
    }
    o.vaciar();
    // Se mira cada 2 s, hasta 5 minutos (la caja puede estar arrancando, y pacman baja de la red).
    let esta = |t: &str, n: &str| t.lines().any(|l| l.split('\t').next() == Some(n));
    let hasta = dashos::ahora_us() + 300_000_000;
    loop {
        let t = paquetes_linux().unwrap_or_default();
        if nombres.iter().all(|n| esta(&t, n) == instalar) {
            for n in nombres {
                match t.lines().find(|l| l.split('\t').next() == Some(n.as_str())) {
                    Some(l) => di!(o, "Hecho: {} {} en la caja Linux.\n", n, l.split('\t').nth(1).unwrap_or("")),
                    None => di!(o, "Hecho: {} quitado de la caja Linux.\n", n),
                }
            }
            return o.fin(shell::RC_BIEN);
        }
        if dashos::ahora_us() >= hasta {
            o.error(format_args!("pacman no ha acabado en 5 minutos o no pudo (¿no existe el paquete?): mira paq list luego"));
            return o.fin(shell::RC_ERROR);
        }
        dashos::dormir_us(2_000_000);
    }
}

fn generaciones(o: &mut Orden, nivel: &Nivel, para: &str) -> u64 {
    let e = match motor::cargar(&mut o.s, nivel) {
        Ok(e) => e,
        Err(f) => return fallar(o, &f),
    };
    avisos(o, &e.avisos);
    if e.generaciones.is_empty() {
        di!(o, "Aún no hay ninguna generación {}.\n", para);
        return o.fin(shell::RC_BIEN);
    }
    di!(o, "Generaciones {}:\n", para);
    for g in &e.generaciones {
        let cuando = g.fecha.map_or_else(|| "sin fecha".to_string(), fecha_corta);
        let marca = if g.numero == e.generacion.numero { " (en uso)" } else { "" };
        di!(o, "  {:>3}  {}  {}: {} paquetes{}\n", g.numero, cuando, g.cambio, g.paquetes.len(), marca);
    }
    o.fin(shell::RC_BIEN)
}

/// S48: lo instalado en los mundos, junto: lo de DashOS para todos y para ti (de su generación en uso) y lo de la caja
/// Linux (los paquetes de Arch instalados a petición, que dice la caja: la base es la de pacman). Lo traído por otro
/// paquete no sale (como `pacman -Qe`).
fn lista(o: &mut Orden) -> u64 {
    for (nivel, para) in [(Nivel::de_todos(), "DashOS, para todos (Packages:)"), (Nivel::del_usuario(), "DashOS, para ti (Home:Packages)")] {
        let Ok(e) = motor::cargar(&mut o.s, &nivel) else { continue };
        let pedidos: Vec<_> = e.generacion.paquetes.iter().filter(|p| p.motivo == Motivo::Pedido).collect();
        di!(o, "{}: {}\n", para, pedidos.len());
        for p in pedidos {
            di!(o, "  {} {}\n", p.nombre, bonita(&p.version));
        }
    }
    match paquetes_linux() {
        Some(t) => {
            di!(o, "Linux (Arch, en la caja Linux): {}\n", t.lines().count());
            for l in t.lines() {
                let (n, v) = l.split_once('\t').unwrap_or((l, ""));
                di!(o, "  {} {}\n", n, v);
            }
        }
        None => di!(o, "Linux: la caja Linux no lo ha dicho aún (no está, o no ha arrancado nunca).\n"),
    }
    o.fin(shell::RC_BIEN)
}

/// S48, paso 3: los paquetes de Arch de la caja Linux ("nombre\tversión" por línea), por `sesiones`.
fn paquetes_linux() -> Option<String> {
    use dashos::protocolo::sesiones as s;
    const VA_PAQUETES_LINUX: usize = 0x4B_0000_0000;
    let (lectura, suyo) = dashos::canal_crear();
    if dashos::canal_escribir(crate::SESIONES, &s::PAQUETES_LINUX.to_le_bytes(), &[suyo]) != 0 {
        dashos::cerrar(lectura);
        return None;
    }
    let mut r = [0u8; 8];
    let mut ll = [0u32; 1];
    let (n, k, _) = dashos::canal_leer_plazo(lectura, &mut r, &mut ll, 2_000_000);
    dashos::cerrar(lectura);
    if n != 8 || k != 1 || i32::from_le_bytes(r[0..4].try_into().unwrap()) != 0 {
        if k == 1 {
            dashos::cerrar(ll[0]);
        }
        return None;
    }
    let largo = u32::from_le_bytes(r[4..8].try_into().unwrap()) as usize;
    let proyectada = largo <= 4 << 20 && dashos::memoria_proyectar(ll[0], VA_PAQUETES_LINUX, false) == 0;
    dashos::cerrar(ll[0]);
    if !proyectada {
        return None;
    }
    // SAFETY: la memoria que da la caja, proyectada aquí para leer, de al menos `largo` bytes (lo dice ella).
    let b = unsafe { core::slice::from_raw_parts(VA_PAQUETES_LINUX as *const u8, largo) };
    let t = core::str::from_utf8(b).ok().map(String::from);
    dashos::memoria_quitar(VA_PAQUETES_LINUX);
    t
}

fn repos(o: &mut Orden) -> u64 {
    let Some(rs) = repos_avisando(o, &Nivel::de_todos()) else { return o.fin(shell::RC_ERROR) };
    if rs.repos.is_empty() {
        di!(o, "No hay ningún repositorio en {}.\n", config::REPOSITORIOS);
    }
    for r in &rs.repos {
        let estado = match rs.fuentes.iter().find(|f| f.repo.nombre == r.nombre) {
            Some(f) => format!("índice bien firmado, serie {}, {} paquetes", f.indice.serie, f.indice.entradas.len()),
            None => "su índice no se usa".to_string(),
        };
        di!(o, "{}  {}  prioridad {}{}: {}\n", r.nombre, r.url, r.prioridad, if r.protegido { ", protegido" } else { "" }, estado);
    }
    di!(o, "(Añadir o quitar un repositorio es acción de administrador: la lista es {}.)\n", config::REPOSITORIOS);
    o.fin(shell::RC_BIEN)
}

fn claves(o: &mut Orden) -> u64 {
    let Some(rs) = repos_avisando(o, &Nivel::de_todos()) else { return o.fin(shell::RC_ERROR) };
    if rs.claves.is_empty() {
        di!(o, "No hay ninguna clave de confianza en {}.\n", config::CLAVES);
    }
    for k in &rs.claves {
        di!(o, "{}  {} para {} ({}): {}\n", k.id, k.uso, k.repo, k.fichero, k.nota);
    }
    o.fin(shell::RC_BIEN)
}

fn instalado_en(o: &mut Orden, nombre: &str) -> Vec<(&'static str, motor::Guardada, Motivo)> {
    let mut v = Vec::new();
    for (nivel, donde) in [(Nivel::de_todos(), "para todos"), (Nivel::del_usuario(), "para ti")] {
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
        .filter(|(_, x)| t.is_empty() || x.nombre.contains(&t) || x.corto.to_lowercase().contains(&t))
        .map(|(f, x)| (x.nombre.clone(), bonita(&x.version), f.repo.nombre.clone(), x.corto.clone()))
        .collect();
    for (nombre, version, repo, corto) in hallados {
        let donde: Vec<&str> = instalado_en(o, &nombre).iter().filter(|x| bonita(&x.1.ficha.version) == version).map(|x| x.0).collect();
        let marca = if donde.is_empty() { String::new() } else { format!(" [instalado {}]", donde.join(" y ")) };
        di!(o, "{} {} ({}){}: {}\n", nombre, version, repo, marca, corto);
        n += 1;
    }
    if n == 0 {
        di!(o, "Nada con \"{}\".\n", texto);
    }
    o.fin(shell::RC_BIEN)
}

fn info(o: &mut Orden, nombres: &[String]) -> u64 {
    let Some(rs) = repos_avisando(o, &Nivel::de_todos()) else { return o.fin(shell::RC_ERROR) };
    for nombre in nombres {
        let en_repos: Vec<_> = rs.entradas().filter(|(_, x)| x.nombre == *nombre).map(|(f, x)| (f.repo.nombre.clone(), x.clone())).collect();
        let instalados = instalado_en(o, nombre);
        if en_repos.is_empty() && instalados.is_empty() {
            o.error(format_args!("no hay ningún paquete {nombre}"));
            continue;
        }
        di!(o, "{}\n", nombre);
        for (repo, x) in &en_repos {
            let tam = if x.tamano < 1024 { format!("{} bytes", x.tamano) } else { format!("{} KB", x.tamano / 1024) };
            di!(o, "  En {}: {} ({}): {}\n", repo, bonita(&x.version), tam, x.corto);
        }
        for (donde, g, motivo) in &instalados {
            let m = &g.manifiesto;
            di!(o, "  Instalado {}: {} (de {}{}), en el cajón {}\n", donde, bonita(&g.ficha.version), g.ficha.repo, if *motivo == Motivo::Dependencia { "; lo necesita otro" } else { "" }, g.ficha.cajon);
            di!(o, "  Permisos que pide: {}\n", if m.permisos.is_empty() { "ninguno".to_string() } else { m.permisos.join(", ") });
            if !m.assigns.is_empty() {
                let a: Vec<String> = m.assigns.iter().map(|(n, c)| format!("{n} {c}")).collect();
                di!(o, "  Asignaciones: {}\n", a.join(", "));
            }
            di!(o, "  Ficheros:\n");
            for f in &g.ficha.ficheros {
                di!(o, "    {} ({} bytes)\n", f.ruta, f.tamano);
            }
        }
    }
    o.fin(shell::RC_BIEN)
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

/// Una tanda confirmada: sus líneas, en el nivel de todos.
fn hacer_tanda(s: &mut Sistema, texto: &str, quien: &str) -> Result<u32, Fallo> {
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
        let frase = cambios.iter().map(Cambio::frase).collect::<Vec<_>>().join("; ");
        let n = motor::aplicar(s, &nivel, &mut e, &rs, &maquina(), &cambios, &pedidos, &frase)?;
        motor::guardar_series(s, &nivel, &vistas, &rs.series)?;
        motor::limpiar(s, &nivel, &mut e, Conservar::Solo)?;
        Ok(n)
    })();
    motor::abrir(s, &nivel);
    r
}

/// El servicio `paq`: llave 1, el servicio de archivos (raíz 0, `Packages`, para leer y escribir; raíz 1, el disco,
/// para leer: `SYS:`); llave 2, su canal, que solo tiene `sesiones`.
pub fn servicio(archivos: u32, canal: u32) -> u64 {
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
    let tabla = Tabla::desde(b"*Packages=@0\n*SYS=@1\n").unwrap_or_default();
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
