//! `Version`: la versión del sistema y del Shell.

use crate::{di, trf, Orden};

pub fn principal(o: &mut Orden) -> u64 {
    let _ = o.repartir(shell::ordenes::VERSION);
    di!(o, "{}\n", trf(291, "DashOS {}, native Shell 1", &[&env!("CARGO_PKG_VERSION")]));
    o.fin(shell::RC_BIEN)
}
