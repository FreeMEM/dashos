//! lineas-a: uno de los dos que escriben a la vez líneas largas (`lineas.rs`).

#![no_std]
#![no_main]

#[path = "../lineas.rs"]
mod lineas;

dashos::programa!(principal);

fn principal() -> u64 {
    lineas::escribir("a")
}
