//! La capa de Linux de DashOS (docs/POSIX_LOOP.md): relibc se compila para Linux y hace sus llamadas al sistema por el
//! crate `sc`; el de DashOS (`posix/sc`) las manda aquí, a `llamar`, que hace lo que haría Linux con las llamadas y los
//! servicios de DashOS. Devuelve como Linux: el resultado, o el error en negativo (`-ENOENT`).
//!
//! Sala limpia: lo que hace cada llamada sale de las páginas de manual de Linux (man-pages, sección 2) y de lo que
//! relibc espera; no se lee código de Linux. Los números de las llamadas son los del crate `sc` (`posix/sc`).
//!
//! P1a: la consola (la salida estándar y la de errores van al registro del sistema), la memoria anónima, la hora, el
//! azar, el TLS y la salida. Lo que no está hecho devuelve `-ENOSYS` y lo dice una vez por el registro.

#![no_std]
#![feature(thread_local)]
#![allow(dead_code)]

extern crate alloc;

mod arranque;
mod consola;
mod drm;
mod espera;
mod ficheros;
mod hilos;
mod memfd;
mod memoria;
mod unix;
mod zocalos;

#[cfg(target_arch = "x86_64")]
#[path = "../../sc/src/platform/linux-x86_64/nr.rs"]
#[allow(dead_code)]
mod nr;

#[cfg(target_arch = "aarch64")]
#[path = "../../sc/src/platform/linux-aarch64/nr.rs"]
#[allow(dead_code)]
mod nr;

use core::sync::atomic::{AtomicU64, Ordering};

pub use arranque::__dashos_posix_arranque;

// Los errores de Linux que se usan (errno-base, man errno).
pub(crate) const ENOENT: isize = 2;
pub(crate) const EIO: isize = 5;
pub(crate) const EBADF: isize = 9;
pub(crate) const EAGAIN: isize = 11;
pub(crate) const ENOMEM: isize = 12;
pub(crate) const EFAULT: isize = 14;
pub(crate) const EINVAL: isize = 22;
pub(crate) const ENOTTY: isize = 25;
pub(crate) const ESPIPE: isize = 29;
pub(crate) const ENOSYS: isize = 38;
pub(crate) const ENODEV: isize = 19;
pub(crate) const ENXIO: isize = 6;
pub(crate) const EACCES: isize = 13;
pub(crate) const ERANGE: isize = 34;

/// El usuario y el grupo que ve el programa, hasta que `sesiones` le pase los suyos (P1c).
pub(crate) const UID: usize = 1000;
pub(crate) const GID: usize = 1000;
/// El número de proceso y de hilo, hasta P2.
pub(crate) const PID: usize = 2;

pub(crate) fn error(e: isize) -> usize {
    (-e) as usize
}

/// Una llamada al sistema de Linux, con su número (`sc::nr`) y sus seis argumentos.
pub fn llamar(n: usize, a: [usize; 6]) -> usize {
    match n {
        nr::WRITE => ficheros::write(a[0], a[1] as *const u8, a[2]),
        nr::WRITEV => ficheros::varios(a[0], a[1] as *const [usize; 2], a[2], true),
        nr::READ => ficheros::read(a[0], a[1] as *mut u8, a[2]),
        nr::READV => ficheros::varios(a[0], a[1] as *const [usize; 2], a[2], false),
        nr::PREAD64 => ficheros::pread(a[0], a[1] as *mut u8, a[2], a[3]),
        nr::PWRITE64 => ficheros::pwrite(a[0], a[1] as *const u8, a[2], a[3]),
        nr::CLOSE => ficheros::close(a[0]),
        nr::OPENAT => ficheros::openat(a[0] as i32, a[1] as *const u8, a[2], a[3]),
        nr::FSTAT => ficheros::fstat(a[0], a[1] as *mut u8),
        nr::NEWFSTATAT => ficheros::newfstatat(a[0] as i32, a[1] as *const u8, a[2] as *mut u8, a[3]),
        nr::FACCESSAT => ficheros::faccessat(a[0] as i32, a[1] as *const u8),
        nr::LSEEK => ficheros::lseek(a[0], a[1] as i64, a[2]),
        nr::GETDENTS64 => ficheros::getdents64(a[0], a[1] as *mut u8, a[2]),
        nr::IOCTL => ficheros::ioctl(a[0], a[1], a[2]),
        nr::FCNTL => ficheros::fcntl(a[0], a[1], a[2]),
        nr::DUP => ficheros::dup(a[0], 0),
        nr::DUP3 => ficheros::dup3(a[0], a[1]),
        nr::GETCWD => ficheros::getcwd(a[0] as *mut u8, a[1]),
        nr::CHDIR => ficheros::chdir(a[0] as *const u8),
        nr::FCHDIR => ficheros::fchdir(a[0]),
        nr::MKDIRAT => ficheros::mkdirat(a[0] as i32, a[1] as *const u8),
        nr::UNLINKAT => ficheros::unlinkat(a[0] as i32, a[1] as *const u8, a[2]),
        nr::RENAMEAT | nr::RENAMEAT2 => ficheros::renameat(a[0] as i32, a[1] as *const u8, a[2] as i32, a[3] as *const u8),
        nr::FTRUNCATE => ficheros::ftruncate(a[0], a[1]),
        nr::MEMFD_CREATE => ficheros::memfd_create(a[0] as *const u8, a[1]),
        nr::FSYNC | nr::FDATASYNC => ficheros::fsync(a[0]),
        nr::FLOCK => ficheros::flock(a[0], a[1]),
        nr::FCHMOD => ficheros::fchmod(a[0]),
        nr::FCHMODAT => ficheros::faccessat(a[0] as i32, a[1] as *const u8),
        nr::READLINKAT => ficheros::readlinkat(a[0] as i32, a[1] as *const u8, a[2] as *mut u8, a[3]),

        nr::PPOLL => espera::ppoll(a[0], a[1], a[2]),
        nr::EPOLL_CREATE1 => espera::epoll_create1(a[0]),
        nr::EPOLL_CTL => espera::epoll_ctl(a[0], a[1], a[2], a[3] as *const u8),
        nr::EPOLL_PWAIT => espera::epoll_pwait(a[0], a[1], a[2], a[3]),
        nr::EPOLL_PWAIT2 => espera::epoll_pwait2(a[0], a[1], a[2], a[3]),
        nr::TIMERFD_CREATE => espera::timerfd_create(a[0], a[1]),
        nr::TIMERFD_SETTIME => espera::timerfd_settime(a[0], a[1], a[2] as *const [i64; 4], a[3] as *mut [i64; 4]),
        nr::TIMERFD_GETTIME => espera::timerfd_gettime(a[0], a[1] as *mut [i64; 4]),
        nr::EVENTFD2 => espera::eventfd2(a[0], a[1]),
        #[cfg(target_arch = "x86_64")]
        nr::POLL => espera::poll(a[0], a[1], a[2]),
        #[cfg(target_arch = "x86_64")]
        nr::EPOLL_WAIT => espera::epoll_pwait(a[0], a[1], a[2], a[3]),
        #[cfg(target_arch = "x86_64")]
        nr::EPOLL_CREATE => espera::epoll_create1(0),
        #[cfg(target_arch = "x86_64")]
        nr::EVENTFD => espera::eventfd2(a[0], 0),
        nr::SOCKET => zocalos::socket(a[0], a[1], a[2]),
        nr::CONNECT => zocalos::connect(a[0], a[1] as *const u8, a[2]),
        nr::BIND => zocalos::bind(a[0], a[1] as *const u8, a[2]),
        nr::LISTEN => zocalos::listen(a[0], a[1]),
        nr::ACCEPT => zocalos::accept4(a[0], a[1] as *mut u8, a[2] as *mut u32, 0),
        nr::ACCEPT4 => zocalos::accept4(a[0], a[1] as *mut u8, a[2] as *mut u32, a[3]),
        nr::SENDTO => zocalos::sendto(a[0], a[1] as *const u8, a[2], a[3], a[4] as *const u8, a[5]),
        nr::RECVFROM => zocalos::recvfrom(a[0], a[1] as *mut u8, a[2], a[3], a[4] as *mut u8, a[5] as *mut u32),
        nr::SENDMSG => zocalos::sendmsg(a[0], a[1] as *const usize, a[2]),
        nr::RECVMSG => zocalos::recvmsg(a[0], a[1] as *mut usize, a[2]),
        nr::GETSOCKNAME => zocalos::getsockname(a[0], a[1] as *mut u8, a[2] as *mut u32),
        nr::GETPEERNAME => zocalos::getpeername(a[0], a[1] as *mut u8, a[2] as *mut u32),
        nr::SETSOCKOPT => zocalos::setsockopt(a[0], a[1], a[2], a[3] as *const u8, a[4]),
        nr::GETSOCKOPT => zocalos::getsockopt(a[0], a[1], a[2], a[3] as *mut u8, a[4] as *mut u32),
        nr::SHUTDOWN => zocalos::shutdown(a[0]),

        nr::MMAP => memoria::mmap(a[0], a[1], a[2], a[3], a[4] as isize, a[5]),
        nr::MUNMAP => memoria::munmap(a[0], a[1]),
        nr::MSYNC => memoria::msync(a[0], a[1], a[2]),
        nr::MPROTECT => memoria::mprotect(a[0], a[1], a[2]),
        nr::MREMAP => error(ENOMEM),
        nr::MADVISE => 0,
        nr::BRK => 0,

        nr::CLOCK_GETTIME => clock_gettime(a[0], a[1] as *mut [i64; 2]),
        nr::CLOCK_GETRES => clock_getres(a[1] as *mut [i64; 2]),
        nr::GETTIMEOFDAY => gettimeofday(a[0] as *mut [i64; 2]),
        nr::NANOSLEEP => nanosleep(a[0] as *const [i64; 2]),
        nr::CLOCK_NANOSLEEP => clock_nanosleep(a[0], a[1], a[2] as *const [i64; 2]),
        nr::SCHED_GETAFFINITY => sched_getaffinity(a[1], a[2] as *mut u8),
        nr::SCHED_YIELD => {
            dashos::dormir_us(1);
            0
        }

        nr::GETRANDOM => getrandom(a[0] as *mut u8, a[1]),
        nr::UNAME => uname(a[0] as *mut [u8; 65]),
        nr::GETPID => PID,
        nr::GETTID | nr::SET_TID_ADDRESS => hilos::gettid(),
        nr::GETPPID => 1,
        nr::GETUID | nr::GETEUID => UID,
        nr::GETGID | nr::GETEGID => GID,
        nr::PRLIMIT64 => prlimit(a[3] as *mut [u64; 2]),
        nr::GETRLIMIT => prlimit(a[1] as *mut [u64; 2]),
        nr::UMASK => 0o022,
        nr::SYSINFO => sysinfo(a[0] as *mut [u64; 14]),

        // Señales: se aceptan y no hacen nada hasta P5.
        nr::RT_SIGACTION | nr::RT_SIGPROCMASK | nr::SIGALTSTACK | nr::SET_ROBUST_LIST => 0,
        nr::FUTEX => hilos::futex(a[0], a[1], a[2] as u32, a[3] as *const [i64; 2]),

        #[cfg(target_arch = "x86_64")]
        nr::ARCH_PRCTL => arch_prctl(a[0], a[1]),

        // relibc acaba con `exit` tanto un hilo como el proceso: se distinguen por la pila (`hilos.rs`).
        nr::EXIT if hilos::es_hilo() => hilos::__dashos_posix_fin_hilo(a[0]),
        nr::EXIT | nr::EXIT_GROUP => salir_con(a[0]),
        _ => sin_hacer(n),
    }
}

/// Lo que no está hecho: `-ENOSYS`, y lo dice por el registro la primera vez (de las 512 primeras).
fn sin_hacer(n: usize) -> usize {
    static DICHAS: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];
    if n < 512 {
        let bit = 1u64 << (n % 64);
        if DICHAS[n / 64].fetch_or(bit, Ordering::Relaxed) & bit == 0 {
            let mut b = Texto::<64>::nuevo();
            let _ = core::fmt::write(&mut b, format_args!("posix: la llamada de Linux {} no está hecha\n", n));
            dashos::escribir(b.como_str());
        }
    }
    error(ENOSYS)
}

/// Un texto en la pila, para escribir sin montón (esta capa no pide memoria: `mmap` la usa el propio asignador).
pub(crate) struct Texto<const N: usize> {
    b: [u8; N],
    n: usize,
}

impl<const N: usize> Texto<N> {
    pub(crate) fn nuevo() -> Self {
        Texto { b: [0; N], n: 0 }
    }
    pub(crate) fn como_str(&self) -> &str {
        core::str::from_utf8(&self.b[..self.n]).unwrap_or("")
    }
}

impl<const N: usize> core::fmt::Write for Texto<N> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let cabe = (N - self.n).min(s.len());
        self.b[self.n..self.n + cabe].copy_from_slice(&s.as_bytes()[..cabe]);
        self.n += cabe;
        Ok(())
    }
}

// --- La hora ---

fn poner_ts(ts: *mut [i64; 2], ns: u64) -> usize {
    if ts.is_null() {
        return error(EFAULT);
    }
    // SAFETY: un `struct timespec` del programa.
    unsafe { *ts = [(ns / 1_000_000_000) as i64, (ns % 1_000_000_000) as i64] };
    0
}

/// La hora del calendario; si el sistema no la sabe todavía, la de desde el arranque.
pub(crate) fn hora_real() -> u64 {
    match dashos::hora_ns() {
        0 => dashos::ahora_ns(),
        h => h,
    }
}

fn clock_gettime(reloj: usize, ts: *mut [i64; 2]) -> usize {
    const CLOCK_REALTIME: usize = 0;
    const CLOCK_REALTIME_COARSE: usize = 5;
    const CLOCK_TAI: usize = 11;
    match reloj {
        CLOCK_REALTIME | CLOCK_REALTIME_COARSE | CLOCK_TAI => poner_ts(ts, hora_real()),
        0..=11 => poner_ts(ts, dashos::ahora_ns()),
        _ => error(EINVAL),
    }
}

fn clock_getres(ts: *mut [i64; 2]) -> usize {
    if ts.is_null() { 0 } else { poner_ts(ts, 1) }
}

fn gettimeofday(tv: *mut [i64; 2]) -> usize {
    if !tv.is_null() {
        let ns = hora_real();
        // SAFETY: un `struct timeval` del programa.
        unsafe { *tv = [(ns / 1_000_000_000) as i64, ((ns % 1_000_000_000) / 1000) as i64] };
    }
    0
}

fn dormir_ns(ns: u64) {
    let mut us = ns.div_ceil(1000);
    while us > 0 {
        let tramo = us.min(3_600_000_000);
        dashos::dormir_us(tramo);
        us -= tramo;
    }
}

fn nanosleep(req: *const [i64; 2]) -> usize {
    if req.is_null() {
        return error(EFAULT);
    }
    // SAFETY: un `struct timespec` del programa.
    let [s, ns] = unsafe { *req };
    if s < 0 || !(0..1_000_000_000).contains(&ns) {
        return error(EINVAL);
    }
    dormir_ns(s as u64 * 1_000_000_000 + ns as u64);
    0
}

fn clock_nanosleep(reloj: usize, banderas: usize, req: *const [i64; 2]) -> usize {
    const TIMER_ABSTIME: usize = 1;
    if req.is_null() {
        return error(EFAULT);
    }
    if banderas & TIMER_ABSTIME == 0 {
        return nanosleep(req);
    }
    // SAFETY: un `struct timespec` del programa.
    let [s, ns] = unsafe { *req };
    let hasta = s.max(0) as u64 * 1_000_000_000 + ns.max(0) as u64;
    let ahora = if reloj == 0 { hora_real() } else { dashos::ahora_ns() };
    dormir_ns(hasta.saturating_sub(ahora));
    0
}

// --- Lo demás ---

/// `sched_getaffinity`: los núcleos que hay (`medir(14)`); el hilo puede ir a cualquiera. Lo usa el std de Rust para
/// `available_parallelism`. Da los bytes escritos, como Linux.
fn sched_getaffinity(tam: usize, mascara: *mut u8) -> usize {
    if tam < 8 {
        return error(EINVAL);
    }
    let nucleos = (dashos::medir(14, 0).max(1) as u64).to_le_bytes();
    // SAFETY: un `cpu_set_t` de `tam` bytes del programa.
    let m = unsafe { core::slice::from_raw_parts_mut(mascara, tam) };
    m.fill(0);
    m[..8].copy_from_slice(&nucleos);
    8
}

fn getrandom(p: *mut u8, n: usize) -> usize {
    let mut hecho = 0;
    while hecho < n {
        let tramo = (n - hecho).min(256);
        // SAFETY: un búfer de `n` bytes del programa.
        let b = unsafe { core::slice::from_raw_parts_mut(p.add(hecho), tramo) };
        if dashos::azar(b).is_none() {
            return if hecho > 0 { hecho } else { error(EIO) };
        }
        hecho += tramo;
    }
    n
}

/// `struct utsname`: seis campos de 65 bytes (sistema, máquina en la red, versión, compilación, arquitectura y dominio).
fn uname(u: *mut [u8; 65]) -> usize {
    if u.is_null() {
        return error(EFAULT);
    }
    #[cfg(target_arch = "x86_64")]
    const MAQUINA: &str = "x86_64";
    #[cfg(target_arch = "aarch64")]
    const MAQUINA: &str = "aarch64";
    let campos = ["DashOS", "dashos", "0.1", "DashOS", MAQUINA, "(none)"];
    for (i, c) in campos.iter().enumerate() {
        let mut f = [0u8; 65];
        f[..c.len()].copy_from_slice(c.as_bytes());
        // SAFETY: un `struct utsname` del programa.
        unsafe { *u.add(i) = f };
    }
    0
}

/// `sysinfo`: el tiempo en marcha y la RAM de la máquina, total y libre (`medir(5)` y `medir(6)`, en páginas). Con esto,
/// `sysconf(_SC_PHYS_PAGES)` de relibc; Mesa reparte por ella la memoria de la GPU. Lo demás, a cero.
fn sysinfo(info: *mut [u64; 14]) -> usize {
    if info.is_null() {
        return error(EFAULT);
    }
    let paginas = |que| dashos::medir(que, 0).max(0) as u64 * 4096;
    let mut i = [0u64; 14];
    i[0] = dashos::ahora_us() / 1_000_000;
    i[4] = paginas(5);
    i[5] = paginas(6);
    i[13] = 1; // mem_unit: bytes
    // SAFETY: un `struct sysinfo` del programa: 112 bytes en las dos arquitecturas.
    unsafe { info.write_unaligned(i) };
    0
}

/// Sin topes (RLIM_INFINITY), salvo la pila, que es la del ELF.
fn prlimit(viejo: *mut [u64; 2]) -> usize {
    if !viejo.is_null() {
        // SAFETY: un `struct rlimit` del programa.
        unsafe { *viejo = [u64::MAX, u64::MAX] };
    }
    0
}

#[cfg(target_arch = "x86_64")]
fn arch_prctl(codigo: usize, valor: usize) -> usize {
    const ARCH_SET_FS: usize = 0x1002;
    const ARCH_GET_FS: usize = 0x1003;
    match codigo {
        // SAFETY: el kernel deja poner la base de FS de cada hilo (docs/referencia/kernel.md, TLS).
        ARCH_SET_FS => unsafe {
            core::arch::asm!("wrfsbase {}", in(reg) valor, options(nostack));
            0
        },
        ARCH_GET_FS => {
            if valor == 0 {
                return error(EFAULT);
            }
            let fs: usize;
            // SAFETY: como arriba; `valor` apunta a un `unsigned long` del programa.
            unsafe {
                core::arch::asm!("rdfsbase {}", out(reg) fs, options(nostack));
                *(valor as *mut usize) = fs;
            }
            0
        }
        _ => error(EINVAL),
    }
}

/// Acaba el proceso entero con `codigo` (y se lo dice al Shell, si lo lanzó uno).
pub(crate) fn salir_con(codigo: usize) -> ! {
    consola::despedirse(codigo as i32);
    // Llamada 44: acaba el proceso entero, con todos sus hilos.
    dashos::llamada(44, [codigo as u64 & 0xff, 0, 0, 0, 0]);
    dashos::salir(codigo as u64 & 0xff)
}
