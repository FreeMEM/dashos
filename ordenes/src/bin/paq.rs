//! El servicio `paq` (S8): el único que escribe en `Packages:`. Lo lanza `inicio` con sus llaves, que busca por su
//! nombre: "archivos", el servicio de archivos (su raíz 0 es `Packages`, para leer y escribir; la 1, el disco para
//! leer); "paq", su canal, del que solo `sesiones` tiene una copia: por él le llegan las tandas de acciones de
//! administrador ya confirmadas; y "red", el servicio de red, si lo hay (para bajar de los repositorios `http://`).

#![no_std]
#![no_main]

dashos::programa!(principal);
dashos::monton!();

fn principal() -> u64 {
    let t = dashos::llaves::Tabla::leer();
    ordenes::paq::servicio(t.buscar("archivos").unwrap_or(1), t.buscar("paq").unwrap_or(2), t.buscar("red"))
}
