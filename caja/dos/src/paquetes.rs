//! DoPkt(port, action, arg1..arg5): un paquete al puerto de un volumen. En la caja no hay procesos que lleven los
//! volúmenes (su puerto es de mentira: el de su `DosList` y el que da DeviceProc), así que dos atiende aquí las acciones
//! más usadas con lo que ya tiene, y devuelve en D0 lo que daría el manejador (res1) y en IoErr su res2. Lo comprobado
//! contra el oráculo (`pruebas68k/paquete.c`, en `RAM:` de AmigaOS 3.1). Los nombres llegan en BSTR; los cerrojos y las
//! FileInfoBlock, en BPTR. Las acciones con un nombre lo buscan desde el cerrojo que dan (se pone un momento como
//! cajón actual de la tarea). Lo que no se sabe, ERROR_ACTION_NOT_KNOWN, como un manejador que no lo entiende.

use alloc::vec::Vec;

use crate::errores::*;
use crate::estructuras::*;
use crate::fs::SistemaArchivos;
use crate::*;

const ACTION_CURRENT_VOLUME: u32 = 7;
const ACTION_LOCATE_OBJECT: u32 = 8;
const ACTION_FREE_LOCK: u32 = 15;
const ACTION_DELETE_OBJECT: u32 = 16;
const ACTION_COPY_DIR: u32 = 19;
const ACTION_SET_PROTECT: u32 = 21;
const ACTION_CREATE_DIR: u32 = 22;
const ACTION_EXAMINE_OBJECT: u32 = 23;
const ACTION_EXAMINE_NEXT: u32 = 24;
const ACTION_FLUSH: u32 = 27;
const ACTION_SET_COMMENT: u32 = 28;
const ACTION_PARENT: u32 = 29;
const ACTION_IS_FILESYSTEM: u32 = 1027;

impl<F: SistemaArchivos> Dos<F> {
    /// Un BSTR (su BPTR): los bytes.
    fn bstr<C: Caja>(c: &C, b: u32) -> R<Vec<u8>> {
        let d = b << 2;
        let n = Self::l8(c, d)? as u32;
        Self::bytes(c, d + 1, n)
    }

    /// El nombre y el comentario de una FileInfoBlock, de cadena de C a BSTR, como los deja el manejador (Examine de
    /// dos los pasa después a C; por paquete llegan así: oráculo).
    fn fib_en_bstr<C: Caja>(c: &mut C, fib: u32) -> R<()> {
        for (desde, max) in [(fib::FIB_FILENAME, 108u32), (fib::FIB_COMMENT, 80)] {
            let b = Self::bytes(c, fib + desde, max)?;
            let n = b.iter().position(|&x| x == 0).unwrap_or(b.len()).min(max as usize - 1);
            let mut t = Vec::with_capacity(n + 1);
            t.push(n as u8);
            t.extend_from_slice(&b[..n]);
            Self::poner(c, fib + desde, &t)?;
        }
        Ok(())
    }

    /// `f` con el cerrojo `cerrojo` (BPTR) como cajón actual de la tarea; luego, el de antes.
    fn desde<C: Caja, T>(&mut self, c: &mut C, cerrojo: u32, f: impl FnOnce(&mut Self, &mut C) -> R<T>) -> R<T> {
        let antes = self.campo(c, process::PR_CURRENTDIR);
        self.poner_campo(c, process::PR_CURRENTDIR, cerrojo);
        let r = f(self, c);
        self.poner_campo(c, process::PR_CURRENTDIR, antes);
        r
    }

    /// DoPkt: res1 (D0); el res2 va a IoErr (0 si fue bien; el error, si no).
    pub(crate) fn do_pkt<C: Caja>(&mut self, c: &mut C, puerto: u32, accion: u32, a: [u32; 5]) -> R<u32> {
        let Some(vol) = self.volumenes.iter().position(|v| v.puerto == puerto && puerto != 0) else {
            return Err(E::Io(ERROR_ACTION_NOT_KNOWN));
        };
        let r = match accion {
            ACTION_IS_FILESYSTEM | ACTION_FLUSH => DOSTRUE,
            ACTION_CURRENT_VOLUME => self.volumenes[vol].doslist >> 2,
            ACTION_LOCATE_OBJECT => {
                let n = Self::bstr(c, a[1])?;
                self.desde(c, a[0], |s, c| s.lock_ruta(c, &n, a[2] as i32))? >> 2
            }
            ACTION_FREE_LOCK => {
                self.unlock(c, a[0])?;
                DOSTRUE
            }
            ACTION_COPY_DIR => self.dup_lock(c, a[0])?,
            ACTION_PARENT => self.parent_dir(c, a[0])?,
            ACTION_EXAMINE_OBJECT => {
                self.examine(c, a[0], a[1] << 2)?;
                Self::fib_en_bstr(c, a[1] << 2)?;
                DOSTRUE
            }
            ACTION_EXAMINE_NEXT => {
                self.ex_next(c, a[0], a[1] << 2)?;
                Self::fib_en_bstr(c, a[1] << 2)?;
                DOSTRUE
            }
            ACTION_DELETE_OBJECT => {
                let n = Self::bstr(c, a[1])?;
                self.desde(c, a[0], |s, c| s.delete_file(c, &n))?;
                DOSTRUE
            }
            ACTION_CREATE_DIR => {
                let n = Self::bstr(c, a[1])?;
                self.desde(c, a[0], |s, c| s.crear_cajon(c, &n))? >> 2
            }
            ACTION_SET_COMMENT => {
                let (n, cm) = (Self::bstr(c, a[2])?, Self::bstr(c, a[3])?);
                self.desde(c, a[1], |s, c| s.set_comment(c, &n, &cm))?;
                DOSTRUE
            }
            ACTION_SET_PROTECT => {
                let n = Self::bstr(c, a[2])?;
                self.desde(c, a[1], |s, c| s.set_protection(c, &n, a[3]))?;
                DOSTRUE
            }
            _ => return Err(E::Io(ERROR_ACTION_NOT_KNOWN)),
        };
        self.poner_io_err(c, 0);
        Ok(r)
    }
}
