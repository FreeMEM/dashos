//! El lado de DashOS del virtio-sound de la caja Linux (todo es una caja, tarea 4; S19, "La caja Linux"): el flujo
//! PCM del invitado es un flujo del servicio de sonido, como el de cualquier programa. El aparato (`caja_vmm`) guarda
//! los búferes del invitado hasta que caben en el anillo del flujo; este hilo despierta a la vCPU cuando el servicio
//! pide más (el aviso del flujo), y así el invitado avanza al ritmo al que suena. Quien lo usa da
//! `crate::avisar_invitado()`, que deja el aviso para los aparatos y patea a la vCPU.

use alloc::boxed::Box;
use caja_vmm::virtio::sonido::{self as vs, ExtremoSonido};
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use crate::sonido_cliente::{self, Flujo};

/// Donde se proyecta el anillo del flujo, y su tamaño (64 KB: unos 340 ms de 16 bits en estéreo a 48 kHz).
const VA_ANILLO: usize = 0x36_0000_0000;
const TAM_ANILLO: usize = 64 * 1024;

/// El extremo del canal por el que el servicio pide más muestras (0: sin flujo).
static AVISO: AtomicU32 = AtomicU32::new(0);
/// El aparato tiene búferes del invitado esperando a que quepan.
static ESPERANDO: AtomicBool = AtomicBool::new(false);

pub struct SonidoCaja {
    canal: u32,
    flujo: Option<Flujo>,
    /// Canales, formato y frecuencia del flujo abierto.
    como: (u8, u8, u32),
    /// El índice del próximo flujo (se van turnando: el viejo puede seguir sonando lo suyo un momento).
    siguiente: u32,
    /// Desde `abrir`: los bytes escritos, los consumidos por el servicio y la última cola vista del anillo.
    escritos: u64,
    consumidos: u64,
    cola: u32,
}

impl SonidoCaja {
    /// Con la llave del servicio de sonido. Arranca el hilo del aviso; `None` si no hay hilo.
    pub fn nuevo(canal: u32) -> Option<Self> {
        let pila: &'static mut [u8] = Box::leak(alloc::vec![0u8; 16 * 1024].into_boxed_slice());
        if dashos::hilos::crear(hilo, 0, pila, 0) < 0 {
            return None;
        }
        Some(Self { canal, flujo: None, como: (0, 0, 0), siguiente: 0, escritos: 0, consumidos: 0, cola: 0 })
    }
}

impl ExtremoSonido for SonidoCaja {
    fn abrir(&mut self, canales: u8, formato: u8, hz: u32) -> bool {
        // Con los mismos parámetros (el invitado prepara otra vez tras un fallo de ritmo, o tras parar), el mismo flujo.
        if let Some(f) = &self.flujo
            && self.como == (canales, formato, hz)
        {
            (self.escritos, self.consumidos, self.cola) = (0, 0, f.leidos());
            return true;
        }
        self.cerrar();
        let muestra = match formato {
            vs::FMT_S16 => sonido_cliente::I16,
            vs::FMT_S32 => sonido_cliente::I32,
            vs::FMT_FLOAT => sonido_cliente::F32,
            _ => return false,
        };
        let indice = self.siguiente;
        self.siguiente = (self.siguiente + 1) % 8;
        match sonido_cliente::abrir_en(self.canal, muestra, canales as u32, hz, VA_ANILLO, TAM_ANILLO, indice) {
            Some(f) => {
                self.como = (canales, formato, hz);
                AVISO.store(f.aviso(), Ordering::Release);
                (self.escritos, self.consumidos, self.cola) = (0, 0, f.leidos());
                self.flujo = Some(f);
                true
            }
            None => {
                dashos::memoria_quitar(VA_ANILLO);
                false
            }
        }
    }

    fn escribir(&mut self, datos: &[u8]) -> usize {
        // Sin flujo (no debería pasar: el aparato solo escribe tras abrir), se tira, para no parar al invitado.
        let n = self.flujo.as_mut().map_or(datos.len(), |f| f.escribir(datos));
        self.escritos += n as u64;
        n
    }

    fn consumido(&mut self) -> u64 {
        match &self.flujo {
            Some(f) => {
                let cola = f.leidos();
                self.consumidos += cola.wrapping_sub(self.cola) as u64;
                self.cola = cola;
                self.consumidos.min(self.escritos)
            }
            // Sin flujo, lo escrito se tiró: cuenta como sonado.
            None => self.escritos,
        }
    }

    fn esperando(&mut self, si: bool) {
        ESPERANDO.store(si, Ordering::Release);
    }

    fn cerrar(&mut self) {
        if let Some(f) = self.flujo.take() {
            AVISO.store(0, Ordering::Release);
            // El servicio suena lo que quede; el anillo de aquí se quita (el próximo flujo va en el mismo sitio).
            f.soltar();
        }
    }
}

/// El hilo del aviso: con búferes esperando, cada aviso del servicio y cada 20 ms patean a la vCPU (los búferes del
/// invitado vuelven cuando han sonado, y el servicio solo avisa cuando el anillo baja de la mitad).
/// Cuando el servicio suelta un flujo (su extremo se cierra), cierra el de aquí.
fn hilo(_: u64) -> u64 {
    loop {
        let a = AVISO.load(Ordering::Acquire);
        if a == 0 {
            dashos::dormir_us(100_000);
            continue;
        }
        let mut b = [0u8; 8];
        let mut ll = [0u32; 1];
        let plazo = if ESPERANDO.load(Ordering::Acquire) { 20_000 } else { 200_000 };
        let (n, k, _) = dashos::canal_leer_plazo(a, &mut b, &mut ll, plazo);
        for &l in &ll[..k.min(1)] {
            dashos::cerrar(l);
        }
        if n < 0 && n != dashos::E_PLAZO {
            let _ = AVISO.compare_exchange(a, 0, Ordering::AcqRel, Ordering::Acquire);
            dashos::cerrar(a);
            continue;
        }
        if ESPERANDO.load(Ordering::Acquire) {
            crate::avisar_invitado();
        }
    }
}
