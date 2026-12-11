//! Paq-sistema (S8 "Dos niveles, como Silverblue", S14, S5): la imagen de `SYS:` nueva entra al montar el disco, antes
//! de atender a nadie, y se vuelve a la anterior si el arranque con ella no llega a estar sano. Lo hace el servicio de
//! archivos (`bin/archivos.rs`), que es el único que puede cambiar la raíz del disco de una vez: cada cambio es una
//! transacción de DashFS, así que un corte de luz deja lo de antes entero o lo nuevo entero, nunca medio.
//!
//! Lo que hay en `SYS:State/System` (el cajón es del servicio `paq`, que prepara las imágenes):
//!
//! ```text
//! Next/       la imagen preparada (la deja `paq`), con sus cajones de la raíz y su System/Manifest
//! Previous/   la imagen de antes, entera: la otra ranura (S14)
//! Trial       mientras se prueba una imagen nueva: su versión y la de antes ("Version:", "Previous:")
//! Rollback    lo pide un administrador (`paq rollback --system`): volver a la de antes en el siguiente arranque
//! Result      lo último que pasó, en una línea (para `paq` y para la persona)
//! Discard/    lo que se tira; se borra poco a poco, al arrancar
//! ```
//!
//! Al montar:
//!
//! 1. Con `Trial`: el arranque de antes probó una imagen nueva y no llegó a estar sano (`SANO` no llegó). Se vuelve a
//!    `Previous`, y la que falló (con lo que hubiera en `Next`) va a `Discard`.
//! 2. Con `Rollback`: se cambian la de ahora y `Previous`, sin prueba (las dos arrancaron bien).
//! 3. Con `Next` entero: la de ahora pasa a `Previous` (la `Previous` de antes, a `Discard`), `Next` a la raíz, y se
//!    escribe `Trial`.
//!
//! Lo que es de la imagen son los cajones de la raíz que dice su manifiesto (`Covers:`): los de la nueva y los de la de
//! ahora. Lo demás de la raíz (`State`, `Packages`, `Prefs`, el AmigaOS de cada uno...) no se toca.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use dashfs::{Disk, FileSystem, Node, Transaction, TreePtr};
use syscall::error::{EEXIST, EINVAL, ENOENT, Error, Result};

pub const PREPARADA: &str = "Next";
pub const ANTERIOR: &str = "Previous";
pub const PRUEBA: &str = "Trial";
pub const VOLVER: &str = "Rollback";
pub const RESULTADO: &str = "Result";
pub const TIRAR: &str = "Discard";
/// Dentro de una imagen.
const MANIFIESTO: [&str; 2] = ["System", "Manifest"];
const MAX_MANIFIESTO: u64 = 16 << 20;

/// Lo que se hizo al montar, para decirlo.
#[derive(Debug, PartialEq, Eq)]
pub enum Hecho {
    Nada,
    /// Entró la imagen nueva (versión) en lugar de la de antes (versión); se prueba en este arranque.
    Aplicada(String, String),
    /// La nueva no llegó a arrancar bien: se vuelve a la de antes.
    Vuelta(String, String),
    /// Un administrador pidió volver a la de antes.
    Pedida(String, String),
}

fn cajon<D: Disk>(tx: &mut Transaction<D>, padre: TreePtr<Node>, nombre: &str) -> Result<TreePtr<Node>> {
    let n = tx.find_node(padre, nombre)?;
    if n.data().is_dir() { Ok(n.ptr()) } else { Err(Error::new(ENOENT)) }
}

/// `SYS:State/System`, si está.
fn sistema<D: Disk>(tx: &mut Transaction<D>) -> Result<TreePtr<Node>> {
    let estado = cajon(tx, TreePtr::root(), "State")?;
    cajon(tx, estado, "System")
}

fn esta<D: Disk>(tx: &mut Transaction<D>, padre: TreePtr<Node>, nombre: &str) -> bool {
    tx.find_node(padre, nombre).is_ok()
}

fn leer<D: Disk>(tx: &mut Transaction<D>, dir: TreePtr<Node>, nombre: &str, tope: u64) -> Result<Vec<u8>> {
    let n = tx.find_node(dir, nombre)?;
    if n.data().is_dir() || n.data().size() > tope {
        return Err(Error::new(EINVAL));
    }
    let mut v = alloc::vec![0u8; n.data().size() as usize];
    let mut hecho = 0;
    while hecho < v.len() {
        let k = tx.read_node_inner(&n, hecho as u64, &mut v[hecho..])?;
        if k == 0 {
            break;
        }
        hecho += k;
    }
    v.truncate(hecho);
    Ok(v)
}

/// Un fichero pequeño nuevo (o rehecho) en `dir`.
fn escribir<D: Disk>(tx: &mut Transaction<D>, dir: TreePtr<Node>, nombre: &str, datos: &[u8], hora: (u64, u32)) -> Result<()> {
    if let Ok(n) = tx.find_node(dir, nombre) {
        tx.remove_node(dir, nombre, n.data().mode() & Node::MODE_TYPE)?;
    }
    let n = tx.create_node(dir, nombre, Node::MODE_FILE | 0o644, hora.0, hora.1)?;
    tx.write_node(n.ptr(), 0, datos, hora.0, hora.1)?;
    Ok(())
}

fn quitar<D: Disk>(tx: &mut Transaction<D>, dir: TreePtr<Node>, nombre: &str) -> Result<()> {
    match tx.find_node(dir, nombre) {
        Ok(n) => tx.remove_node(dir, nombre, n.data().mode() & Node::MODE_TYPE).map(|_| ()),
        Err(e) if e.errno == ENOENT => Ok(()),
        Err(e) => Err(e),
    }
}

/// La versión y los cajones de la raíz de la imagen que empieza en `raiz` (por su `System/Manifest`), si lo tiene.
fn de_la_imagen<D: Disk>(tx: &mut Transaction<D>, raiz: TreePtr<Node>) -> Option<(String, Vec<String>)> {
    let s = cajon(tx, raiz, MANIFIESTO[0]).ok()?;
    let b = leer(tx, s, MANIFIESTO[1], MAX_MANIFIESTO).ok()?;
    let t = core::str::from_utf8(&b).ok()?;
    let cabecera = t.split("\n\n").next()?;
    let mut version = None;
    let mut cubre = None;
    for l in cabecera.lines() {
        if let Some(v) = l.strip_prefix("Version:") {
            version = Some(v.trim().to_string());
        } else if let Some(c) = l.strip_prefix("Covers:") {
            cubre = Some(c.split_whitespace().map(String::from).collect::<Vec<_>>());
        }
    }
    // Lo mismo que mira Paq al leerla: nunca los datos de la máquina ni de la gente, y siempre `System`.
    let cubre = cubre?;
    let fuera = ["State", "Estado", "Packages", "Paquetes", "Prefs", "Work", "Amiga", "Users", "Usuarios", "Home", "Perdidos"];
    if cubre.iter().any(|c| c.is_empty() || c.contains('/') || fuera.iter().any(|f| f.eq_ignore_ascii_case(c))) || !cubre.iter().any(|c| c.eq_ignore_ascii_case("System")) {
        return None;
    }
    Some((version?, cubre))
}

/// Los cajones de las dos listas, sin repetir (sin distinguir mayúsculas).
fn juntos(a: &[String], b: &[String]) -> Vec<String> {
    let mut v: Vec<String> = a.to_vec();
    for x in b {
        if !v.iter().any(|y| y.eq_ignore_ascii_case(x)) {
            v.push(x.clone());
        }
    }
    v
}

/// Un nombre libre dentro de `Discard`, que se crea si falta.
fn a_tirar<D: Disk>(tx: &mut Transaction<D>, sis: TreePtr<Node>, hora: (u64, u32)) -> Result<(TreePtr<Node>, String)> {
    let t = match cajon(tx, sis, TIRAR) {
        Ok(t) => t,
        Err(_) => tx.create_node(sis, TIRAR, Node::MODE_DIR | 0o755, hora.0, hora.1)?.ptr(),
    };
    for n in 1..10_000u32 {
        let nombre = format!("{n}");
        if !esta(tx, t, &nombre) {
            return Ok((t, nombre));
        }
    }
    Err(Error::new(EEXIST))
}

/// Mueve los cajones `cuales` de `de` a `a` (los que estén).
fn mover<D: Disk>(tx: &mut Transaction<D>, de: TreePtr<Node>, a: TreePtr<Node>, cuales: &[String]) -> Result<()> {
    for c in cuales {
        if esta(tx, de, c) {
            tx.rename_node_no_replace(de, c, a, c)?;
        }
    }
    Ok(())
}

/// Lo que toca al montar el disco (ver arriba), en una transacción. Sin `State/System`, nada.
pub fn al_montar<D: Disk>(fs: &mut FileSystem<D>, hora: (u64, u32)) -> Result<Hecho> {
    fs.tx(|tx| {
        let Ok(sis) = sistema(tx) else { return Ok(Hecho::Nada) };
        let raiz = TreePtr::root();
        let ahora = de_la_imagen(tx, raiz);
        // 1. La de la prueba no llegó a estar sana.
        if esta(tx, sis, PRUEBA) {
            let Ok(antes) = cajon(tx, sis, ANTERIOR) else {
                // Sin la de antes no hay a dónde volver: se deja la prueba por buena y se dice.
                quitar(tx, sis, PRUEBA)?;
                escribir(tx, sis, RESULTADO, b"failed-without-previous\n", hora)?;
                return Ok(Hecho::Nada);
            };
            let (nueva_v, nueva_c) = ahora.clone().unwrap_or_default();
            // La de antes de la primera imagen no tiene manifiesto: son los mismos cajones.
            let vieja = de_la_imagen(tx, antes).unwrap_or_else(|| (String::from("?"), nueva_c.clone()));
            let todos = juntos(&nueva_c, &vieja.1);
            let (t, nombre) = a_tirar(tx, sis, hora)?;
            let fallida = tx.create_node(t, &nombre, Node::MODE_DIR | 0o755, hora.0, hora.1)?.ptr();
            mover(tx, raiz, fallida, &todos)?;
            mover(tx, antes, raiz, &todos)?;
            quitar(tx, sis, ANTERIOR)?;
            // Lo que estuviera preparado se tira también: no se vuelve a probar solo.
            if esta(tx, sis, PREPARADA) {
                let (t, n2) = a_tirar(tx, sis, hora)?;
                tx.rename_node_no_replace(sis, PREPARADA, t, &n2)?;
            }
            quitar(tx, sis, PRUEBA)?;
            quitar(tx, sis, VOLVER)?;
            escribir(tx, sis, RESULTADO, format!("rolled-back {} {}\n", nueva_v, vieja.0).as_bytes(), hora)?;
            return Ok(Hecho::Vuelta(nueva_v, vieja.0));
        }
        // 2. Volver a la de antes, pedido.
        if esta(tx, sis, VOLVER) {
            quitar(tx, sis, VOLVER)?;
            let (Ok(antes), Some(ya)) = (cajon(tx, sis, ANTERIOR), ahora.clone()) else {
                escribir(tx, sis, RESULTADO, b"no-previous\n", hora)?;
                return Ok(Hecho::Nada);
            };
            let vieja = de_la_imagen(tx, antes).unwrap_or_else(|| (String::from("?"), ya.1.clone()));
            let todos = juntos(&ya.1, &vieja.1);
            // Se cambian de sitio: la de ahora pasa a ser la de antes.
            let paso = tx.create_node(sis, "Previous.new", Node::MODE_DIR | 0o755, hora.0, hora.1)?.ptr();
            mover(tx, raiz, paso, &todos)?;
            mover(tx, antes, raiz, &todos)?;
            quitar(tx, sis, ANTERIOR)?;
            tx.rename_node_no_replace(sis, "Previous.new", sis, ANTERIOR)?;
            escribir(tx, sis, RESULTADO, format!("rolled-back-on-request {} {}\n", ya.0, vieja.0).as_bytes(), hora)?;
            return Ok(Hecho::Pedida(ya.0, vieja.0));
        }
        // 3. Una imagen preparada, entera.
        let Ok(nueva) = cajon(tx, sis, PREPARADA) else { return Ok(Hecho::Nada) };
        let Some((nueva_v, nueva_c)) = de_la_imagen(tx, nueva) else {
            // Sin su manifiesto no está entera (o no vale): a tirar.
            let (t, n) = a_tirar(tx, sis, hora)?;
            tx.rename_node_no_replace(sis, PREPARADA, t, &n)?;
            return Ok(Hecho::Nada);
        };
        let (vieja_v, vieja_c) = ahora.unwrap_or_else(|| (String::from("?"), nueva_c.clone()));
        let todos = juntos(&nueva_c, &vieja_c);
        if esta(tx, sis, ANTERIOR) {
            let (t, n) = a_tirar(tx, sis, hora)?;
            tx.rename_node_no_replace(sis, ANTERIOR, t, &n)?;
        }
        let antes = tx.create_node(sis, ANTERIOR, Node::MODE_DIR | 0o755, hora.0, hora.1)?.ptr();
        mover(tx, raiz, antes, &todos)?;
        mover(tx, nueva, raiz, &todos)?;
        // Lo que quedara en `Next` (nada, si estaba bien hecha), a tirar.
        let (t, n) = a_tirar(tx, sis, hora)?;
        tx.rename_node_no_replace(sis, PREPARADA, t, &n)?;
        escribir(tx, sis, PRUEBA, format!("Version: {nueva_v}\nPrevious: {vieja_v}\n").as_bytes(), hora)?;
        escribir(tx, sis, RESULTADO, format!("trying {nueva_v} {vieja_v}\n").as_bytes(), hora)?;
        Ok(Hecho::Aplicada(nueva_v, vieja_v))
    })
}

/// El arranque con la imagen nueva llegó a estar sano (lo dice `sesiones`): se quita `Trial`. `Ok(Some(versión))` si
/// había una prueba; `Ok(None)` si no.
pub fn sano<D: Disk>(fs: &mut FileSystem<D>, hora: (u64, u32)) -> Result<Option<String>> {
    fs.tx(|tx| {
        let Ok(sis) = sistema(tx) else { return Ok(None) };
        if !esta(tx, sis, PRUEBA) {
            return Ok(None);
        }
        let b = leer(tx, sis, PRUEBA, 4096).unwrap_or_default();
        let t = String::from_utf8_lossy(&b);
        let v = t.lines().find_map(|l| l.strip_prefix("Version:")).unwrap_or("?").trim().to_string();
        let p = t.lines().find_map(|l| l.strip_prefix("Previous:")).unwrap_or("?").trim().to_string();
        quitar(tx, sis, PRUEBA)?;
        escribir(tx, sis, RESULTADO, format!("applied {v} {p}\n").as_bytes(), hora)?;
        Ok(Some(v))
    })
}

/// Borra un poco de lo que hay en `Discard` (hasta `tope` nodos, cada uno en su transacción: no hace falta que sea de
/// una vez). Devuelve cuántos borró y si queda algo.
pub fn tirar<D: Disk>(fs: &mut FileSystem<D>, tope: usize) -> (usize, bool) {
    let mut borrados = 0;
    while borrados < tope {
        // El camino hasta una hoja: se baja siempre por el primer hijo.
        let r = fs.tx(|tx| {
            let sis = sistema(tx)?;
            let Ok(mut dir) = cajon(tx, sis, TIRAR) else { return Ok(false) };
            let mut padre = sis;
            let mut nombre = String::from(TIRAR);
            loop {
                let mut hijos = Vec::new();
                tx.child_nodes(dir, &mut hijos)?;
                let Some(h) = hijos.iter().find_map(|h| h.name().map(String::from)) else { break };
                let n = tx.find_node(dir, &h)?;
                padre = dir;
                nombre = h;
                if !n.data().is_dir() {
                    break;
                }
                dir = n.ptr();
            }
            quitar(tx, padre, &nombre)?;
            Ok(nombre != TIRAR)
        });
        match r {
            Ok(true) => borrados += 1,
            Ok(false) => return (borrados, false),
            Err(_) => return (borrados, true),
        }
    }
    (borrados, true)
}
