//! El banco de la Pi 5 (G1 de docs/GPU_NATIVA_LOOP.md, opción `banco`): la imagen arranca una vez, por tryboot, desde
//! el Linux de la Pi (`tools/banco_pi5.py`). Para que la Pi vuelva sola a su Linux:
//! - el perro guardián se arma al empezar y en cada tic se vuelve a armar, como mucho una vez por segundo: si el kernel
//!   se cuelga con las interrupciones paradas, vence a los `PERRO` s y reinicia la placa;
//! - a los `SEGUNDOS` de arrancar, o al rato de acabar el programa de prueba (`fin`), reinicia por PSCI (lo que haya
//!   escrito la prueba ya salió por el serie).
//! tryboot vale para un arranque: el siguiente es el de siempre.
//!
//! Con el escritorio, a los `FOTO` segundos saca una foto de la pantalla por el serie, reducida, en líneas "foto:". Desde el
//! PC, `tools/cubo_png.py` la vuelve a hacer imagen: así se ve lo que hay en el monitor de la Pi sin estar delante.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Lo que dura una prueba como mucho, contado desde que arranca el kernel.
pub const SEGUNDOS: u64 = 120;
/// El plazo del perro guardián, en segundos (de 1 a 15).
const PERRO: u32 = 15;

static INICIO: AtomicU64 = AtomicU64::new(0);
static ULTIMO: AtomicU64 = AtomicU64::new(0);
static ACABADO: AtomicBool = AtomicBool::new(false);
/// Los segundos desde el arranque en que se reinicia: `SEGUNDOS`, o antes si un programa de prueba acabó (`fin`).
static HASTA: AtomicU64 = AtomicU64::new(SEGUNDOS);

/// G4: un programa de prueba acaba con `codigo`. Sin el serie, el resultado se lee en lo que la Pi tarda en volver a su
/// Linux (unos 19 s de los dos arranques más lo de aquí): con 44 (todo bien), 25 s; si no, 35 y 4 más por cada paso de la
/// prueba. Un 0 no cuenta: es de otro programa que acabó. Un cuelgue lo corta el perro, a los 15 s de quedarse parado.
pub fn fin(codigo: u64) {
    if codigo == 0 {
        return;
    }
    let pasados = (crate::reloj::ahora() - INICIO.load(Ordering::Relaxed)) / crate::reloj::frecuencia().max(1);
    let mas = if codigo == 44 { 25 } else { 35 + 4 * codigo.min(12) };
    HASTA.fetch_min(pasados + mas, Ordering::Relaxed);
    crate::kprintln!("banco: la prueba acabó con {} a los {} s; reinicio en {} s", codigo, pasados, mas);
}

/// Puntos de control para cuando no hay serie: con `DASHOS_BANCO_PUNTO=n` al compilar, al llegar al punto `n` el kernel
/// reinicia en el acto (PSCI; si no, el perro a 1 s). Desde el Linux de la Pi, el tiempo fuera dice si llegó: unos 14 s menos que
/// si vence el perro de `PERRO`. Los puntos están en `kmain`; el 8 es el primer tic del reloj.
pub fn punto(n: u32) {
    let Some(p) = option_env!("DASHOS_BANCO_PUNTO") else { return };
    if p.parse::<u32>().ok() != Some(n) {
        return;
    }
    // Sin escribir ni tocar aparatos: así vale también si lo que falla es el mapa de los periféricos. Primero PSCI
    // (SYSTEM_RESET por `smc`, el BL31 del firmware de la Pi 5); si vuelve, el perro.
    crate::nucleos::reiniciar_psci();
    crate::nucleos::perro_armar(1);
    loop {
        core::hint::spin_loop();
    }
}

/// Con `DASHOS_BANCO_PUNTO=n`: en el punto `n`, traduce `va` con la MMU y lo cuenta en el tiempo antes de reiniciar:
/// unos segundos según el código (ver abajo).
#[allow(dead_code)] // herramienta para la próxima medida
pub fn traducir(n: u32, va: usize) {
    let Some(p) = option_env!("DASHOS_BANCO_PUNTO") else { return };
    if p.parse::<u32>().ok() != Some(n) {
        return;
    }
    let par = crate::nucleos::traducir(va);
    // Corto, para que el perro (15 s) no lo tape: 1 dispositivo, 3 otra memoria; si falla, 5 + el tipo (0 tamaño de
    // dirección, 1 traducción, 2 bit de acceso, 3 permiso).
    let codigo = if par & 1 != 0 { 5 + ((par >> 3) & 0xf).min(3) } else if par >> 56 == 0 { 1 } else { 3 };
    let f = crate::base::cpu::frecuencia().max(1);
    let hasta = crate::base::cpu::contador() + codigo * f;
    while crate::base::cpu::contador() < hasta {
        core::hint::spin_loop();
    }
    crate::nucleos::reiniciar_psci();
}

/// Con `DASHOS_BANCO_PUNTO=n`: en el punto `n`, cuenta en el tiempo cuál de los `valores` vale `x` (1 s el primero, 3
/// el segundo, 5 ninguno) y reinicia.
#[allow(dead_code)] // herramienta para la próxima medida
pub fn comparar(n: u32, x: u64, valores: [u64; 2]) {
    contar(n, if x == valores[0] { 1 } else if x == valores[1] { 3 } else { 5 });
}

/// Con `DASHOS_BANCO_PUNTO=n`: en el punto `n`, espera `codigo` segundos (menos de 13, que el perro no lo tape) y
/// reinicia.
#[allow(dead_code)] // herramienta para la próxima medida
pub fn contar(n: u32, codigo: u64) {
    let Some(p) = option_env!("DASHOS_BANCO_PUNTO") else { return };
    if p.parse::<u32>().ok() != Some(n) {
        return;
    }
    let f = crate::base::cpu::frecuencia().max(1);
    let hasta = crate::base::cpu::contador() + codigo * f;
    while crate::base::cpu::contador() < hasta {
        core::hint::spin_loop();
    }
    crate::nucleos::reiniciar_psci();
}

/// G3: ¿está viva la V3D (encendida y con reloj) tal como la deja el firmware? Con `DASHOS_BANCO_PUNTO=96`, lee
/// HUB_IDENT1 (0x10_0200_000C) y lo cuenta: 1 s si TVER es 7 (la 7.1 de la BCM2712), 3 si lee 0, 5 si todo unos, 7 si
/// otra cosa. Si el bloque está apagado, la lectura puede no volver: vence el perro (unos 35 s fuera).
pub fn v3d() {
    if option_env!("DASHOS_BANCO_PUNTO").and_then(|p| p.parse::<u32>().ok()) != Some(96) {
        return;
    }
    let v = crate::mmio::RegLe32::new(crate::mmu::virt(0x10_0200_000C)).leer();
    contar(96, if v & 0xf == 7 { 1 } else if v == 0 { 3 } else if v == u32::MAX { 5 } else { 7 });
}

/// Cuándo se hace la foto, en segundos desde que arranca el kernel (`DASHOS_BANCO_FOTO` al compilar).
#[cfg(feature = "escritorio")]
const FOTO: u64 = match option_env!("DASHOS_BANCO_FOTO") {
    Some(s) => match u64::from_str_radix(s, 10) {
        Ok(n) => n,
        Err(_) => panic!("DASHOS_BANCO_FOTO: los segundos, en decimal"),
    },
    None => 12,
};

/// La foto de la pantalla por el serie: 480 x 270, con 4 bits por color para que salgan tramos largos. Una fila por vez, al
/// ritmo del cable (115200: unas 11 letras por milisegundo), que el registro no se llene.
#[cfg(feature = "escritorio")]
mod foto {
    use core::fmt::Write;
    const ANCHO: usize = 480;
    const ALTO: usize = 270;
    struct Foto {
        px: [u32; ANCHO * ALTO],
        fila: usize,
        /// El tic del reloj desde el que puede salir la siguiente.
        desde: u64,
    }
    static FOTO: crate::cerrojo::Cerrojo<Foto> = crate::cerrojo::Cerrojo::new(Foto { px: [0; ANCHO * ALTO], fila: 0, desde: 0 });

    struct Cuenta(usize);
    impl Write for Cuenta {
        fn write_str(&mut self, s: &str) -> core::fmt::Result {
            self.0 += s.len();
            Ok(())
        }
    }
    struct Fila<'a>(&'a [u32]);
    impl core::fmt::Display for Fila<'_> {
        fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
            for t in self.0.chunk_by(|a, b| a == b) {
                write!(f, " {:03x}*{}", t[0], t.len())?;
            }
            Ok(())
        }
    }

    pub fn seguir(ahora: u64, frecuencia: u64) {
        let Some(mut f) = FOTO.intentar() else { return };
        let f = &mut *f;
        if f.fila > ALTO || ahora < f.desde {
            return;
        }
        if f.fila == 0 {
            if !crate::base::pantalla::foto(&mut f.px, ANCHO) {
                f.fila = ALTO + 1;
                return;
            }
            for p in f.px.iter_mut() {
                *p = (*p >> 12 & 0xf00) | (*p >> 8 & 0xf0) | (*p >> 4 & 0xf);
            }
            crate::kprintln!("foto: {} {}", ANCHO, ALTO);
        }
        let mut n = Cuenta(8);
        if f.fila == ALTO {
            crate::kprintln!("foto: fin");
        } else {
            let fila = Fila(&f.px[f.fila * ANCHO..][..ANCHO]);
            let _ = write!(n, "{}", fila);
            crate::kprintln!("foto:{}", fila);
        }
        f.fila += 1;
        f.desde = ahora + n.0 as u64 * frecuencia / 9_000;
    }
}

pub fn iniciar() {
    crate::nucleos::perro_armar(PERRO);
    let ahora = crate::reloj::ahora();
    INICIO.store(ahora, Ordering::Relaxed);
    ULTIMO.store(ahora, Ordering::Relaxed);
    crate::kprintln!("banco: perro guardián armado; reinicio a los {} s", SEGUNDOS);
    punto(1);
}

/// Desde la interrupción del reloj.
pub fn tic() {
    if crate::nucleos::numero() != 0 {
        return;
    }
    punto(8);
    let ahora = crate::reloj::ahora();
    let f = crate::reloj::frecuencia().max(1);
    if ahora.saturating_sub(INICIO.load(Ordering::Relaxed)) >= HASTA.load(Ordering::Relaxed) * f {
        if !ACABADO.swap(true, Ordering::Relaxed) {
            crate::kprintln!("banco: {} s; reinicio", HASTA.load(Ordering::Relaxed));
            crate::nucleos::apagar(true);
        }
        return;
    }
    #[cfg(feature = "escritorio")]
    if ahora.saturating_sub(INICIO.load(Ordering::Relaxed)) >= FOTO * f {
        foto::seguir(ahora, f);
    }
    if ahora.saturating_sub(ULTIMO.load(Ordering::Relaxed)) >= f {
        ULTIMO.store(ahora, Ordering::Relaxed);
        crate::nucleos::perro_armar(PERRO);
    }
}
