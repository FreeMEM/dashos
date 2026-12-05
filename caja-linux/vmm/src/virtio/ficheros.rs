//! virtio-fs (virtio 1.2, §5.11): las carpetas compartidas de la caja Linux (todo es una caja, tarea 4; S7, como en
//! ChromeOS). Especificación: `docs/spec/virtio-fs.md`.
//!
//! Dos colas: la 0 (hiprio, los olvidos) y la 1 (las peticiones); sin notificaciones ni DAX. Cada cadena es una
//! petición FUSE: se lee entera su parte legible (hasta `MAX_PETICION`), la atiende [`Servidor`] y se escribe la
//! respuesta en la parte escribible. Las que no tienen respuesta (FORGET) vuelven con 0 bytes. El invitado monta con
//! `mount -t virtiofs <etiqueta> <dir>`.

use alloc::boxed::Box;
use alloc::vec::Vec;

use super::cola::ColaPartida;
use super::consola::copiar_config;
use super::fuse::{Ficheros, MAX_PETICION, Servidor};
use super::{AparatoVirtio, ErrorVirtio, F_INDIRECT_DESC, vaciar_cola};
use crate::memoria::MemoriaInvitado;

pub const ID_FICHEROS: u32 = 26;
/// Tamaño de cada cola (spec §1.4: con 32 páginas por petición basta con 128).
pub const TAM_COLA: u16 = 128;

pub struct AparatoFicheros {
    servidor: Servidor,
    /// La configuración: la etiqueta (36 bytes) y el número de colas de peticiones (1).
    config: [u8; 40],
    buf: Vec<u8>,
}

impl AparatoFicheros {
    /// `etiqueta`: lo que se escribe en `mount` (hasta 36 bytes, sin 0 ni saltos de línea). `uid` y `gid`: el usuario
    /// de la caja en el invitado.
    pub fn nuevo(fs: Box<dyn Ficheros>, etiqueta: &str, uid: u32, gid: u32) -> Self {
        let mut config = [0u8; 40];
        let e = etiqueta.as_bytes();
        let n = e.len().min(36);
        config[..n].copy_from_slice(&e[..n]);
        config[36..40].copy_from_slice(&1u32.to_le_bytes());
        Self { servidor: Servidor::nuevo(fs, uid, gid), config, buf: alloc::vec![0; MAX_PETICION] }
    }

    pub fn servidor(&self) -> &Servidor {
        &self.servidor
    }
}

impl AparatoVirtio for AparatoFicheros {
    fn tipo(&self) -> u32 {
        ID_FICHEROS
    }

    fn caracteristicas(&self) -> u64 {
        F_INDIRECT_DESC
    }

    fn colas_max(&self) -> &[u16] {
        &[TAM_COLA, TAM_COLA]
    }

    fn leer_config(&self, desp: u64, datos: &mut [u8]) {
        copiar_config(&self.config, desp, datos);
    }

    fn reiniciar(&mut self) {
        self.servidor.reiniciar();
    }

    fn atender(&mut self, cola: u16, colas: &mut [ColaPartida], mem: &mut dyn MemoriaInvitado) -> Result<bool, ErrorVirtio> {
        let Some(q) = colas.get_mut(cola as usize) else { return Ok(false) };
        let (servidor, buf) = (&mut self.servidor, &mut self.buf);
        vaciar_cola(q, mem, |c, mem| {
            let n = c.lector().leer(mem, buf)?;
            let cabe = usize::try_from(c.bytes_escritura()).unwrap_or(usize::MAX);
            match servidor.atender(&buf[..n], cabe) {
                Some(r) => Ok(c.escritor().escribir(mem, &r)? as u32),
                None => Ok(0),
            }
        })
    }
}
