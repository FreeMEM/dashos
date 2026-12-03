//! La consola (C48): saca el registro del sistema por el puerto serie. Llave 1: el registro; llave 2: los registros
//! del PL011 (en ARM) o los puertos de COM1 (en x86, X6). Desde que pide el registro por primera vez, el kernel deja
//! el puerto serie y todo sale por aquí.
//!
//! Con `sesiones` (llave 3, su canal "consola", si lo tiene): lo mismo va también al registro común, al fichero
//! `Estado:Registros/consola`, para que no se pierda al apagar (lo contó el usuario, 2026-12-03). `sesiones` manda por
//! ese canal una llave (`CONSOLA_SUSCRIBIR`) y desde entonces la consola le manda por ella tandas de líneas enteras en
//! un objeto de memoria: lo de antes que aún guarde (el arranque) y lo que vaya saliendo. Una tanda cada vez: la
//! siguiente, cuando `sesiones` dice que acabó con la anterior (`CONSOLA_SIGUE`). Así la consola nunca ocupa más de un
//! sitio en la cola de `sesiones` (16 mensajes, de todos sus clientes). Lo que espera, aquí (`consola_cola`); si no
//! cabe, se pierden las líneas más viejas y se dice.

#![no_std]
#![no_main]

#[path = "../consola_cola.rs"]
mod consola_cola;

use core::sync::atomic::{AtomicU32, Ordering};
use consola_cola::Cola;

dashos::programa!(principal);

#[cfg(target_arch = "aarch64")]
mod puerto {
    const BASE: usize = 0x0090_0000;
    const DR: usize = 0x00;
    const FR: usize = 0x18;
    const FR_TXFF: u32 = 1 << 5;

    fn reg(off: usize) -> *mut u32 {
        (BASE + off) as *mut u32
    }

    pub fn abrir() -> bool {
        dashos::registros_proyectar(2, BASE) == 0
    }

    /// Con un plazo: si el puerto no avanza, el byte se pierde y la consola sigue.
    pub fn byte(b: u8) {
        for _ in 0..200_000 {
            if unsafe { core::ptr::read_volatile(reg(FR)) } & FR_TXFF == 0 {
                unsafe { core::ptr::write_volatile(reg(DR), b as u32) };
                return;
            }
        }
    }
}

/// COM1, la UART 16550 de un PC: el kernel ya la dejó a 115200 baudios. Se escribe en THR (0x3F8) cuando LSR (0x3FD)
/// dice que hay hueco (bit 5).
#[cfg(target_arch = "x86_64")]
mod puerto {
    const THR: u16 = 0x3f8;
    const LSR: u16 = 0x3fd;
    const LSR_THRE: u8 = 1 << 5;

    pub fn abrir() -> bool {
        dashos::puertos_permitir(2) == 0
    }

    pub fn byte(b: u8) {
        for _ in 0..100_000 {
            let lsr: u8;
            unsafe { core::arch::asm!("in al, dx", out("al") lsr, in("dx") LSR, options(nomem, nostack, preserves_flags)) };
            if lsr & LSR_THRE != 0 {
                break;
            }
            core::hint::spin_loop();
        }
        unsafe { core::arch::asm!("out dx, al", in("dx") THR, in("al") b, options(nomem, nostack, preserves_flags)) };
    }
}

/// El canal de la consola, que lee el hilo de la suscripción (solo si `inicio` se lo da: con `sesiones`).
const CANAL: u32 = 3;
/// La llave por la que se escribe a `sesiones` (0: aún no se suscribió). La pone el hilo de la suscripción.
static DESTINO: AtomicU32 = AtomicU32::new(0);
/// Si se puede mandar otra tanda (1) o se espera a que `sesiones` acabe con la anterior (0).
static PUEDE: AtomicU32 = AtomicU32::new(0);
/// Lo más que lleva una tanda.
const TANDA: usize = 16 * 1024;
/// Donde se llena cada tanda antes de mandarla.
const VA_TANDA: usize = 0x20_0000_0000;

/// Lo pendiente de mandar a `sesiones` (solo lo toca el hilo principal).
struct Pendiente(core::cell::UnsafeCell<Cola<{ 32 * 1024 }>>);
// SAFETY: solo lo usa el hilo principal.
unsafe impl Sync for Pendiente {}
static PENDIENTE: Pendiente = Pendiente(core::cell::UnsafeCell::new(Cola::nueva()));

struct Pila(core::cell::UnsafeCell<[u8; 8 << 10]>);
// SAFETY: solo la usa el hilo de la suscripción, que se crea una vez.
unsafe impl Sync for Pila {}
static PILA: Pila = Pila(core::cell::UnsafeCell::new([0; 8 << 10]));

/// El hilo de la suscripción: espera en el canal de la consola la llave de `sesiones` (`CONSOLA_SUSCRIBIR`) y sus
/// avisos de que acabó con una tanda (`CONSOLA_SIGUE`).
fn hilo_suscripcion(_: u64) -> u64 {
    use dashos::protocolo::sesiones::{CONSOLA_SIGUE, CONSOLA_SUSCRIBIR};
    let mut b = [0u8; 16];
    let mut ll = [0u32; 1];
    loop {
        let (n, k) = dashos::canal_leer(CANAL, &mut b, &mut ll);
        if n < 0 {
            return 0;
        }
        let orden = (n >= 4).then(|| u32::from_le_bytes(b[0..4].try_into().unwrap()));
        if k == 1 && orden == Some(CONSOLA_SUSCRIBIR) {
            let viejo = DESTINO.swap(ll[0], Ordering::AcqRel);
            if viejo != 0 {
                dashos::cerrar(viejo);
            }
            PUEDE.store(1, Ordering::Release);
            // Esta línea despierta al hilo principal, que manda lo que tenga guardado.
            dashos::println!("  [consola] lo que sale por aquí se apunta también en Estado:Registros/consola");
            continue;
        }
        if k == 0 && orden == Some(CONSOLA_SIGUE) {
            PUEDE.store(1, Ordering::Release);
            continue;
        }
        for &l in &ll[..k] {
            dashos::cerrar(l);
        }
    }
}

/// Manda a `sesiones` una tanda de lo pendiente, si puede; si no, espera a la vuelta siguiente.
fn mandar(cola: &mut Cola<{ 32 * 1024 }>, perdidas_dichas: &mut u64) {
    let destino = DESTINO.load(Ordering::Acquire);
    if destino == 0 || PUEDE.load(Ordering::Acquire) == 0 || cola.largo() == 0 {
        return;
    }
    let m = dashos::memoria_crear(TANDA);
    if (m as i32) <= 0 {
        return;
    }
    if dashos::memoria_proyectar(m, VA_TANDA, true) != 0 {
        dashos::cerrar(m);
        return;
    }
    // SAFETY: el objeto recién proyectado en VA_TANDA, de TANDA bytes, solo de este hilo.
    let sal = unsafe { core::slice::from_raw_parts_mut(VA_TANDA as *mut u8, TANDA) };
    let mut o = 0;
    let perdidas = cola.perdidas;
    if perdidas > *perdidas_dichas {
        let mut w = Escritor { b: &mut sal[..128], n: 0 };
        let _ = core::fmt::write(&mut w, format_args!("│   [consola] {} líneas no llegaron al registro: iban demasiado deprisa\n", perdidas - *perdidas_dichas));
        o = w.n;
    }
    let (n, gasta) = cola.siguiente(&mut sal[o..]).unwrap_or((0, 0));
    o += n;
    dashos::memoria_quitar(VA_TANDA);
    if o == 0 {
        dashos::cerrar(m);
        return;
    }
    let solo_leer = dashos::llave_duplicar(m, dashos::LEER | dashos::TRANSFERIR, 0);
    dashos::cerrar(m);
    if solo_leer <= 0 {
        return;
    }
    PUEDE.store(0, Ordering::Release);
    let r = dashos::canal_escribir(destino, &(o as u32).to_le_bytes(), &[solo_leer as u32]);
    if r == 0 {
        cola.quitar(gasta);
        *perdidas_dichas = perdidas;
        return;
    }
    dashos::cerrar(solo_leer as u32);
    if r == dashos::E_CERRADO {
        // `sesiones` ya no está (se relanzará y mandará otra llave).
        let _ = DESTINO.compare_exchange(destino, 0, Ordering::AcqRel, Ordering::Relaxed);
        dashos::cerrar(destino);
    } else {
        // Su cola, llena: otra vez a la vuelta siguiente.
        PUEDE.store(1, Ordering::Release);
    }
}

struct Escritor<'a> {
    b: &'a mut [u8],
    n: usize,
}

impl core::fmt::Write for Escritor<'_> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let k = s.len().min(self.b.len() - self.n);
        self.b[self.n..self.n + k].copy_from_slice(&s.as_bytes()[..k]);
        self.n += k;
        Ok(())
    }
}

fn principal() -> u64 {
    if !puerto::abrir() {
        return 1;
    }
    // SAFETY: la pila es solo del hilo de la suscripción desde aquí; se crea una vez.
    let pila = unsafe { &mut *PILA.0.get() };
    let _ = dashos::hilos::crear(hilo_suscripcion, 0, pila, 0);
    // SAFETY: solo el hilo principal usa la cola.
    let cola = unsafe { &mut *PENDIENTE.0.get() };
    let mut perdidas_dichas = 0;
    let mut buf = [0u8; 512];
    loop {
        let n = dashos::llamada(23, [1, buf.as_mut_ptr() as u64, buf.len() as u64, 0, 0]).0 as i64;
        if n < 0 {
            return 2;
        }
        for &b in &buf[..n as usize] {
            if b == b'\n' {
                puerto::byte(b'\r');
            }
            puerto::byte(b);
        }
        cola.poner(&buf[..n as usize]);
        mandar(cola, &mut perdidas_dichas);
    }
}
