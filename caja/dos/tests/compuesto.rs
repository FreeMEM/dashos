//! S47, tarea 2: el `Home:` de la caja Amiga, hecho de las raíces que le cede `sesiones` (`compuesto.rs`).

use caja_dos::compuesto::Compuesto;
use caja_dos::fs::{ErrorFs, SistemaArchivos, Tipo};
use caja_dos::memfs::MemFs;

const RAIZ: u32 = 15;

/// Un `Home:` con `Amiga` (se escribe), `Música` (solo leer) y una tercera raíz que aún no vale.
fn caso() -> (Compuesto<MemFs>, u32, u32) {
    let mut fs = MemFs::nuevo();
    let amiga = fs.nuevo_volumen(false, 1 << 20);
    let musica = fs.nuevo_volumen(true, 1 << 20);
    fs.poner(amiga, "S/user-startup", b"; nada\n");
    fs.poner(musica, "mod.ejemplo", b"M.K.");
    (Compuesto::con(fs, RAIZ, &[("Amiga", amiga), ("Música", musica), ("Imágenes", 14)]), amiga, musica)
}

#[test]
fn la_raiz_lista_solo_lo_que_vale() {
    let (mut c, _, _) = caso();
    let p = c.listar(RAIZ, 0).unwrap();
    let nombres: Vec<_> = p.entradas.iter().map(|e| e.nombre.as_str()).collect();
    assert_eq!(nombres, ["Amiga", "Música"]);
    assert!(p.entradas.iter().all(|e| e.datos.tipo == Tipo::Cajon));
    // Desde la segunda (dos pide de una en una).
    let p1 = c.listar(RAIZ, 1).unwrap();
    assert_eq!(p1.entradas.iter().map(|e| e.nombre.as_str()).collect::<Vec<_>>(), ["Música"]);
    assert!(c.listar(RAIZ, 2).unwrap().entradas.is_empty());
    assert_eq!(c.datos(RAIZ).unwrap().tipo, Tipo::Cajon);
}

#[test]
fn dentro_de_cada_cajon_va_a_su_raiz() {
    let (mut c, _, _) = caso();
    let (a, d) = c.buscar(RAIZ, "amiga/S/User-Startup").unwrap();
    assert_eq!(d.tamano, 7);
    let mut b = [0u8; 16];
    assert_eq!(c.leer(a, 0, &mut b).unwrap(), 7);
    c.cerrar(a).unwrap();
    assert_eq!(c.mirar(RAIZ, "Música/mod.ejemplo").unwrap().tamano, 4);
    let (cajon, d) = c.buscar(RAIZ, "Amiga").unwrap();
    assert_eq!(d.tipo, Tipo::Cajon);
    let (f, _) = c.crear(cajon, "nuevo.txt", false).unwrap();
    assert_eq!(c.escribir(f, 0, b"hola").unwrap(), 4);
}

#[test]
fn lo_que_no_le_toca_no_existe() {
    let (mut c, _, _) = caso();
    for camino in ["Documentos", "Documentos/carta.txt", "Prefs/Permisos", "Imágenes", "Imágenes/foto.jpg"] {
        assert_eq!(c.mirar(RAIZ, camino), Err(ErrorFs::NoExiste), "{}", camino);
        assert!(matches!(c.buscar(RAIZ, camino), Err(ErrorFs::NoExiste)), "{}", camino);
    }
}

#[test]
fn la_raiz_no_se_cambia_y_lo_de_leer_tampoco() {
    let (mut c, _, _) = caso();
    assert!(matches!(c.crear(RAIZ, "Documentos", true), Err(ErrorFs::SoloLectura)));
    assert_eq!(c.borrar(RAIZ, "Amiga"), Err(ErrorFs::SoloLectura));
    let (cajon, _) = c.buscar(RAIZ, "Amiga").unwrap();
    assert_eq!(c.renombrar(cajon, "S", RAIZ, "S"), Err(ErrorFs::SoloLectura));
    assert_eq!(c.proteger(RAIZ, 0, 0), Err(ErrorFs::SoloLectura));
    assert_eq!(c.comentar(RAIZ, "x"), Err(ErrorFs::SoloLectura));
    assert!(matches!(c.escribir(RAIZ, 0, b"x"), Err(ErrorFs::EsCajon)));
    // `Música` es de solo leer en el servicio: lo niega él.
    let (m, _) = c.buscar(RAIZ, "Música").unwrap();
    assert!(c.crear(m, "otro.mod", false).is_err());
    // Cerrar la raíz de mentira no cierra nada de debajo.
    c.cerrar(RAIZ).unwrap();
    assert!(c.listar(RAIZ, 0).is_ok());
}
