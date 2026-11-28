//! guion-firme: si un proceso sigue en marcha, mirando la lista de `PROCESOS` de `sesiones`, que llega por páginas de
//! `POR_PAGINA` fichas contadas desde la que se diga.
//!
//! La lista cambia entre una página y la siguiente: si acaba un proceso que va antes, todos los de detrás se corren un
//! sitio y el primero de la página siguiente ya se leyó en la anterior... o, al revés, uno que no se ha leído pasa a la
//! página ya leída y no sale en ninguna. Así `guardian` dio por acabado el Shell de la prueba cuando no lo estaba (su
//! guion lanza una orden tras otra, y cada una acaba en medio) y miró la lista de la entrada antes de que el Shell
//! creara a Berta ("la lista de la entrada: [\"Ana\", \"Carla\"]: MAL"). Y si `sesiones` no contestaba a tiempo (la
//! máquina cargada), también lo daba por acabado.
//!
//! Aquí: las páginas se solapan en una ficha (la siguiente empieza en la última de la anterior). Si esa ficha no es la
//! primera de la página siguiente, la lista cambió por delante y se vuelve a empezar (unas pocas veces). La lista va en
//! el orden de los huecos de `sesiones`, que no cambia mientras un proceso vive: si la ficha de unión sigue en su sitio,
//! lo que hay detrás de ella está entero en las páginas siguientes. Sin respuesta, o sin una vuelta entera sin cambios,
//! no se sabe (`None`), y quien espera a que acabe sigue esperando.
//!
//! Sin `alloc` ni nada de DashOS: se prueba en el PC con `rustc --edition 2024 --test usuario/src/procesos_paginas.rs`.

/// Vueltas enteras que se intentan antes de decir que no se sabe.
pub const VUELTAS: usize = 6;
/// Páginas de una vuelta, como mucho (un `sesiones` que contestara siempre lo mismo no la acabaría nunca).
pub const PAGINAS: usize = 1024;

/// Si `marca` sigue en la lista. `pagina(desde, fichas)` pide la página que empieza en la ficha `desde` y pone en
/// `fichas` sus marcas: devuelve cuántas van (como mucho `N`), o `None` si no contestó.
pub fn sigue<const N: usize>(marca: u64, mut pagina: impl FnMut(u64, &mut [u64; N]) -> Option<usize>) -> Option<bool> {
    assert!(N >= 2, "con páginas de una ficha no hay solape");
    let mut fichas = [0u64; N];
    for _ in 0..VUELTAS {
        let mut desde = 0u64;
        let mut union: Option<u64> = None;
        for _ in 0..PAGINAS {
            let van = pagina(desde, &mut fichas)?.min(N);
            let vistas = &fichas[..van];
            if let Some(u) = union {
                if vistas.first() != Some(&u) {
                    // Cambió por delante (o acabó la ficha de unión): otra vez desde el principio.
                    break;
                }
            }
            if vistas.contains(&marca) {
                return Some(true);
            }
            if van < N {
                return Some(false);
            }
            union = Some(vistas[N - 1]);
            desde += (N - 1) as u64;
        }
    }
    None
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// La lista de `sesiones`: huecos con un proceso o vacíos; se ve en el orden de los huecos, como `PROCESOS`.
    struct Lista {
        huecos: Vec<Option<u64>>,
    }

    impl Lista {
        fn de(marcas: &[u64]) -> Self {
            Lista { huecos: marcas.iter().map(|&m| Some(m)).collect() }
        }
        fn pagina<const N: usize>(&self, desde: u64, f: &mut [u64; N]) -> usize {
            let mut n = 0;
            for m in self.huecos.iter().flatten().skip(desde as usize).take(N) {
                f[n] = *m;
                n += 1;
            }
            n
        }
        fn acaba(&mut self, m: u64) {
            for h in self.huecos.iter_mut() {
                if *h == Some(m) {
                    *h = None;
                }
            }
        }
        /// Uno nuevo, en el primer hueco libre (como `sesiones`).
        fn nace(&mut self, m: u64) {
            match self.huecos.iter_mut().find(|h| h.is_none()) {
                Some(h) => *h = Some(m),
                None => self.huecos.push(Some(m)),
            }
        }
    }

    #[test]
    fn quieta() {
        let l = Lista::de(&(1..=30).collect::<Vec<_>>());
        for m in 1..=30 {
            assert_eq!(sigue::<7>(m, |d, f| Some(l.pagina(d, f))), Some(true), "{}", m);
        }
        assert_eq!(sigue::<7>(99, |d, f| Some(l.pagina(d, f))), Some(false));
        // Justo una página, y vacía.
        let l = Lista::de(&[1, 2, 3, 4, 5, 6, 7]);
        assert_eq!(sigue::<7>(7, |d, f| Some(l.pagina(d, f))), Some(true));
        assert_eq!(sigue::<7>(8, |d, f| Some(l.pagina(d, f))), Some(false));
        let l = Lista::de(&[]);
        assert_eq!(sigue::<7>(8, |d, f| Some(l.pagina(d, f))), Some(false));
    }

    /// Lo que pasó en la prueba: entre la primera página y la segunda acaba uno de la primera; el buscado, el primero
    /// de la segunda, pasa a la primera. Con páginas sin solape (lo de antes) no salía en ninguna.
    #[test]
    fn acaba_uno_por_delante_entre_paginas() {
        let mut l = Lista::de(&(1..=20).collect::<Vec<_>>());
        let mut pedidas = 0;
        let r = sigue::<7>(8, |d, f| {
            pedidas += 1;
            let n = l.pagina(d, f);
            if pedidas == 1 {
                l.acaba(3);
            }
            Some(n)
        });
        assert_eq!(r, Some(true));
        // Y lo de antes, para ver que la prueba lo pilla: desde += van, sin solape.
        let mut l = Lista::de(&(1..=20).collect::<Vec<_>>());
        let (mut desde, mut visto, mut pedidas) = (0u64, false, 0);
        loop {
            let mut f = [0u64; 7];
            let n = l.pagina(desde, &mut f);
            pedidas += 1;
            if pedidas == 1 {
                l.acaba(3);
            }
            visto |= f[..n].contains(&8);
            if n < 7 {
                break;
            }
            desde += n as u64;
        }
        assert!(!visto, "sin solape se pierde");
    }

    /// Hostil: en cada página acaban y nacen procesos por delante y por detrás, al azar; el buscado vive todo el rato.
    /// Nunca se da por acabado (como mucho, no se sabe); y uno que no está nunca se da por vivo.
    #[test]
    fn rafagas_al_azar() {
        let mut semilla = 0x2545_f491_4f6c_dd1du64;
        let mut azar = move || {
            semilla ^= semilla << 13;
            semilla ^= semilla >> 7;
            semilla ^= semilla << 17;
            semilla
        };
        let (mut sabidos, mut no_se) = (0, 0);
        for vuelta in 0..4000 {
            let mut l = Lista::de(&(1..=(5 + azar() % 40)).collect::<Vec<_>>());
            let buscado = 1 + azar() % 5;
            let mut nuevo = 1000;
            let r = sigue::<7>(buscado, |d, f| {
                let n = l.pagina(d, f);
                for _ in 0..azar() % 3 {
                    let vivos: Vec<u64> = l.huecos.iter().flatten().copied().filter(|&m| m != buscado).collect();
                    if !vivos.is_empty() && azar() % 2 == 0 {
                        l.acaba(vivos[(azar() % vivos.len() as u64) as usize]);
                    } else {
                        nuevo += 1;
                        l.nace(nuevo);
                    }
                }
                Some(n)
            });
            assert_ne!(r, Some(false), "vuelta {}: dio por acabado al que vive", vuelta);
            if r.is_some() { sabidos += 1 } else { no_se += 1 }
            // Uno que no está: nunca vivo.
            let mut l = Lista::de(&(1..=(5 + azar() % 40)).collect::<Vec<_>>());
            let r = sigue::<7>(u64::MAX, |d, f| {
                let n = l.pagina(d, f);
                nuevo += 1;
                l.nace(nuevo);
                Some(n)
            });
            assert_ne!(r, Some(true), "vuelta {}: dio por vivo al que no está", vuelta);
        }
        assert!(sabidos > no_se, "casi siempre se sabe: {} y {}", sabidos, no_se);
    }

    #[test]
    fn sin_respuesta_no_se_sabe() {
        let l = Lista::de(&(1..=20).collect::<Vec<_>>());
        assert_eq!(sigue::<7>(19, |d, f| if d == 0 { Some(l.pagina(d, f)) } else { None }), None);
        assert_eq!(sigue::<7>(1, |_, _| None), None);
    }

    /// Una página que dice más de las que caben no se sale del búfer.
    #[test]
    fn pagina_que_miente() {
        assert_eq!(sigue::<7>(5, |_, f| { f.fill(4); Some(1000) }), None);
    }
}
