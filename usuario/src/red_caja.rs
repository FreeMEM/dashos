//! La red del invitado: un puerto del servicio de red (H9, `protocolo::red::PUERTO`). Lo usan la caja de ARM
//! (`bin/caja_linux.rs`) y la de x86 (`bin/caja_linux_x86.rs`).
//!
//! La tarjeta virtio-net del invitado tiene su propia MAC y sale a la red por la tarjeta de verdad de DashOS: el servicio
//! de red hace de puente (lo que llega para esa MAC o de difusión va al puerto; lo que sale del puerto, con esa MAC de
//! origen, a la tarjeta). Las tramas van por una memoria que crea el servicio: ranuras de recibir (las escribe él) y de
//! enviar (las escribe la caja). Un hilo espera en el canal sus avisos y despierta a la vCPU.

use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::RefCell;

use dashos::println;
use dashos::protocolo::red as rp;

use super::COMPARTIDO;

const VA_RED: usize = 0x31_0000_0000;
const PILA_RED: usize = 64 * 1024;

/// El lado de la caja del puerto: el `ExtremoRed` de la virtio-net del invitado.
pub struct RedCaja {
    red: u32,
    rx: u32,
    tx: u32,
    /// Tramas del invitado que no cupieron, y tramas del servicio con un largo imposible.
    perdidas: Rc<RefCell<(u64, u64, u64, u64)>>,
}

fn red_palabra(i: usize) -> u32 {
    // SAFETY: la memoria del puerto, proyectada en `VA_RED` mientras vive la caja; las palabras de la cabecera.
    unsafe { core::ptr::read_volatile((VA_RED + 4 * i) as *const u32) }
}

fn red_poner(i: usize, v: u32) {
    // SAFETY: como `red_palabra`.
    unsafe { core::ptr::write_volatile((VA_RED + 4 * i) as *mut u32, v) }
}

impl caja_vmm::virtio::red::ExtremoRed for RedCaja {
    fn enviar(&mut self, trama: &[u8]) {
        let escritas = red_palabra(rp::T_TX_ESCRITAS);
        let mut c = self.perdidas.borrow_mut();
        if escritas.wrapping_sub(red_palabra(rp::T_TX_LEIDAS)) >= self.tx || trama.len() > rp::MAX_TRAMA {
            c.0 += 1;
            return;
        }
        let ranura = VA_RED + 64 + (self.rx + escritas % self.tx) as usize * rp::RANURA;
        // SAFETY: una ranura de enviar del puerto, dentro de su memoria; la trama cabe (`MAX_TRAMA` < `RANURA` - 16).
        unsafe {
            core::ptr::copy_nonoverlapping(trama.as_ptr(), (ranura + rp::RANURA_DATOS) as *mut u8, trama.len());
            core::ptr::write_volatile(ranura as *mut u32, trama.len() as u32);
        }
        dashos::barrera();
        red_poner(rp::T_TX_ESCRITAS, escritas.wrapping_add(1));
        c.2 += 1;
        let m = rp::TRAMAS_PUERTO.to_le_bytes();
        dashos::canal_escribir(self.red, &m, &[]);
    }

    fn hay_trama(&self) -> bool {
        red_palabra(rp::T_RX_ESCRITAS) != red_palabra(rp::T_RX_LEIDAS)
    }

    fn recibir(&mut self) -> Option<Vec<u8>> {
        let (escritas, leidas) = (red_palabra(rp::T_RX_ESCRITAS), red_palabra(rp::T_RX_LEIDAS));
        if escritas == leidas {
            return None;
        }
        let mut c = self.perdidas.borrow_mut();
        // El servicio no puede tener más llenas que ranuras: si lo dice, se tira todo.
        if escritas.wrapping_sub(leidas) > self.rx {
            c.1 += 1;
            red_poner(rp::T_RX_LEIDAS, escritas);
            return None;
        }
        dashos::barrera();
        let ranura = VA_RED + 64 + (leidas % self.rx) as usize * rp::RANURA;
        // SAFETY: una ranura de recibir del puerto.
        let n = unsafe { core::ptr::read_volatile(ranura as *const u32) } as usize;
        let t = (rp::MIN_TRAMA..=rp::MAX_TRAMA).contains(&n).then(|| {
            let mut v = alloc::vec![0u8; n];
            // SAFETY: como arriba; `n` cabe en la ranura.
            unsafe { core::ptr::copy_nonoverlapping((ranura + rp::RANURA_DATOS) as *const u8, v.as_mut_ptr(), n) };
            v
        });
        dashos::barrera();
        red_poner(rp::T_RX_LEIDAS, leidas.wrapping_add(1));
        match t {
            Some(t) => {
                c.3 += 1;
                Some(t)
            }
            None => {
                c.1 += 1;
                // Una trama vacía: el aparato devuelve el búfer sin nada.
                Some(Vec::new())
            }
        }
    }
}

/// Pide al servicio de red un puerto para la MAC `mac` (5 s como mucho) y lanza el hilo que espera sus avisos.
pub fn abrir_red(red: u32, mac: [u8; 6], perdidas: &Rc<RefCell<(u64, u64, u64, u64)>>) -> Option<RedCaja> {
    let (lectura, suyo) = dashos::canal_crear();
    let mut m = [0u8; 10];
    m[0..4].copy_from_slice(&rp::PUERTO.to_le_bytes());
    m[4..10].copy_from_slice(&mac);
    if dashos::canal_escribir(red, &m, &[suyo]) != 0 {
        dashos::cerrar(lectura);
        dashos::cerrar(suyo);
        return None;
    }
    let mut r = [0u8; 8];
    let mut ll = [0u32; 1];
    let (n, k, _) = dashos::canal_leer_plazo(lectura, &mut r, &mut ll, 5_000_000);
    let estado = if n == 8 { i32::from_le_bytes(r[4..8].try_into().unwrap()) } else { n as i32 };
    if n != 8 || k != 1 || estado != 0 || dashos::memoria_proyectar(ll[0], VA_RED, true) != 0 {
        println!("  [caja-linux] red: el servicio de red no da un puerto ({}): sin red", estado);
        dashos::cerrar(lectura);
        return None;
    }
    let (rx, tx) = (red_palabra(rp::T_RANURAS_RX), red_palabra(rp::T_RANURAS_TX));
    let tam = dashos::memoria_tamano(ll[0]);
    if !(1..=256).contains(&rx) || !(1..=256).contains(&tx) || 64 + (rx + tx) as i64 * rp::RANURA as i64 > tam {
        println!("  [caja-linux] red: el puerto no cuadra ({} y {} ranuras en {} bytes): sin red", rx, tx, tam);
        return None;
    }
    let pila: &'static mut [u8] = Box::leak(alloc::vec![0u8; PILA_RED].into_boxed_slice());
    if dashos::hilos::crear(hilo_red, lectura as u64, pila, 0) < 0 {
        return None;
    }
    Some(RedCaja { red, rx, tx, perdidas: perdidas.clone() })
}

/// Espera los avisos del servicio de red (tramas para el invitado) y despierta a la vCPU.
fn hilo_red(lectura: u64) -> u64 {
    let mut b = [0u8; 16];
    let mut ll = [0u32; 4];
    loop {
        let (n, k) = dashos::canal_leer(lectura as u32, &mut b, &mut ll);
        for &l in &ll[..k.min(4)] {
            dashos::cerrar(l);
        }
        if n < 0 {
            return 0;
        }
        COMPARTIDO.avisar();
    }
}

