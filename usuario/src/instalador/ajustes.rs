//! S56, paso 1a (lo pidió el usuario, 2026-12-09; `docs/diseño/S56-instalador-segunda-parte.md`): lo que se pregunta una
//! vez al instalar (idioma, teclado, zona horaria, la primera cuenta y el nombre del equipo), cómo se comprueba y qué se
//! escribe con ello en el disco nuevo. Lo usan la ventana "Instalar DashOS" (que lo pregunta), el servicio `instalador`
//! (que lo escribe) y, mañana, la Bienvenida de la imagen de tarjeta (paso b): por eso no sabe de ventanas ni de discos.
//!
//! La contraseña no va en `Ajustes`: viaja aparte, solo hasta el servicio, y nunca se escribe. En el disco solo queda el
//! volumen cifrado de la cuenta (su `Home:`), que abre ella (S6b: no hay fichero de contraseñas).
//!
//! De la ventana al servicio, `texto` y `leer`: una línea por ajuste (`idioma español`), y la contraseña en hexadecimal en
//! la línea `clave` (así no la parte ninguna letra rara). Solo `alloc`: se prueba en el PC (`pruebas.rs`).

use super::cuentas as cu;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// El idioma de serie (S53): el del código, sin catálogo.
pub const IDIOMA_DE_SERIE: &str = "english";

/// Las distribuciones de teclado que hay (las de `kit::teclado` y los mapas de xkb del compositor): su nombre de xkb y
/// cómo se llama en su idioma.
pub const TECLADOS: &[(&str, &str)] = &[("es", "Español"), ("us", "English (US)"), ("gb", "English (UK)"), ("de", "Deutsch"), ("fr", "Français")];

/// La línea para probar el teclado: lleva lo que cambia de un mapa a otro (ñ, ç, acentos, @, €, z/y, a/q).
pub const PRUEBA_TECLADO: &str = "ñ ç á ü @ € z y a q";

/// Lo más que mide el nombre del equipo (una etiqueta de DNS, RFC 1123).
pub const MAX_EQUIPO: usize = 63;

/// Lo elegido. Los nombres, como se guardan: el idioma como el nombre de su catálogo (`english`, `español`), el teclado
/// como el de xkb (`es`) y la zona como la de la IANA (`Europe/Madrid`).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Ajustes {
    pub idioma: String,
    pub teclado: String,
    pub zona: String,
    /// El nombre completo de la persona ("Ana García"; puede ir vacío).
    pub completo: String,
    /// El nombre de usuario ("ana"): el de la cuenta y el de su volumen.
    pub usuario: String,
    pub equipo: String,
}

/// Por qué no vale lo pedido.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mal {
    /// El nombre de usuario está vacío.
    UsuarioVacio,
    /// El de usuario o el completo no valen, o ya hay una cuenta así (lo dice `cuentas`).
    Cuenta(cu::Fallo),
    /// La contraseña es corta (`cuentas::MIN_CLAVE`).
    ClaveCorta,
    /// Las dos contraseñas no son iguales.
    ClavesDistintas,
    /// El nombre del equipo no vale (`equipo_valido`).
    Equipo,
    /// Un teclado o una zona que no hay, o un idioma con letras que no valen.
    Teclado,
    Zona,
    Idioma,
}

/// El nombre que se enseña de un idioma: el suyo, con mayúscula ("English", "Español").
pub fn nombre_idioma(idioma: &str) -> String {
    let mut c = idioma.chars();
    match c.next() {
        Some(p) => p.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// La lista de idiomas: el de serie primero y luego los que tienen catálogos en la imagen (los cajones de
/// `LOCALE:Catalogs`), sin repetir y en orden.
pub fn idiomas(con_catalogo: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = con_catalogo.iter().filter(|i| idioma_valido(i) && !i.eq_ignore_ascii_case(IDIOMA_DE_SERIE)).map(|i| String::from(*i)).collect();
    v.sort();
    v.dedup();
    v.insert(0, String::from(IDIOMA_DE_SERIE));
    v
}

/// Un nombre de idioma que se puede escribir en `Sys/locale`: letras (con acentos) y nada más, hasta 32 bytes.
pub fn idioma_valido(i: &str) -> bool {
    !i.is_empty() && i.len() <= 32 && i.chars().all(|c| c.is_alphabetic())
}

/// El teclado que se propone para un idioma.
pub fn teclado_por_idioma(idioma: &str) -> &'static str {
    match idioma {
        "español" | "català" | "galego" | "euskara" => "es",
        "deutsch" => "de",
        "français" => "fr",
        _ => "us",
    }
}

/// La zona que se propone para un idioma (sin red no se sabe dónde está el equipo: S56).
pub fn zona_por_idioma(idioma: &str) -> &'static str {
    match idioma {
        "español" | "català" | "galego" | "euskara" => "Europe/Madrid",
        "english" => "Europe/London",
        "deutsch" => "Europe/Berlin",
        "français" => "Europe/Paris",
        "italiano" => "Europe/Rome",
        "português" => "Europe/Lisbon",
        _ => "UTC",
    }
}

/// El país (`LOCALE:Countries/<país>.country`) que va con un idioma, si hay uno claro. S53 dejó España de serie: con el
/// inglés, el Reino Unido (la zona que se propone es la de Londres).
pub fn pais_por_idioma(idioma: &str) -> Option<&'static str> {
    match idioma {
        "español" => Some("españa"),
        "english" => Some("great_britain"),
        _ => None,
    }
}

/// Las zonas de `zonas` que llevan `filtro` (sin distinguir mayúsculas, y con `_` como espacio), en su orden. Un filtro
/// vacío las da todas.
pub fn buscar_zonas<'a>(zonas: &[&'a str], filtro: &str) -> Vec<&'a str> {
    let f: String = filtro.trim().to_lowercase().replace(' ', "_");
    zonas.iter().copied().filter(|z| f.is_empty() || z.to_lowercase().contains(&f)).collect()
}

/// El nombre de una zona para leerlo: "Europe/Madrid" como "Madrid (Europe)", "UTC" tal cual.
pub fn nombre_zona(z: &str) -> String {
    match z.rsplit_once('/') {
        Some((region, ciudad)) => format!("{} ({})", ciudad.replace('_', " "), region.replace('_', " ")),
        None => String::from(z),
    }
}

/// Si `nombre` vale como nombre del equipo: de 1 a 63 letras sin acentos, cifras o `-`, sin `-` al principio ni al final
/// (una etiqueta de DNS, RFC 1123). Se guarda en minúsculas (`equipo_normal`).
pub fn equipo_valido(nombre: &str) -> bool {
    let b = nombre.as_bytes();
    !b.is_empty() && b.len() <= MAX_EQUIPO && b.iter().all(|&c| c.is_ascii_alphanumeric() || c == b'-') && b[0] != b'-' && b[b.len() - 1] != b'-'
}

/// El nombre del equipo como se guarda: sin espacios alrededor y en minúsculas.
pub fn equipo_normal(nombre: &str) -> String {
    nombre.trim().to_ascii_lowercase()
}

/// El nombre que se propone: "dashos-" y cuatro letras o cifras del azar (sin las que se confunden: 0/o, 1/l/i).
pub fn equipo_propuesto(azar: u64) -> String {
    const LETRAS: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let mut s = String::from("dashos-");
    let mut x = azar;
    for _ in 0..4 {
        s.push(LETRAS[(x % LETRAS.len() as u64) as usize] as char);
        x /= LETRAS.len() as u64;
    }
    s
}

/// El nombre de usuario que se propone del nombre completo: la primera palabra, en minúsculas y sin acentos ni lo que
/// no vale ("Ana García" da "ana"). Vacío si no sale nada que valga.
pub fn usuario_propuesto(completo: &str) -> String {
    let palabra = completo.split_whitespace().next().unwrap_or("");
    let mut s = String::new();
    for c in palabra.chars() {
        let c = match c {
            'á' | 'à' | 'â' | 'ä' | 'Á' | 'À' | 'Â' | 'Ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'Ó' | 'Ò' | 'Ô' | 'Ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'u',
            'ñ' | 'Ñ' => 'n',
            'ç' | 'Ç' => 'c',
            c => c.to_ascii_lowercase(),
        };
        if (c.is_ascii_alphanumeric() || c == '-' || c == '_') && s.len() < cu::MAX_NOMBRE && (!s.is_empty() || c.is_ascii_alphabetic()) {
            s.push(c);
        }
    }
    if cu::nombre_valido(s.as_bytes()) { s } else { String::new() }
}

/// Mira la cuenta que se va a crear contra las que ya hay (`ya`, vacía al instalar: el disco nuevo no lleva otras).
pub fn comprobar_cuenta(ya: &cu::Cuentas, usuario: &str, completo: &str) -> Result<(), Mal> {
    if usuario.trim().is_empty() {
        return Err(Mal::UsuarioVacio);
    }
    ya.puede_crear(usuario.as_bytes(), 0, completo.as_bytes()).map(|_| ()).map_err(Mal::Cuenta)
}

/// Mira la contraseña: larga como pide `cuentas` y escrita igual las dos veces.
pub fn comprobar_claves(una: &[u8], otra: &[u8]) -> Result<(), Mal> {
    if una.len() < cu::MIN_CLAVE {
        return Err(Mal::ClaveCorta);
    }
    if una != otra {
        return Err(Mal::ClavesDistintas);
    }
    Ok(())
}

impl Ajustes {
    /// Lo de serie para un idioma: su teclado y su zona, sin cuenta, con el nombre del equipo que se propone.
    pub fn para(idioma: &str, azar: u64) -> Ajustes {
        Ajustes {
            idioma: String::from(idioma),
            teclado: String::from(teclado_por_idioma(idioma)),
            zona: String::from(zona_por_idioma(idioma)),
            completo: String::new(),
            usuario: String::new(),
            equipo: equipo_propuesto(azar),
        }
    }

    /// Todo lo que hace falta para escribirlo: idioma, teclado de los que hay, zona de `zonas`, la cuenta y el equipo.
    pub fn comprobar(&self, zonas: &[&str]) -> Result<(), Mal> {
        if !idioma_valido(&self.idioma) {
            return Err(Mal::Idioma);
        }
        if !TECLADOS.iter().any(|t| t.0 == self.teclado) {
            return Err(Mal::Teclado);
        }
        if !zonas.contains(&self.zona.as_str()) {
            return Err(Mal::Zona);
        }
        comprobar_cuenta(&cu::Cuentas::vacia(), &self.usuario, &self.completo)?;
        if !equipo_valido(&self.equipo) {
            return Err(Mal::Equipo);
        }
        Ok(())
    }

    /// En texto, para mandarlo al servicio, con la contraseña (en hexadecimal) si se da.
    pub fn texto(&self, clave: Option<&[u8]>) -> String {
        let mut s = format!(
            "idioma {}\nteclado {}\nzona {}\nusuario {}\nequipo {}\ncompleto {}\n",
            self.idioma, self.teclado, self.zona, self.usuario, self.equipo, self.completo
        );
        if let Some(c) = clave {
            s.push_str("clave ");
            for b in c {
                s.push_str(&format!("{:02x}", b));
            }
            s.push('\n');
        }
        s
    }

    /// Lo de `texto`: los ajustes y la contraseña (vacía si no venía). `None` si falta algo o sobra una línea.
    pub fn leer(t: &str) -> Option<(Ajustes, Vec<u8>)> {
        let mut a = Ajustes::default();
        let mut clave = Vec::new();
        let mut vistos = 0u8;
        for l in t.lines().filter(|l| !l.is_empty()) {
            let (k, v) = l.split_once(' ').unwrap_or((l, ""));
            let (bit, sitio) = match k {
                "idioma" => (1, &mut a.idioma),
                "teclado" => (2, &mut a.teclado),
                "zona" => (4, &mut a.zona),
                "usuario" => (8, &mut a.usuario),
                "equipo" => (16, &mut a.equipo),
                "completo" => (32, &mut a.completo),
                "clave" => {
                    if v.len() % 2 != 0 || vistos & 64 != 0 {
                        return None;
                    }
                    for i in (0..v.len()).step_by(2) {
                        clave.push(u8::from_str_radix(v.get(i..i + 2)?, 16).ok()?);
                    }
                    vistos |= 64;
                    continue;
                }
                _ => return None,
            };
            if vistos & bit != 0 {
                return None;
            }
            vistos |= bit;
            *sitio = String::from(v);
        }
        (vistos & 63 == 63).then_some((a, clave))
    }

    /// El `Sys/locale` de este idioma (el formato de `Setting language`: `idioma::texto`).
    pub fn locale(&self) -> String {
        let mut s = String::from("# Language and country (written by the installer; Setting language, Setting country).\n");
        s.push_str(&format!("languages = {}\n", self.idioma));
        if let Some(p) = pais_por_idioma(&self.idioma) {
            s.push_str(&format!("country = {}\n", p));
        }
        s
    }

    /// Los ficheros del sistema que se escriben en el disco nuevo (camino desde la raíz de su DashFS, que es `SYS:`, y su
    /// contenido). Las cuentas van aparte (`cuentas`): las escribe el servicio con el volumen ya hecho.
    pub fn ficheros_sistema(&self) -> Vec<(&'static str, Vec<u8>)> {
        alloc::vec![
            // La zona de la máquina (la leen la barra y las fechas): `Setting zone` escribe lo mismo.
            ("Prefs/timezone", format!("{}\n", self.zona).into_bytes()),
            // El idioma del sistema: `ENVARC:` de fábrica, que `sesiones` copia a `ENV:` al entrar quien no tenga el suyo, y
            // lo que leen las ventanas de antes de entrar.
            (CAMINO_LOCALE, self.locale().into_bytes()),
            // El teclado: lo lee `sesiones` al arrancar y se lo dice al compositor (y de ahí a las cajas).
            (CAMINO_TECLADO, format!("{}\n", self.teclado).into_bytes()),
            // El nombre del equipo: lo leen la red y el registro hacia fuera (syslog).
            (CAMINO_EQUIPO, format!("{}\n", self.equipo).into_bytes()),
        ]
    }

    /// Los de la cuenta, dentro de su volumen (su `Home:`): su idioma, en su capa de `ENVARC:`.
    pub fn ficheros_cuenta(&self) -> Vec<(&'static str, Vec<u8>)> {
        alloc::vec![(CAMINO_LOCALE, self.locale().into_bytes())]
    }

    /// Las cuentas del disco nuevo: solo la de la persona, administradora (S6b). Los dos ficheros (`usuarios` y
    /// `grupos`) y su número.
    pub fn cuentas(&self) -> Result<(Vec<u8>, Vec<u8>, u32), Mal> {
        let mut c = cu::Cuentas::vacia();
        let uid = c.crear(self.usuario.as_bytes(), 0, self.completo.as_bytes()).map_err(Mal::Cuenta)?;
        c.meter(self.usuario.as_bytes(), cu::ADMIN.as_bytes()).map_err(Mal::Cuenta)?;
        let mut u = alloc::vec![0u8; cu::MAX_FICHERO];
        let mut g = alloc::vec![0u8; cu::MAX_FICHERO];
        let nu = c.escribir_usuarios(&mut u).ok_or(Mal::Cuenta(cu::Fallo::Lleno))?;
        let ng = c.escribir_grupos(&mut g).ok_or(Mal::Cuenta(cu::Fallo::Lleno))?;
        u.truncate(nu);
        g.truncate(ng);
        Ok((u, g, uid))
    }
}

/// Dónde va cada cosa, desde la raíz del DashFS (o del volumen de la cuenta, `CAMINO_LOCALE`).
pub const CAMINO_LOCALE: &str = "Prefs/Env-Archive/Sys/locale";
pub const CAMINO_TECLADO: &str = "Prefs/Env-Archive/Sys/teclado";
pub const CAMINO_EQUIPO: &str = "Prefs/Network/hostname";
pub const CAMINO_ZONA: &str = "Prefs/timezone";

/// Los volúmenes de las cuentas que hay en un `usuarios` (las de la imagen: Ana y Carla). El disco instalado no las
/// lleva: el servicio borra estos volúmenes y escribe las cuentas nuevas encima.
pub fn volumenes_de(usuarios: &[u8]) -> Vec<String> {
    let (c, _, _) = cu::Cuentas::leer(usuarios, b"");
    let mut v: Vec<String> = c.todas().map(|x| String::from(x.volumen.as_str())).collect();
    v.sort();
    v.dedup();
    v
}

/// El idioma de un `Sys/locale` (el primero de `languages`), o el de serie.
pub fn idioma_de_locale(t: &[u8]) -> String {
    let t = core::str::from_utf8(t).unwrap_or("");
    for l in t.lines() {
        if let Some((k, v)) = l.split_once('=') {
            if k.trim() == "languages" {
                if let Some(p) = v.split(',').map(|x| x.trim()).find(|x| !x.is_empty()) {
                    return String::from(p);
                }
            }
        }
    }
    String::from(IDIOMA_DE_SERIE)
}

/// El teclado de un `Sys/teclado` (su primera palabra), si es uno de los que hay.
pub fn teclado_de(t: &[u8]) -> Option<&'static str> {
    let p = core::str::from_utf8(t).ok()?.split_whitespace().next()?;
    TECLADOS.iter().map(|t| t.0).find(|t| *t == p)
}
