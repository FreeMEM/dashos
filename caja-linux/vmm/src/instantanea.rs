//! S29 y S48: la instantánea del disco de la caja Linux, que hace DashOS y Linux no ve. Antes de poner Arch al día
//! (`pacman -Syu`, venga de Paq o de una terminal), el gancho de pacman la pide; si la puesta al día sale mal, se vuelve
//! a ella (`paq rollback --linux`).
//!
//! Es una copia de lo viejo al escribir, como las instantáneas de LVM: el disco del invitado sigue en su sitio, y la
//! primera vez que el invitado escribe en un trozo de 64 KB después de tomar la instantánea, lo que había se copia antes
//! a la zona de copias. Volver es copiar esos trozos a su sitio. Solo hay una instantánea: tomar otra suelta la anterior.
//!
//! La partición de la caja lleva, detrás de lo que ve el invitado, el sitio para eso (lo pone quien hace el disco:
//! `tools/caja_linux_invitado.py disco-x86`). En sectores de 512 bytes, con `g` los del invitado (múltiplo de
//! [`TROZO_SECTORES`]) y `total` los de la partición:
//!
//! - `[0, g)`: lo que ve el invitado.
//! - `[g, g + m)`: el mapa, un u32 por trozo del invitado (0: sin copia; k: su copia es el hueco k - 1).
//! - `[z, total - 1)`: la zona de copias, con `z` el primer múltiplo de [`TROZO_SECTORES`] desde `g + m`: tantos huecos
//!   de un trozo como quepan.
//! - `total - 1`: la cabecera ([`Cabecera`]): la marca [`MARCA`], `g`, el estado, si hay que volver, la fecha y la
//!   serie.
//!
//! Sin la cabecera (un disco hecho antes), el invitado ve la partición entera y no hay instantáneas.
//!
//! Orden de lo que se escribe, para que un corte de luz no deje una instantánea mentirosa: la copia del trozo, su
//! entrada del mapa y vaciar, y solo entonces lo que escribe el invitado. Al volver: todas las copias a su sitio y
//! vaciar, y solo entonces el mapa a cero y la cabecera; cortado a medias, se vuelve a hacer entero (copiar lo mismo
//! otra vez no cambia nada). Si la zona se llena, la instantánea deja de valer (estado [`Estado::Llena`]) y se dice.

use alloc::vec;
use alloc::vec::Vec;

use crate::virtio::bloque::{Bloques, ErrorBloques, SECTOR};

/// Un trozo: 64 KB.
pub const TROZO_SECTORES: u64 = 128;
const TROZO_BYTES: usize = (TROZO_SECTORES * SECTOR) as usize;
/// Lo que lleva la cabecera al principio.
pub const MARCA: &[u8; 16] = b"DASHOS-INSTANT-1";
const ENTRADAS_SECTOR: u64 = SECTOR / 4;

/// Cómo está la instantánea.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Estado {
    /// No hay.
    Ninguna,
    /// Hay una, de la fecha de la cabecera.
    Tomada,
    /// La hubo, pero la zona de copias se llenó: ya no vale.
    Llena,
}

/// La cabecera, en el último sector de la partición (little-endian): marca (16), sectores del invitado (u64), estado
/// (u32: 0, 1 o 2), volver (u32: 1 si hay que volver al arrancar), fecha (u64, segundos desde 1970) y serie (u64,
/// cuántas se han tomado).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cabecera {
    pub invitado: u64,
    pub estado: Estado,
    pub volver: bool,
    pub fecha: u64,
    pub serie: u64,
}

impl Cabecera {
    pub fn en_bytes(&self) -> [u8; 512] {
        let mut b = [0u8; 512];
        b[0..16].copy_from_slice(MARCA);
        b[16..24].copy_from_slice(&self.invitado.to_le_bytes());
        let e: u32 = match self.estado {
            Estado::Ninguna => 0,
            Estado::Tomada => 1,
            Estado::Llena => 2,
        };
        b[24..28].copy_from_slice(&e.to_le_bytes());
        b[28..32].copy_from_slice(&(self.volver as u32).to_le_bytes());
        b[32..40].copy_from_slice(&self.fecha.to_le_bytes());
        b[40..48].copy_from_slice(&self.serie.to_le_bytes());
        b
    }

    /// `None` si no lleva la marca o no cuadra.
    pub fn de_bytes(b: &[u8]) -> Option<Cabecera> {
        if b.len() < 48 || &b[0..16] != MARCA {
            return None;
        }
        let u64_en = |i: usize| u64::from_le_bytes(b[i..i + 8].try_into().unwrap());
        let u32_en = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
        let estado = match u32_en(24) {
            0 => Estado::Ninguna,
            1 => Estado::Tomada,
            2 => Estado::Llena,
            _ => return None,
        };
        let volver = match u32_en(28) {
            0 => false,
            1 => true,
            _ => return None,
        };
        Some(Cabecera { invitado: u64_en(16), estado, volver, fecha: u64_en(32), serie: u64_en(40) })
    }
}

/// Dónde está cada cosa, de `g` y `total` (en sectores). `None` si no cabe ni un hueco.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Disposicion {
    pub invitado: u64,
    pub trozos: u64,
    pub mapa: u64,
    pub sectores_mapa: u64,
    pub zona: u64,
    pub huecos: u64,
    pub cabecera: u64,
}

impl Disposicion {
    pub fn de(invitado: u64, total: u64) -> Option<Disposicion> {
        if invitado == 0 || invitado % TROZO_SECTORES != 0 || total < 2 {
            return None;
        }
        let trozos = invitado / TROZO_SECTORES;
        let sectores_mapa = trozos.div_ceil(ENTRADAS_SECTOR);
        let zona = (invitado + sectores_mapa).div_ceil(TROZO_SECTORES) * TROZO_SECTORES;
        let cabecera = total - 1;
        if zona >= cabecera {
            return None;
        }
        let huecos = ((cabecera - zona) / TROZO_SECTORES).min(u32::MAX as u64 - 1);
        (huecos > 0).then_some(Disposicion { invitado, trozos, mapa: invitado, sectores_mapa, zona, huecos, cabecera })
    }
}

/// Por qué no se pudo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fallo {
    /// El disco no tiene sitio para instantáneas (sin cabecera).
    SinSitio,
    /// No hay instantánea a la que volver (o se llenó).
    SinInstantanea,
    /// El disco falló.
    Disco,
}

impl From<ErrorBloques> for Fallo {
    fn from(_: ErrorBloques) -> Self {
        Fallo::Disco
    }
}

/// El disco del invitado con su instantánea: lo que ve el invitado es [`Bloques`]; lo demás es de DashOS.
pub struct Instantaneas<B: Bloques> {
    disco: B,
    /// Sin sitio para instantáneas: todo pasa tal cual.
    sitio: Option<Disposicion>,
    cabecera: Cabecera,
    /// El mapa, en memoria (solo con sitio).
    mapa: Vec<u32>,
    usados: u64,
    trozo: Vec<u8>,
}

impl<B: Bloques> Instantaneas<B> {
    /// Lee la cabecera y, si hay instantánea, su mapa. Sin cabecera (o una que no cuadra con el disco), sin sitio.
    pub fn abrir(mut disco: B) -> Result<Self, ErrorBloques> {
        let total = disco.sectores();
        let mut s = [0u8; 512];
        let mut sitio = None;
        let mut cabecera = Cabecera { invitado: total, estado: Estado::Ninguna, volver: false, fecha: 0, serie: 0 };
        if total >= 2 {
            disco.leer(total - 1, &mut s)?;
            if let Some(c) = Cabecera::de_bytes(&s)
                && let Some(d) = Disposicion::de(c.invitado, total)
            {
                sitio = Some(d);
                cabecera = c;
            }
        }
        let mut yo = Instantaneas { disco, sitio, cabecera, mapa: Vec::new(), usados: 0, trozo: vec![0; TROZO_BYTES] };
        if let Some(d) = yo.sitio {
            yo.mapa = vec![0; d.trozos as usize];
            if yo.cabecera.estado == Estado::Tomada {
                yo.leer_mapa()?;
            } else {
                yo.cabecera.volver = false;
            }
        }
        Ok(yo)
    }

    fn leer_mapa(&mut self) -> Result<(), ErrorBloques> {
        let d = self.sitio.ok_or(ErrorBloques)?;
        let mut buf = vec![0u8; TROZO_BYTES];
        let mut k = 0u64;
        while k < d.sectores_mapa {
            let n = (d.sectores_mapa - k).min(TROZO_SECTORES);
            let b = &mut buf[..(n * SECTOR) as usize];
            self.disco.leer(d.mapa + k, b)?;
            for (i, e) in b.chunks_exact(4).enumerate() {
                let t = (k * ENTRADAS_SECTOR) as usize + i;
                if t < self.mapa.len() {
                    let v = u32::from_le_bytes(e.try_into().unwrap());
                    // Una entrada que apunta fuera de la zona no vale: la instantánea tampoco.
                    if v as u64 > d.huecos {
                        self.cabecera.estado = Estado::Llena;
                        self.cabecera.volver = false;
                        return Ok(());
                    }
                    self.mapa[t] = v;
                }
            }
            k += n;
        }
        self.usados = self.mapa.iter().map(|&v| v as u64).max().unwrap_or(0);
        Ok(())
    }

    /// Si el disco tiene sitio para instantáneas.
    pub fn con_sitio(&self) -> bool {
        self.sitio.is_some()
    }

    pub fn cabecera(&self) -> Cabecera {
        self.cabecera
    }

    /// Los huecos usados y los que hay (0 y 0 sin sitio).
    pub fn ocupacion(&self) -> (u64, u64) {
        (self.usados, self.sitio.map_or(0, |d| d.huecos))
    }

    fn escribir_cabecera(&mut self) -> Result<(), ErrorBloques> {
        let d = self.sitio.ok_or(ErrorBloques)?;
        let b = self.cabecera.en_bytes();
        self.disco.escribir(d.cabecera, &b)
    }

    /// Escribe el sector del mapa que lleva la entrada del trozo `t`.
    fn escribir_entrada(&mut self, t: usize) -> Result<(), ErrorBloques> {
        let d = self.sitio.ok_or(ErrorBloques)?;
        let s = t as u64 / ENTRADAS_SECTOR;
        let mut b = [0u8; 512];
        let primero = (s * ENTRADAS_SECTOR) as usize;
        for (i, e) in b.chunks_exact_mut(4).enumerate() {
            e.copy_from_slice(&self.mapa.get(primero + i).copied().unwrap_or(0).to_le_bytes());
        }
        self.disco.escribir(d.mapa + s, &b)
    }

    /// Toma la instantánea de ahora (suelta la anterior, y lo de volver que hubiera pedido). `fecha`, en segundos.
    pub fn tomar(&mut self, fecha: u64) -> Result<(), Fallo> {
        let d = self.sitio.ok_or(Fallo::SinSitio)?;
        // Primero que no vale (por si se corta a medias), después el mapa a cero, y la cabecera nueva.
        self.cabecera.estado = Estado::Ninguna;
        self.cabecera.volver = false;
        self.escribir_cabecera()?;
        self.disco.vaciar()?;
        self.trozo.fill(0);
        let mut k = 0;
        while k < d.sectores_mapa {
            let n = (d.sectores_mapa - k).min(TROZO_SECTORES);
            self.disco.escribir(d.mapa + k, &self.trozo[..(n * SECTOR) as usize])?;
            k += n;
        }
        self.mapa.fill(0);
        self.usados = 0;
        self.cabecera.estado = Estado::Tomada;
        self.cabecera.fecha = fecha;
        self.cabecera.serie += 1;
        self.escribir_cabecera()?;
        self.disco.vaciar()?;
        Ok(())
    }

    /// Apunta que hay que volver a la instantánea (lo hace [`Self::volver`], con el invitado parado: al arrancar).
    pub fn pedir_volver(&mut self) -> Result<(), Fallo> {
        if self.sitio.is_none() {
            return Err(Fallo::SinSitio);
        }
        if self.cabecera.estado != Estado::Tomada {
            return Err(Fallo::SinInstantanea);
        }
        self.cabecera.volver = true;
        self.escribir_cabecera()?;
        self.disco.vaciar()?;
        Ok(())
    }

    /// Vuelve a la instantánea (con el invitado parado): cada trozo copiado, a su sitio. La instantánea se queda (se
    /// puede volver otra vez a ella). Devuelve cuántos trozos volvieron.
    pub fn volver(&mut self) -> Result<u64, Fallo> {
        let d = self.sitio.ok_or(Fallo::SinSitio)?;
        if self.cabecera.estado != Estado::Tomada {
            return Err(Fallo::SinInstantanea);
        }
        let mut n = 0;
        for t in 0..self.mapa.len() {
            let k = self.mapa[t];
            if k == 0 {
                continue;
            }
            let desde = d.zona + (k as u64 - 1) * TROZO_SECTORES;
            self.disco.leer(desde, &mut self.trozo)?;
            self.disco.escribir(t as u64 * TROZO_SECTORES, &self.trozo)?;
            n += 1;
        }
        self.disco.vaciar()?;
        self.trozo.fill(0);
        let mut k = 0;
        while k < d.sectores_mapa {
            let s = (d.sectores_mapa - k).min(TROZO_SECTORES);
            self.disco.escribir(d.mapa + k, &self.trozo[..(s * SECTOR) as usize])?;
            k += s;
        }
        self.mapa.fill(0);
        self.usados = 0;
        self.cabecera.volver = false;
        self.escribir_cabecera()?;
        self.disco.vaciar()?;
        Ok(n)
    }

    /// Antes de que el invitado escriba en `[sector, sector + n)`: guarda lo viejo de los trozos que aún no tienen
    /// copia. Con la zona llena, la instantánea deja de valer.
    fn guardar_lo_viejo(&mut self, sector: u64, n: u64) -> Result<(), ErrorBloques> {
        let Some(d) = self.sitio else { return Ok(()) };
        if self.cabecera.estado != Estado::Tomada || n == 0 {
            return Ok(());
        }
        let (t0, t1) = (sector / TROZO_SECTORES, (sector + n - 1) / TROZO_SECTORES);
        let mut copiados = false;
        for t in t0..=t1.min(d.trozos - 1) {
            if self.mapa[t as usize] != 0 {
                continue;
            }
            if self.usados >= d.huecos {
                // Sin sitio: la instantánea ya no vale (lo de antes de este trozo no se podría volver a poner).
                self.cabecera.estado = Estado::Llena;
                self.cabecera.volver = false;
                if copiados {
                    self.disco.vaciar()?;
                }
                self.escribir_cabecera()?;
                return self.disco.vaciar();
            }
            self.disco.leer(t * TROZO_SECTORES, &mut self.trozo)?;
            self.disco.escribir(d.zona + self.usados * TROZO_SECTORES, &self.trozo)?;
            self.usados += 1;
            self.mapa[t as usize] = self.usados as u32;
            self.escribir_entrada(t as usize)?;
            copiados = true;
        }
        if copiados {
            self.disco.vaciar()?;
        }
        Ok(())
    }
}

impl<B: Bloques> Bloques for Instantaneas<B> {
    fn sectores(&self) -> u64 {
        self.sitio.map_or_else(|| self.disco.sectores(), |d| d.invitado)
    }
    fn solo_lectura(&self) -> bool {
        self.disco.solo_lectura()
    }
    fn leer(&mut self, sector: u64, buf: &mut [u8]) -> Result<(), ErrorBloques> {
        let n = buf.len() as u64 / SECTOR;
        if sector.checked_add(n).is_none_or(|f| f > self.sectores()) {
            return Err(ErrorBloques);
        }
        self.disco.leer(sector, buf)
    }
    fn escribir(&mut self, sector: u64, datos: &[u8]) -> Result<(), ErrorBloques> {
        let n = datos.len() as u64 / SECTOR;
        if sector.checked_add(n).is_none_or(|f| f > self.sectores()) {
            return Err(ErrorBloques);
        }
        self.guardar_lo_viejo(sector, n)?;
        self.disco.escribir(sector, datos)
    }
    fn vaciar(&mut self) -> Result<(), ErrorBloques> {
        self.disco.vaciar()
    }
    fn id(&self) -> [u8; 20] {
        self.disco.id()
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::virtio::bloque::DiscoEnMemoria;

    /// Un disco de `trozos` trozos para el invitado y sitio para `huecos` copias, con su cabecera.
    fn disco(trozos: u64, huecos: u64) -> DiscoEnMemoria {
        let g = trozos * TROZO_SECTORES;
        let m = trozos.div_ceil(ENTRADAS_SECTOR);
        let z = (g + m).div_ceil(TROZO_SECTORES) * TROZO_SECTORES;
        let total = z + huecos * TROZO_SECTORES + 1;
        let mut datos = vec![0u8; (total * SECTOR) as usize];
        // Lo del invitado: cada trozo con su número.
        for t in 0..trozos {
            let i = (t * TROZO_SECTORES * SECTOR) as usize;
            datos[i..i + TROZO_BYTES].fill(t as u8 + 1);
        }
        let c = Cabecera { invitado: g, estado: Estado::Ninguna, volver: false, fecha: 0, serie: 0 };
        let i = ((total - 1) * SECTOR) as usize;
        datos[i..i + 512].copy_from_slice(&c.en_bytes());
        DiscoEnMemoria { datos, solo_lectura: false }
    }

    fn leer_trozo(i: &mut Instantaneas<DiscoEnMemoria>, t: u64) -> Vec<u8> {
        let mut b = vec![0u8; TROZO_BYTES];
        i.leer(t * TROZO_SECTORES, &mut b).unwrap();
        b
    }

    #[test]
    fn sin_cabecera_todo_pasa_tal_cual() {
        let d = DiscoEnMemoria { datos: vec![7u8; 4 * TROZO_BYTES], solo_lectura: false };
        let mut i = Instantaneas::abrir(d).unwrap();
        assert!(!i.con_sitio());
        assert_eq!(i.sectores(), 4 * TROZO_SECTORES);
        assert_eq!(i.tomar(1), Err(Fallo::SinSitio));
        assert_eq!(i.pedir_volver(), Err(Fallo::SinSitio));
        i.escribir(0, &[1u8; 512]).unwrap();
        assert_eq!(leer_trozo(&mut i, 0)[0], 1);
    }

    #[test]
    fn el_invitado_no_ve_ni_toca_lo_de_detras() {
        let mut i = Instantaneas::abrir(disco(4, 2)).unwrap();
        assert!(i.con_sitio());
        assert_eq!(i.sectores(), 4 * TROZO_SECTORES);
        let mut b = [0u8; 512];
        assert!(i.leer(4 * TROZO_SECTORES, &mut b).is_err());
        assert!(i.escribir(4 * TROZO_SECTORES - 1 + 1, &b).is_err());
        assert!(i.escribir(u64::MAX, &b).is_err());
        i.escribir(4 * TROZO_SECTORES - 1, &b).unwrap();
    }

    #[test]
    fn tomar_escribir_y_volver() {
        let mut i = Instantaneas::abrir(disco(4, 4)).unwrap();
        i.tomar(1234).unwrap();
        assert_eq!(i.cabecera().estado, Estado::Tomada);
        assert_eq!(i.cabecera().serie, 1);
        // Escribe en el trozo 1 (dos veces: se copia una) y en el final del 2 y el principio del 3 (de una vez).
        i.escribir(TROZO_SECTORES + 3, &[0xaa; 1024]).unwrap();
        i.escribir(TROZO_SECTORES + 9, &[0xbb; 512]).unwrap();
        i.escribir(3 * TROZO_SECTORES - 1, &[0xcc; 1024]).unwrap();
        assert_eq!(i.ocupacion(), (3, 4));
        assert_eq!(leer_trozo(&mut i, 1)[3 * 512], 0xaa);
        // Lo de volver dura aunque se cierre: se abre otra vez del mismo disco.
        i.pedir_volver().unwrap();
        let d = i.disco;
        let mut i = Instantaneas::abrir(d).unwrap();
        assert!(i.cabecera().volver);
        assert_eq!(i.ocupacion().0, 3);
        assert_eq!(i.volver().unwrap(), 3);
        for t in 0..4 {
            assert!(leer_trozo(&mut i, t).iter().all(|&x| x == t as u8 + 1), "trozo {t}");
        }
        assert!(!i.cabecera().volver);
        // La instantánea se queda: se puede volver otra vez.
        i.escribir(0, &[0xdd; 512]).unwrap();
        assert_eq!(i.volver().unwrap(), 1);
        assert_eq!(leer_trozo(&mut i, 0)[0], 1);
    }

    #[test]
    fn sin_sitio_la_instantanea_deja_de_valer() {
        let mut i = Instantaneas::abrir(disco(4, 2)).unwrap();
        i.tomar(1).unwrap();
        i.escribir(0, &[9; 512]).unwrap();
        i.escribir(TROZO_SECTORES, &[9; 512]).unwrap();
        assert_eq!(i.cabecera().estado, Estado::Tomada);
        i.escribir(2 * TROZO_SECTORES, &[9; 512]).unwrap();
        assert_eq!(i.cabecera().estado, Estado::Llena);
        assert_eq!(i.pedir_volver(), Err(Fallo::SinInstantanea));
        assert_eq!(i.volver(), Err(Fallo::SinInstantanea));
        // Lo escrito, escrito.
        assert_eq!(leer_trozo(&mut i, 2)[0], 9);
        // Y otra nueva vale.
        i.tomar(2).unwrap();
        assert_eq!(i.cabecera().serie, 2);
        assert_eq!(i.cabecera().estado, Estado::Tomada);
    }

    #[test]
    fn tomar_otra_suelta_la_anterior_y_lo_de_volver() {
        let mut i = Instantaneas::abrir(disco(2, 4)).unwrap();
        i.tomar(1).unwrap();
        i.escribir(0, &[5; 512]).unwrap();
        i.pedir_volver().unwrap();
        i.tomar(2).unwrap();
        assert!(!i.cabecera().volver);
        assert_eq!(i.ocupacion().0, 0);
        assert_eq!(i.volver().unwrap(), 0);
        assert_eq!(leer_trozo(&mut i, 0)[0], 5);
    }

    #[test]
    fn un_mapa_roto_no_se_usa() {
        let mut i = Instantaneas::abrir(disco(2, 2)).unwrap();
        i.tomar(1).unwrap();
        i.escribir(0, &[5; 512]).unwrap();
        let mut d = i.disco;
        // La entrada del trozo 0 apunta fuera de la zona.
        let mapa = (2 * TROZO_SECTORES * SECTOR) as usize;
        d.datos[mapa..mapa + 4].copy_from_slice(&99u32.to_le_bytes());
        let mut i = Instantaneas::abrir(d).unwrap();
        assert_eq!(i.cabecera().estado, Estado::Llena);
        assert_eq!(i.volver(), Err(Fallo::SinInstantanea));
    }

    #[test]
    fn cabeceras_raras() {
        assert!(Cabecera::de_bytes(&[0u8; 512]).is_none());
        let mut b = Cabecera { invitado: 128, estado: Estado::Tomada, volver: true, fecha: 5, serie: 7 }.en_bytes();
        assert_eq!(Cabecera::de_bytes(&b).unwrap().serie, 7);
        b[24] = 9;
        assert!(Cabecera::de_bytes(&b).is_none());
        assert!(Disposicion::de(100, 10_000).is_none());
        assert!(Disposicion::de(128, 130).is_none());
        assert!(Disposicion::de(0, 10_000).is_none());
        // Una cabecera que dice más sectores de los que hay: sin sitio, el invitado ve todo.
        let d = DiscoEnMemoria { datos: vec![0u8; 2 * TROZO_BYTES], solo_lectura: false };
        let mut d = d;
        let n = d.datos.len();
        d.datos[n - 512..].copy_from_slice(&Cabecera { invitado: 1 << 40, estado: Estado::Ninguna, volver: false, fecha: 0, serie: 0 }.en_bytes());
        let i = Instantaneas::abrir(d).unwrap();
        assert!(!i.con_sitio());
    }
}
