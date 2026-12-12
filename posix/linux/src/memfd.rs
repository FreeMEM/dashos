//! R5 (docs/RUST_STD_LOOP.md): `memfd_create`, un fichero en memoria, como un objeto de memoria disperso de DashOS
//! (llamada 57).
//!
//! Nace sin objeto. El primer `ftruncate` lo crea con sitio para `cabe` bytes: 64 MB, o el doble de lo pedido si es más,
//! hasta 1 GB (vacío solo cuesta su lista de páginas). `ftruncate` pone las páginas hasta el tamaño nuevo (llamada 58).
//! Eso vale también con el objeto ya mandado al compositor: el kernel lo deja crecer, nunca encoger, y el compositor ve
//! lo nuevo al tocarlo. Así crece un pool de `wl_shm`. Encoger solo cambia el tamaño: las páginas se quedan.
//!
//! Cada `mmap` proyecta el objeto entero en un sitio nuevo (`memoria::proyectar_objeto`), así que lo escrito por una
//! proyección se ve en las demás y en el compositor. `read` y `write` van por una proyección propia, hecha la primera
//! vez. Por `SCM_RIGHTS` viaja una copia de la llave solo para leer (`para_mandar`). Lo que llega por `SCM_RIGHTS`
//! (una llave de memoria del compositor, como el mapa del teclado) también es un `Memfd`: de su tamaño, sin crecer.

use crate::{EINVAL, ENOMEM};

const PAGINA: u64 = 4096;
const EPERM: isize = 1;
const EFBIG: isize = 27;
const MIN_CABE: u64 = 64 << 20;
const MAX_CABE: u64 = 1 << 30;
/// Páginas por llamada 58, como mucho.
const POR_LLAMADA: usize = 256;

pub(crate) struct Memfd {
    /// El objeto de memoria (0 hasta el primer `ftruncate`).
    llave: u32,
    pub(crate) tam: u64,
    cabe: u64,
    /// Páginas puestas, desde la 0.
    puestas: usize,
    /// Si es nuestro (disperso, para escribir y crecer) y no una llave que llegó de fuera.
    propio: bool,
    /// La proyección para `read` y `write` (0 si aún no hay).
    va: usize,
}

impl Memfd {
    pub(crate) fn nuevo() -> Self {
        Self { llave: 0, tam: 0, cabe: 0, puestas: 0, propio: true, va: 0 }
    }

    /// Una llave de memoria que llegó por `SCM_RIGHTS`; `None` si no es de memoria.
    pub(crate) fn de_llave(llave: u32) -> Option<Self> {
        let t = dashos::memoria_tamano(llave);
        if t < 0 {
            return None;
        }
        let t = t as u64;
        Some(Self { llave, tam: t, cabe: t, puestas: t.div_ceil(PAGINA) as usize, propio: false, va: 0 })
    }

    pub(crate) fn truncar(&mut self, largo: u64) -> Result<(), isize> {
        if !self.propio {
            return Err(EPERM);
        }
        if self.llave == 0 {
            if largo == 0 {
                return Ok(());
            }
            if largo > MAX_CABE {
                return Err(EFBIG);
            }
            let cabe = largo.next_power_of_two().saturating_mul(2).clamp(MIN_CABE, MAX_CABE);
            let l = dashos::memoria_dispersa(cabe as usize, 0);
            if l <= 0 {
                return Err(ENOMEM);
            }
            self.llave = l as u32;
            self.cabe = cabe;
        }
        if largo > self.cabe {
            return Err(EFBIG);
        }
        let hacen_falta = largo.div_ceil(PAGINA) as usize;
        while self.puestas < hacen_falta {
            let n = (hacen_falta - self.puestas).min(POR_LLAMADA);
            let r = dashos::memoria_paginas(self.llave, true, self.puestas, n);
            if r <= 0 {
                return Err(ENOMEM);
            }
            self.puestas += r as usize;
        }
        self.tam = largo;
        Ok(())
    }

    /// Para `mmap`: la llave, lo que mide el objeto entero y si se puede escribir. `None` sin objeto todavía.
    pub(crate) fn para_proyectar(&self) -> Option<(u32, u64, bool)> {
        (self.llave != 0).then_some((self.llave, self.cabe, self.propio))
    }

    /// Una copia de la llave, solo para leer, para mandarla por `SCM_RIGHTS`.
    pub(crate) fn para_mandar(&self) -> Result<u32, isize> {
        if self.llave == 0 {
            return Err(EINVAL);
        }
        let c = dashos::llave_duplicar(self.llave, dashos::LEER | dashos::TRANSFERIR, 0);
        if c <= 0 { Err(ENOMEM) } else { Ok(c as u32) }
    }

    fn proyeccion(&mut self) -> Result<usize, isize> {
        if self.va == 0 {
            let (llave, cabe, escribir) = self.para_proyectar().ok_or(EINVAL)?;
            self.va = crate::memoria::proyectar_objeto(llave, cabe as usize, cabe as usize, escribir)?;
        }
        Ok(self.va)
    }

    pub(crate) fn leer(&mut self, desde: u64, buf: &mut [u8]) -> Result<usize, isize> {
        if desde >= self.tam || buf.is_empty() {
            return Ok(0);
        }
        let n = buf.len().min((self.tam - desde) as usize);
        let va = self.proyeccion()?;
        // SAFETY: `[desde, desde + n)` cae dentro del tamaño, con sus páginas puestas, en la proyección propia.
        unsafe { core::ptr::copy_nonoverlapping((va + desde as usize) as *const u8, buf.as_mut_ptr(), n) };
        Ok(n)
    }

    pub(crate) fn escribir(&mut self, desde: u64, datos: &[u8]) -> Result<usize, isize> {
        if datos.is_empty() {
            return Ok(0);
        }
        let fin = desde.checked_add(datos.len() as u64).ok_or(EFBIG)?;
        if fin > self.tam {
            self.truncar(fin)?;
        }
        if !self.propio {
            return Err(EPERM);
        }
        let va = self.proyeccion()?;
        // SAFETY: como en `leer`, y la proyección propia es para escribir (el objeto es nuestro).
        unsafe { core::ptr::copy_nonoverlapping(datos.as_ptr(), (va + desde as usize) as *mut u8, datos.len()) };
        Ok(datos.len())
    }
}

impl Drop for Memfd {
    fn drop(&mut self) {
        if self.va != 0 {
            crate::memoria::munmap(self.va, self.cabe as usize);
        }
        if self.llave != 0 {
            dashos::cerrar(self.llave);
        }
    }
}
