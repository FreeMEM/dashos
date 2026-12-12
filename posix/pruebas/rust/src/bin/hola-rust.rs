// R2 (docs/RUST_STD_LOOP.md): el primer programa de Rust con std en DashOS. Argumentos, entorno, memoria, coma
// flotante, hora, hilos con Mutex y Condvar, thread_local, HashMap (con azar), un pánico atrapado (desenrollar la pila
// con libunwind) y la salida con 45. La prueba del arranque mira sus líneas.
// SPDX-License-Identifier: MPL-2.0

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn bien(b: bool) -> &'static str {
    if b { "bien" } else { "MAL" }
}

thread_local! {
    static MIO: Cell<u32> = const { Cell::new(0) };
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    println!("rust: hola desde Rust con std ({}, {} argumento)", args[0], args.len());

    let home = std::env::var("HOME");
    std::env::set_var("DASHOS_RUST", "sí");
    println!(
        "rust: entorno HOME={} y set_var {}",
        home.as_deref().unwrap_or("?"),
        bien(std::env::var("DASHOS_RUST").as_deref() == Ok("sí"))
    );

    let v = vec![0x5au8; 3 << 20];
    let suma: usize = v.iter().step_by(4096).map(|&b| b as usize).sum();
    println!("rust: Vec de 3 MB {}", bien(suma == 0x5a * ((3 << 20) / 4096)));

    let r = 2f64.sqrt();
    println!("rust: coma flotante {:.3} {}", r, bien((r - 1.414).abs() < 0.001));

    let a = Instant::now();
    std::thread::sleep(Duration::from_millis(20));
    let ms = a.elapsed().as_millis();
    println!("rust: dormir 20 ms {} ({} ms)", bien((20..200).contains(&ms)), ms);
    // La raspi4b de QEMU no tiene reloj de pared (empieza en 1970): solo que ande y no vaya hacia atrás.
    let t1 = SystemTime::now().duration_since(UNIX_EPOCH);
    let t2 = SystemTime::now().duration_since(UNIX_EPOCH);
    println!("rust: SystemTime {}", bien(matches!((t1, t2), (Ok(a), Ok(b)) if b >= a)));

    // Cuatro hilos suman con un Mutex; una Condvar los suelta a la vez; cada uno con su thread_local.
    let total = Arc::new(Mutex::new(0u64));
    let salida = Arc::new((Mutex::new(false), Condvar::new()));
    let hilos: Vec<_> = (0..4u32)
        .map(|i| {
            let total = total.clone();
            let salida = salida.clone();
            std::thread::spawn(move || {
                let (m, c) = &*salida;
                let mut listo = m.lock().unwrap();
                while !*listo {
                    listo = c.wait(listo).unwrap();
                }
                drop(listo);
                MIO.with(|x| x.set(i + 1));
                for _ in 0..20000 {
                    *total.lock().unwrap() += 1;
                }
                MIO.with(|x| x.get())
            })
        })
        .collect();
    std::thread::sleep(Duration::from_millis(10));
    *salida.0.lock().unwrap() = true;
    salida.1.notify_all();
    let propios: Vec<u32> = hilos.into_iter().map(|h| h.join().unwrap()).collect();
    let suma = *total.lock().unwrap();
    println!(
        "rust: 4 hilos suman {} con un Mutex y una Condvar {}",
        suma,
        bien(suma == 80000 && propios == [1, 2, 3, 4] && MIO.with(|x| x.get()) == 0)
    );
    let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0);
    println!("rust: available_parallelism {}", bien(n >= 1));

    let mut m = HashMap::new();
    for i in 0..1000 {
        m.insert(i, i * 2);
    }
    println!("rust: HashMap {}", bien(m.len() == 1000 && m[&500] == 1000));

    std::panic::set_hook(Box::new(|_| {}));
    let atrapado = std::panic::catch_unwind(|| {
        let x: Option<u32> = None;
        x.expect("a propósito")
    });
    println!("rust: pánico atrapado (la pila se desenrolla) {}", bien(atrapado.is_err()));

    eprintln!("rust: stderr bien");
    std::process::exit(45);
}
