//! Un volumen hecho de varias raíces (S47, tarea 2, `docs/diseño/S47-ficheros-de-la-persona.md`): el `Home:` de la
//! caja Amiga. Dentro solo están los cajones de `Home:` que `sesiones` le cede al entrar la persona, cada uno como una
//! raíz del servicio de archivos (`Amiga` para leer y escribir; `Music` y `Pictures`, para leer). Lo demás de `Home:`
//! no existe para la caja: no le llega, y lo niega el servicio, no la caja.
//!
//! La raíz del volumen es de mentira (`Compuesto::raiz`): un cajón que no se puede cambiar y que lista los cajones cuya
//! raíz vale ya (antes de que entre nadie, ninguno). Lo de dentro de cada cajón va tal cual al sistema de debajo, desde
//! su raíz. Todo lo demás, también.
//!
//! S48, punto 7: un cajón de dentro también puede ser un camino dentro de una raíz (`con_caminos`): el `Packages:` de la
//! caja, con solo `Amiga` (`Packages/Amiga` del disco, para leer). Se busca cada vez, así que vale aunque se cree
//! después de montar (al instalar el primer programa Amiga).

use alloc::string::String;
use alloc::vec::Vec;

use crate::fs::{Asa, Datos, Entrada, ErrorFs, InfoVolumen, Pagina, SistemaArchivos, Tipo};
use crate::nombres;

pub struct Compuesto<F: SistemaArchivos> {
    pub dentro: F,
    /// La raíz de mentira del volumen (un número de raíz que el servicio no da a la caja).
    raiz: Asa,
    /// Los cajones de dentro: su nombre, la raíz del servicio en que está y su camino ahí (vacío: la raíz misma).
    hijos: Vec<(String, Asa, String)>,
}

/// Los datos de la raíz de mentira: un cajón vacío, de su dueño.
fn datos_raiz() -> Datos {
    Datos { tamano: 0, fecha: 0, modo: 0o700, tipo: Tipo::Cajon, amiga: 0 }
}

/// Un cajón cuya raíz aún no vale (antes de que entre la persona) no existe: el servicio dice `AsaMala`.
fn sin_raiz(e: ErrorFs) -> ErrorFs {
    if e == ErrorFs::AsaMala { ErrorFs::NoExiste } else { e }
}

impl<F: SistemaArchivos> Compuesto<F> {
    /// Sin cajones: todo va al sistema de debajo.
    pub fn nuevo(dentro: F) -> Self {
        Compuesto { dentro, raiz: Asa::MAX, hijos: Vec::new() }
    }

    /// El volumen compuesto: su raíz de mentira y sus cajones (nombre y raíz).
    pub fn con(dentro: F, raiz: Asa, hijos: &[(&str, Asa)]) -> Self {
        Compuesto { dentro, raiz, hijos: hijos.iter().map(|&(n, a)| (String::from(n), a, String::new())).collect() }
    }

    /// Como `con`, con cada cajón en un camino de su raíz (nombre, raíz y camino).
    pub fn con_caminos(dentro: F, raiz: Asa, hijos: &[(&str, Asa, &str)]) -> Self {
        Compuesto { dentro, raiz, hijos: hijos.iter().map(|&(n, a, c)| (String::from(n), a, String::from(c))).collect() }
    }

    /// La raíz de mentira (para montarla como volumen).
    pub fn raiz(&self) -> Asa {
        self.raiz
    }

    /// El cajón por el que empieza `camino`: su raíz y el camino en ella. `None` si no es uno de los suyos.
    fn hijo(&self, camino: &str) -> Option<(Asa, String)> {
        let (primero, resto) = camino.split_once('/').unwrap_or((camino, ""));
        let k = nombres::clave(primero);
        let (_, a, base) = self.hijos.iter().find(|(n, _, _)| nombres::clave(n) == k)?;
        let c = match (base.is_empty(), resto.is_empty()) {
            (true, _) => String::from(resto),
            (false, true) => base.clone(),
            (false, false) => alloc::format!("{base}/{resto}"),
        };
        Some((*a, c))
    }
}

impl<F: SistemaArchivos> SistemaArchivos for Compuesto<F> {
    fn buscar(&mut self, asa: Asa, camino: &str) -> Result<(Asa, Datos), ErrorFs> {
        if asa != self.raiz {
            return self.dentro.buscar(asa, camino);
        }
        if camino.is_empty() {
            return Ok((self.raiz, datos_raiz()));
        }
        let (a, resto) = self.hijo(camino).ok_or(ErrorFs::NoExiste)?;
        self.dentro.buscar(a, &resto).map_err(sin_raiz)
    }

    fn mirar(&mut self, asa: Asa, camino: &str) -> Result<Datos, ErrorFs> {
        if asa != self.raiz {
            return self.dentro.mirar(asa, camino);
        }
        if camino.is_empty() {
            return Ok(datos_raiz());
        }
        let (a, resto) = self.hijo(camino).ok_or(ErrorFs::NoExiste)?;
        self.dentro.mirar(a, &resto).map_err(sin_raiz)
    }

    fn leer(&mut self, asa: Asa, desde: u64, buf: &mut [u8]) -> Result<usize, ErrorFs> {
        if asa == self.raiz {
            return Err(ErrorFs::EsCajon);
        }
        self.dentro.leer(asa, desde, buf)
    }

    fn escribir(&mut self, asa: Asa, desde: u64, datos: &[u8]) -> Result<usize, ErrorFs> {
        if asa == self.raiz {
            return Err(ErrorFs::EsCajon);
        }
        self.dentro.escribir(asa, desde, datos)
    }

    fn listar(&mut self, asa: Asa, desde: u64) -> Result<Pagina, ErrorFs> {
        if asa != self.raiz {
            return self.dentro.listar(asa, desde);
        }
        // Todo en una página, desde la entrada `desde` (dos pide de una en una, con el número de la siguiente). Solo los
        // que ya valen (con la persona dentro).
        let mut entradas = Vec::new();
        for (nombre, a, base) in self.hijos.clone() {
            if let Ok(datos) = self.dentro.mirar(a, &base) {
                entradas.push(Entrada { nombre, comentario: String::new(), datos });
            }
        }
        let entradas = entradas.into_iter().skip(desde as usize).collect();
        Ok(Pagina { entradas, siguiente: None })
    }

    fn datos(&mut self, asa: Asa) -> Result<Datos, ErrorFs> {
        if asa == self.raiz {
            return Ok(datos_raiz());
        }
        self.dentro.datos(asa)
    }

    fn cerrar(&mut self, asa: Asa) -> Result<(), ErrorFs> {
        if asa == self.raiz {
            return Ok(());
        }
        self.dentro.cerrar(asa)
    }

    fn crear(&mut self, asa: Asa, nombre: &str, cajon: bool) -> Result<(Asa, Datos), ErrorFs> {
        if asa == self.raiz {
            return Err(ErrorFs::SoloLectura);
        }
        self.dentro.crear(asa, nombre, cajon)
    }

    fn borrar(&mut self, asa: Asa, nombre: &str) -> Result<(), ErrorFs> {
        if asa == self.raiz {
            return Err(ErrorFs::SoloLectura);
        }
        self.dentro.borrar(asa, nombre)
    }

    fn renombrar(&mut self, asa: Asa, viejo: &str, asa_nueva: Asa, nuevo: &str) -> Result<(), ErrorFs> {
        if asa == self.raiz || asa_nueva == self.raiz {
            return Err(ErrorFs::SoloLectura);
        }
        self.dentro.renombrar(asa, viejo, asa_nueva, nuevo)
    }

    fn cambiar_tamano(&mut self, asa: Asa, tamano: u64) -> Result<u64, ErrorFs> {
        if asa == self.raiz {
            return Err(ErrorFs::EsCajon);
        }
        self.dentro.cambiar_tamano(asa, tamano)
    }

    fn vaciar(&mut self) -> Result<(), ErrorFs> {
        self.dentro.vaciar()
    }

    fn info(&mut self, asa: Asa) -> Result<InfoVolumen, ErrorFs> {
        if asa != self.raiz {
            return self.dentro.info(asa);
        }
        // La del volumen de la persona, por el primer cajón que valga; sin ninguno, vacío.
        for a in self.hijos.iter().map(|h| h.1).collect::<Vec<_>>() {
            if let Ok(i) = self.dentro.info(a) {
                return Ok(i);
            }
        }
        Ok(InfoVolumen { tamano: 0, libre: 0, bloque: 512 })
    }

    fn comentario(&mut self, asa: Asa) -> Result<String, ErrorFs> {
        if asa == self.raiz {
            return Ok(String::new());
        }
        self.dentro.comentario(asa)
    }

    fn comentar(&mut self, asa: Asa, comentario: &str) -> Result<(), ErrorFs> {
        if asa == self.raiz {
            return Err(ErrorFs::SoloLectura);
        }
        self.dentro.comentar(asa, comentario)
    }

    fn proteger(&mut self, asa: Asa, amiga: u16, modo: u16) -> Result<(), ErrorFs> {
        if asa == self.raiz {
            return Err(ErrorFs::SoloLectura);
        }
        self.dentro.proteger(asa, amiga, modo)
    }

    fn fechar(&mut self, asa: Asa, fecha: u64) -> Result<(), ErrorFs> {
        if asa == self.raiz {
            return Err(ErrorFs::SoloLectura);
        }
        self.dentro.fechar(asa, fecha)
    }

    fn marcar_solo_lectura(&mut self, raiz: Asa) {
        if raiz != self.raiz {
            self.dentro.marcar_solo_lectura(raiz);
        }
    }

    fn enlazar(&mut self, obj: Asa, padre: Asa, nombre: &str) -> Result<(), ErrorFs> {
        if obj == self.raiz || padre == self.raiz {
            return Err(ErrorFs::SoloLectura);
        }
        self.dentro.enlazar(obj, padre, nombre)
    }
}
