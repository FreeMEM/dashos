//! El registro hacia fuera: syslog (RFC 5424) por UDP (RFC 5426), a la máquina que diga `Prefs/Network/registro` del disco
//! del sistema (decidido con el usuario el 2026-12-03). Lo manda el servicio de red con las líneas del registro común que
//! le pasa `sesiones` (hoy, las de la consola).
//!
//! `Prefs/Network/registro`: la primera línea que no esté vacía ni empiece por `#`, con una dirección IPv4 y, si se quiere,
//! `:puerto` (514 si no). Sin fichero, o con `ninguno`, no se manda nada.
//!
//! Cada línea del registro (`hora programa usuario clase texto`, `usuario/src/registro.rs`) va en un datagrama:
//!
//! ```text
//! <14>1 2026-12-03T12:16:28Z dashos compositor - consola - [compositor] pantalla de UEFI de 800x600
//! ```
//!
//! Prioridad 14 (usuario, información); la hora tal cual si es una de verdad (si es `arranque+...`, `-`); `dashos` de
//! máquina; el programa; sin número de proceso; la clase como identificador del mensaje; sin datos estructurados; y el
//! texto.
//!
//! Sin nada de DashOS: se prueba en el PC con `rustc --edition 2024 --test usuario/src/syslog.rs`.

pub const PUERTO: u16 = 514;
/// Lo más que mide un datagrama: las líneas del registro miden 384 como mucho; la cabecera, unos 80.
pub const MAX_MENSAJE: usize = 512;
/// El nombre de la máquina en cada mensaje.
pub const MAQUINA: &str = "dashos";

/// Una dirección IPv4 escrita ("10.0.2.53").
fn ipv4(t: &[u8]) -> Option<[u8; 4]> {
    let mut sal = [0u8; 4];
    let mut partes = t.split(|&b| b == b'.');
    for hueco in sal.iter_mut() {
        let p = partes.next()?;
        if p.is_empty() || p.len() > 3 || !p.iter().all(u8::is_ascii_digit) {
            return None;
        }
        let v = p.iter().fold(0u32, |x, &c| x * 10 + (c - b'0') as u32);
        *hueco = u8::try_from(v).ok()?;
    }
    partes.next().is_none().then_some(sal)
}

/// A dónde mandar, según el texto de `Prefs/Network/registro`: dirección IPv4 y puerto. `None` si no dice ninguna que valga
/// (o dice `ninguno`).
pub fn destino(texto: &[u8]) -> Option<([u8; 4], u16)> {
    let linea = texto.split(|&b| b == b'\n').map(|l| l.trim_ascii()).find(|l| !l.is_empty() && !l.starts_with(b"#"))?;
    let (dir, puerto) = match linea.iter().rposition(|&b| b == b':') {
        Some(i) => {
            let p = &linea[i + 1..];
            if p.is_empty() || p.len() > 5 || !p.iter().all(u8::is_ascii_digit) {
                return None;
            }
            let v = p.iter().fold(0u32, |x, &c| x * 10 + (c - b'0') as u32);
            (&linea[..i], u16::try_from(v).ok().filter(|&v| v != 0)?)
        }
        None => (linea, PUERTO),
    };
    Some((ipv4(dir)?, puerto))
}

/// El mensaje de syslog de una línea del registro (sin su salto). Devuelve cuánto ocupa en `sal`; 0 si la línea no
/// tiene los campos del registro.
pub fn mensaje(linea: &[u8], sal: &mut [u8; MAX_MENSAJE]) -> usize {
    mensaje_de(linea, MAQUINA.as_bytes(), sal)
}

/// S56, paso 1a: el nombre del equipo de `Prefs/Network/hostname` (lo escribe el instalador): su primera palabra, si es
/// una etiqueta de DNS (de 1 a 63 letras sin acentos, cifras o `-`, sin `-` en los bordes), en minúsculas.
pub fn equipo(t: &[u8]) -> Option<&[u8]> {
    let linea = t.split(|&c| c == b'\n').map(|l| l.trim_ascii()).find(|l| !l.is_empty() && !l.starts_with(b"#"))?;
    let p = linea.split(|c| c.is_ascii_whitespace()).next()?;
    let vale = p.len() <= 63 && p.iter().all(|&c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-') && p[0] != b'-' && p[p.len() - 1] != b'-';
    vale.then_some(p)
}

/// Como `mensaje`, con el nombre del equipo que se dé (el de `Prefs/Network/hostname`; sin él, `MAQUINA`).
pub fn mensaje_de(linea: &[u8], maquina: &[u8], sal: &mut [u8; MAX_MENSAJE]) -> usize {
    let linea = linea.strip_suffix(b"\n").unwrap_or(linea);
    let mut campos = linea.splitn(5, |&b| b == b' ');
    let (Some(hora), Some(programa), Some(_usuario), Some(clase), Some(texto)) = (campos.next(), campos.next(), campos.next(), campos.next(), campos.next()) else {
        return 0;
    };
    if [hora, programa, clase].iter().any(|c| c.is_empty()) {
        return 0;
    }
    // La hora del registro es RFC 3339 en UTC ("2026-12-03T12:16:28Z") o "arranque+12.345s" (sin hora todavía).
    let hora: &[u8] = if hora.len() == 20 && hora[4] == b'-' && hora[10] == b'T' && hora[19] == b'Z' { hora } else { b"-" };
    // Los campos de la cabecera, solo ASCII que se imprime (el registro ya los limpia; por si acaso) y con su tope.
    let campo = |c: &[u8], max: usize| -> bool { !c.is_empty() && c.len() <= max && c.iter().all(|&b| (33..=126).contains(&b)) };
    let programa: &[u8] = if campo(programa, 48) { programa } else { b"-" };
    let clase: &[u8] = if campo(clase, 32) { clase } else { b"-" };
    let mut o = 0;
    let maquina: &[u8] = if maquina.is_empty() { MAQUINA.as_bytes() } else { maquina };
    for parte in [b"<14>1 " as &[u8], hora, b" ", maquina, b" ", programa, b" - ", clase, b" - ", texto] {
        let n = parte.len().min(MAX_MENSAJE - o);
        sal[o..o + n].copy_from_slice(&parte[..n]);
        o += n;
    }
    o
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn nombre_del_equipo() {
        assert_eq!(equipo(b"dashos-k3f9\n"), Some(&b"dashos-k3f9"[..]));
        assert_eq!(equipo(b"# el de Ana\n  pc-ana  \n"), Some(&b"pc-ana"[..]));
        assert_eq!(equipo(b"PC\n"), None);
        assert_eq!(equipo(b"-pc\n"), None);
        assert_eq!(equipo(b""), None);
        let mut m = [0u8; MAX_MENSAJE];
        let n = mensaje_de(b"2026-12-03T12:16:28Z red sistema info hola", b"pc-ana", &mut m);
        assert!(m[..n].starts_with(b"<14>1 2026-12-03T12:16:28Z pc-ana red - info - hola"), "{:?}", core::str::from_utf8(&m[..n]));
    }

    #[test]
    fn destinos() {
        assert_eq!(destino(b"10.0.2.53:5514\n"), Some(([10, 0, 2, 53], 5514)));
        assert_eq!(destino(b"# a mi PC\n\n  192.168.1.10  \n"), Some(([192, 168, 1, 10], 514)));
        assert_eq!(destino(b"ninguno\n"), None);
        assert_eq!(destino(b""), None);
        assert_eq!(destino(b"10.0.2.53:0"), None);
        assert_eq!(destino(b"10.0.2.53:70000"), None);
        assert_eq!(destino(b"10.0.2.300"), None);
        assert_eq!(destino(b"servidor.local:514"), None);
    }

    fn uno(l: &str) -> String {
        let mut sal = [0u8; MAX_MENSAJE];
        let n = mensaje(l.as_bytes(), &mut sal);
        String::from_utf8(sal[..n].to_vec()).unwrap()
    }

    #[test]
    fn mensajes() {
        assert_eq!(
            uno("2026-12-03T12:16:28Z compositor sistema consola [compositor] pantalla de 800x600\n"),
            "<14>1 2026-12-03T12:16:28Z dashos compositor - consola - [compositor] pantalla de 800x600"
        );
        assert_eq!(uno("arranque+1.500s kernel sistema consola hola"), "<14>1 - dashos kernel - consola - hola");
        assert_eq!(uno("pocos campos aquí"), "");
        assert_eq!(uno(""), "");
        // Lo largo se corta en el tope.
        let largo = format!("2026-12-03T12:16:28Z p sistema consola {}", "x".repeat(1000));
        assert_eq!(uno(&largo).len(), MAX_MENSAJE);
    }
}
