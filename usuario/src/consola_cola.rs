//! Lo que la consola tiene pendiente de mandar a `sesiones` para el registro común (`Estado:Registros/consola`): un
//! anillo de bytes, por líneas enteras, que sale por tandas. Lo de antes de que `sesiones` se suscriba (el arranque) espera aquí; si no
//! cabe, se pierden las líneas más viejas, y se cuentan.
//!
//! Sin nada del sistema: se prueba en el PC con `rustc --edition 2024 --test usuario/src/consola_cola.rs`.

/// Lo más que mide una línea en el registro (las más largas se recortan): `registro::MAX_TEXTO`, más o menos.
pub const MAX_LINEA: usize = 256;

pub struct Cola<const N: usize> {
    datos: [u8; N],
    /// Posiciones absolutas: lo pendiente es `inicio..fin` (módulo N).
    inicio: u64,
    fin: u64,
    /// Líneas que se tiraron por no caber.
    pub perdidas: u64,
}

impl<const N: usize> Default for Cola<N> {
    fn default() -> Self {
        Cola { datos: [0; N], inicio: 0, fin: 0, perdidas: 0 }
    }
}

impl<const N: usize> Cola<N> {
    pub const fn nueva() -> Self {
        Cola { datos: [0; N], inicio: 0, fin: 0, perdidas: 0 }
    }

    fn en(&self, p: u64) -> u8 {
        self.datos[(p % N as u64) as usize]
    }

    pub fn largo(&self) -> usize {
        (self.fin - self.inicio) as usize
    }

    /// Añade bytes. Si no caben, se tiran líneas enteras del principio (y si lo nuevo solo ya no cabe, se queda lo
    /// último que quepa).
    pub fn poner(&mut self, b: &[u8]) {
        let b = if b.len() > N { &b[b.len() - N..] } else { b };
        while self.largo() + b.len() > N {
            // La primera línea entera fuera (o todo, si no hay ninguna entera).
            let mut p = self.inicio;
            while p < self.fin && self.en(p) != b'\n' {
                p += 1;
            }
            self.inicio = if p < self.fin { p + 1 } else { self.fin };
            self.perdidas += 1;
        }
        for &c in b {
            let i = (self.fin % N as u64) as usize;
            self.datos[i] = c;
            self.fin += 1;
        }
    }

    /// Lo siguiente para mandar: líneas enteras, juntas hasta lo que quepa en `sal`. Una línea de más de `MAX_LINEA`
    /// se recorta (con su salto al final). Devuelve (bytes en `sal`, bytes que gasta de la cola), o `None` si no hay
    /// ninguna línea entera. No quita nada: eso, `quitar`, cuando ya se mandó.
    pub fn siguiente(&self, sal: &mut [u8]) -> Option<(usize, usize)> {
        let mut o = 0;
        let mut p = self.inicio;
        loop {
            // Cuánto mide la línea que empieza en `p`, con su salto.
            let mut q = p;
            while q < self.fin && self.en(q) != b'\n' {
                q += 1;
            }
            if q == self.fin {
                break;
            }
            let largo = (q + 1 - p) as usize;
            let pone = largo.min(MAX_LINEA);
            if o + pone > sal.len() {
                break;
            }
            for k in 0..pone - 1 {
                sal[o + k] = self.en(p + k as u64);
            }
            sal[o + pone - 1] = b'\n';
            o += pone;
            p = q + 1;
        }
        (o > 0).then_some((o, (p - self.inicio) as usize))
    }

    /// Quita `n` bytes del principio (los de un mensaje ya mandado).
    pub fn quitar(&mut self, n: usize) {
        self.inicio = (self.inicio + n as u64).min(self.fin);
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn todo<const N: usize>(c: &mut Cola<N>) -> Vec<Vec<u8>> {
        let mut v = Vec::new();
        let mut sal = [0u8; 256];
        while let Some((n, gasta)) = c.siguiente(&mut sal) {
            v.push(sal[..n].to_vec());
            c.quitar(gasta);
        }
        v
    }

    #[test]
    fn junta_lineas_enteras() {
        let mut c = Cola::<1024>::nueva();
        c.poner(b"una\ndos\ntre");
        assert_eq!(todo(&mut c), vec![b"una\ndos\n".to_vec()]);
        // La que estaba a medias sale cuando llega su salto.
        c.poner(b"s\n");
        assert_eq!(todo(&mut c), vec![b"tres\n".to_vec()]);
        assert_eq!(c.largo(), 0);
    }

    #[test]
    fn parte_en_mensajes() {
        let mut c = Cola::<4096>::nueva();
        let linea = [b'x'; 99];
        for _ in 0..5 {
            c.poner(&linea);
            c.poner(b"\n");
        }
        let v = todo(&mut c);
        assert_eq!(v.iter().map(|m| m.len()).collect::<Vec<_>>(), vec![200, 200, 100]);
    }

    #[test]
    fn recorta_la_larga() {
        let mut c = Cola::<4096>::nueva();
        c.poner(&[b'y'; 600]);
        c.poner(b"\ncorta\n");
        let v = todo(&mut c);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].len(), MAX_LINEA);
        assert_eq!(*v[0].last().unwrap(), b'\n');
        assert_eq!(v[1], b"corta\n".to_vec());
    }

    #[test]
    fn tanda_grande() {
        let mut c = Cola::<8192>::nueva();
        for i in 0..100 {
            c.poner(format!("línea {i}\n").as_bytes());
        }
        let mut sal = [0u8; 4096];
        let (n, gasta) = c.siguiente(&mut sal).unwrap();
        assert_eq!(n, gasta);
        assert!(sal[..n].starts_with("línea 0\n".as_bytes()) && sal[..n].ends_with("línea 99\n".as_bytes()));
        // Sin quitar, lo mismo otra vez; con quitar, nada.
        assert_eq!(c.siguiente(&mut sal), Some((n, gasta)));
        c.quitar(gasta);
        assert_eq!(c.siguiente(&mut sal), None);
    }

    #[test]
    fn llena_tira_las_viejas() {
        let mut c = Cola::<16>::nueva();
        c.poner(b"aaaa\nbbbb\ncccc\n");
        c.poner(b"dddd\n");
        assert_eq!(c.perdidas, 1);
        assert_eq!(todo(&mut c), vec![b"bbbb\ncccc\ndddd\n".to_vec()]);
        // Más que todo el anillo de una vez: se queda lo último.
        c.poner(&[b'z'; 40]);
        assert_eq!(c.largo(), 16);
    }
}
