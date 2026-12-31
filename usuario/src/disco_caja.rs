//! El disco de Arch de la caja Linux: la partición de la caja en el NVMe, por el servicio de disco. Lo usan la caja de
//! ARM (`bin/caja_linux.rs`) y la de x86 (`bin/caja_linux_x86.rs`).
//!
//! El servicio de disco (`nvme`, protocolo en `docs/referencia/servicios.md`) da a la caja, por su nombre, la partición
//! de la caja Linux de la tabla GPT (`dashos::particiones`), como si fuera un disco entero: su sector 0 es el primero de
//! la partición y no puede nombrar nada de fuera. Al abrir, da una ventana de memoria DMA de 128 KB que comparten los dos;
//! cada lectura o escritura es una petición por el canal con los sectores y el sitio en la ventana, y el disco lee o
//! escribe ahí sin copias. La caja copia entre la ventana y la RAM del invitado. Las peticiones van de una en una, con la
//! vCPU parada en su escritura a QueueNotify (una vCPU: el invitado no hace nada mientras tanto).
//!
//! Si el servicio no contesta a tiempo, el invitado ve un error, pero la petición sigue viva: el servicio la hará y usará
//! la ventana. Por eso cada petición lleva su número, que la respuesta repite, y hasta que llega la que se debe no se toca
//! la ventana ni se pide nada más (disco-tardio, `docs/bitacoras/disco-tardio.md`).

use alloc::rc::Rc;
use alloc::string::String;
use core::cell::{Cell, RefCell};

use caja_vmm::virtio::bloque::{Bloques, ErrorBloques};

const VA_VENTANA_DISCO: usize = 0x32_0000_0000;
/// Lo que se pide al disco de una vez (la mitad de la ventana; la otra es para lo que el servicio lee por adelantado).
const PIEZA_DISCO: usize = 64 * 1024;
const D_ABRIR: u32 = 0;
const D_LEER: u32 = 1;
const D_ESCRIBIR: u32 = 2;
const D_VACIAR: u32 = 5;
/// Lo que se espera una respuesta del servicio de disco: al abrir, puede estar arrancando todavía.
const PLAZO_ABRIR_US: u64 = 30_000_000;
const PLAZO_DISCO_US: u64 = 10_000_000;

/// Lecturas, escrituras (peticiones al servicio y KB) y errores del disco de Arch.
#[derive(Default, Clone, Copy)]
pub struct CuentasDisco {
    pub lecturas: u64,
    pub kb_leidos: u64,
    pub escrituras: u64,
    pub kb_escritos: u64,
    pub vaciados: u64,
    pub errores: u64,
}

pub struct DiscoNvme {
    canal: u32,
    lectura: u32,
    vuelta: u32,
    pub sectores: u64,
    /// Lo que se espera a cada petición (`bin/disco_tarde.rs` lo acorta para no tardar tanto).
    pub plazo_us: u64,
    /// El número de la última petición, y si el servicio aún debe su respuesta (venció el plazo).
    numero: Cell<u32>,
    debe: Cell<bool>,
    cuentas: Rc<RefCell<CuentasDisco>>,
}

impl DiscoNvme {
    /// Espera hasta `hasta` (reloj en µs) la respuesta de la última petición, y tira las de otras. Nada si no llega.
    fn respuesta(&self, hasta: u64) -> Option<([u8; 24], Option<u32>)> {
        loop {
            let mut r = [0u8; 24];
            let mut ll = [0u32; 1];
            let queda = hasta.saturating_sub(dashos::ahora_us()).max(1);
            let (n, k, _) = dashos::canal_leer_plazo(self.lectura, &mut r, &mut ll, queda);
            let llave = (k > 0).then_some(ll[0]);
            if n == 24 && u32::from_le_bytes(r[4..8].try_into().unwrap()) == self.numero.get() {
                self.debe.set(false);
                return Some((r, llave));
            }
            if let Some(l) = llave {
                dashos::cerrar(l);
            }
            if n < 0 || dashos::ahora_us() >= hasta {
                return None;
            }
        }
    }

    /// Si el servicio debe una respuesta, la espera como mucho `plazo_us` y la tira. Con `false` aún la debe: puede estar
    /// usando la ventana, y no se le puede pedir nada.
    fn al_dia(&self, plazo_us: u64) -> bool {
        if !self.debe.get() {
            return true;
        }
        match self.respuesta(dashos::ahora_us() + plazo_us) {
            Some((_, llave)) => {
                if let Some(l) = llave {
                    dashos::cerrar(l);
                }
                true
            }
            None => false,
        }
    }

    /// Una petición y su respuesta: (estado, sectores de su tramo, tamaño del sector, la llave que venga). Nada si no
    /// llega a tiempo, o si aún se debe la de antes.
    fn pedir(&self, orden: u32, cuantos: u32, primero: u64, plazo_us: u64) -> Option<(i32, u64, u32, Option<u32>)> {
        if !self.al_dia(plazo_us) {
            return None;
        }
        self.numero.set(self.numero.get().wrapping_add(1));
        let mut p = [0u8; 24];
        p[20..24].copy_from_slice(&self.numero.get().to_le_bytes());
        p[0..4].copy_from_slice(&orden.to_le_bytes());
        p[4..8].copy_from_slice(&cuantos.to_le_bytes());
        p[8..16].copy_from_slice(&primero.to_le_bytes());
        let copia = dashos::llave_duplicar(self.vuelta, dashos::ESCRIBIR | dashos::TRANSFERIR, 0);
        if copia <= 0 {
            return None;
        }
        if dashos::canal_escribir(self.canal, &p, &[copia as u32]) != 0 {
            dashos::cerrar(copia as u32);
            return None;
        }
        self.debe.set(true);
        let (r, llave) = self.respuesta(dashos::ahora_us() + plazo_us)?;
        let u32_en = |i: usize| u32::from_le_bytes(r[i..i + 4].try_into().unwrap());
        Some((u32_en(0) as i32, u32_en(8) as u64 | (u32_en(12) as u64) << 32, u32_en(16), llave))
    }

    /// Abre la partición de la caja: el disco, o por qué no.
    pub fn abrir(canal: u32, cuentas: &Rc<RefCell<CuentasDisco>>) -> Result<Self, String> {
        let (lectura, vuelta) = dashos::canal_crear();
        let d = DiscoNvme { canal, lectura, vuelta, sectores: 0, plazo_us: PLAZO_DISCO_US, numero: Cell::new(0), debe: Cell::new(false), cuentas: cuentas.clone() };
        let Some((estado, sectores, tam_sector, ventana)) = d.pedir(D_ABRIR, 0, 0, PLAZO_ABRIR_US) else {
            return Err(String::from("el servicio de disco no contesta"));
        };
        let Some(v) = ventana.filter(|_| estado == 0) else {
            // -6: sin tramo (no hay partición de la caja Linux en el disco).
            return Err(alloc::format!("el servicio de disco no lo abre (estado {})", estado));
        };
        if tam_sector != 512 || sectores == 0 {
            return Err(alloc::format!("sectores de {} bytes (se esperan de 512)", tam_sector));
        }
        if dashos::memoria_tamano(v) < 2 * PIEZA_DISCO as i64 || dashos::memoria_proyectar(v, VA_VENTANA_DISCO, true) != 0 {
            return Err(String::from("su ventana no se proyecta"));
        }
        Ok(DiscoNvme { sectores, ..d })
    }

    /// Lee o escribe `n` sectores desde `sector` por la ventana (de pieza en pieza). Para escribir, `copiar` pone los
    /// datos en la ventana antes; para leer, los saca después.
    fn mover(&mut self, orden: u32, sector: u64, buf_len: usize, mut copiar: impl FnMut(usize, &mut [u8])) -> Result<(), ErrorBloques> {
        let mut hecho = 0;
        while hecho < buf_len {
            let k = (buf_len - hecho).min(PIEZA_DISCO);
            // Antes de poner nada en la ventana: si el servicio debe una respuesta, aún puede estar usándola.
            if !self.al_dia(self.plazo_us) {
                self.cuentas.borrow_mut().errores += 1;
                return Err(ErrorBloques);
            }
            // SAFETY: la ventana del servicio de disco, proyectada en `VA_VENTANA_DISCO` (al menos 128 KB); solo la
            // tocan el servicio (mientras debe una respuesta) y este hilo (cuando no la debe).
            let ventana = unsafe { core::slice::from_raw_parts_mut(VA_VENTANA_DISCO as *mut u8, k) };
            if orden == D_ESCRIBIR {
                copiar(hecho, ventana);
                dashos::barrera();
            }
            let r = self.pedir(orden, (k / 512) as u32, sector + (hecho / 512) as u64, self.plazo_us);
            let mut c = self.cuentas.borrow_mut();
            if !matches!(r, Some((0, ..))) {
                c.errores += 1;
                return Err(ErrorBloques);
            }
            if orden == D_LEER {
                dashos::barrera();
                copiar(hecho, ventana);
                c.lecturas += 1;
                c.kb_leidos += k as u64 / 1024;
            } else {
                c.escrituras += 1;
                c.kb_escritos += k as u64 / 1024;
            }
            hecho += k;
        }
        Ok(())
    }
}

impl Bloques for DiscoNvme {
    fn sectores(&self) -> u64 {
        self.sectores
    }
    fn leer(&mut self, sector: u64, buf: &mut [u8]) -> Result<(), ErrorBloques> {
        let n = buf.len();
        self.mover(D_LEER, sector, n, |o, v| buf[o..o + v.len()].copy_from_slice(v))
    }
    fn escribir(&mut self, sector: u64, datos: &[u8]) -> Result<(), ErrorBloques> {
        self.mover(D_ESCRIBIR, sector, datos.len(), |o, v| v.copy_from_slice(&datos[o..o + v.len()]))
    }
    fn vaciar(&mut self) -> Result<(), ErrorBloques> {
        self.cuentas.borrow_mut().vaciados += 1;
        match self.pedir(D_VACIAR, 0, 0, self.plazo_us) {
            Some((0, ..)) => Ok(()),
            _ => {
                self.cuentas.borrow_mut().errores += 1;
                Err(ErrorBloques)
            }
        }
    }
    fn id(&self) -> [u8; 20] {
        *b"dashos-caja-arch\0\0\0\0"
    }
}

