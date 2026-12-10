//! S56, paso 1a (lo pidió el usuario, 2026-12-09): los pasos del primer arranque, dibujados y con su teclado, para
//! quien los pregunte: el idioma y el teclado (la primera pantalla del pendrive en vivo, en `guardian`), la zona horaria
//! y la cuenta con el nombre del equipo (la ventana "Instalar DashOS"), y mañana la Bienvenida de la imagen de tarjeta
//! (paso b), con los mismos pasos. Cada uno dibuja lo suyo dentro del rectángulo que le dan y dice dónde está lo que se
//! puede tocar; el título, los botones y el ir y venir son de quien lo enseña.
//!
//! Lo que deciden (qué se propone, qué vale) es de `instalador::ajustes`, sin nada de dibujo. Los textos van por el
//! catálogo del kit (`kit::textos::tr`, como `permisos_kit.rs`): así valen en cualquier programa que lo incluya.
//!
//! Se incluye con `#[path]`, como `ventana_cliente.rs`; quien lo incluye da `ajustes` (y con él, `cuentas`) en su raíz.

use crate::ajustes::{self, Mal};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use kit::lienzo::{Color, Lienzo, Rect};
use kit::tema::Tema;
use kit::teclado::Tecla;
use kit::textos::tr;
use kit::texto::Fuente;

/// Lo que dice `sesiones` del idioma del sistema: (en vivo, ya elegido, idioma, teclado, idiomas con catálogo).
pub fn idioma_sistema(sesiones: u32) -> Option<(bool, bool, String, String, Vec<String>)> {
    use dashos::protocolo::sesiones::{IDIOMA_SISTEMA, MAX_IDIOMA_SISTEMA};
    let (lectura, suyo) = dashos::canal_crear();
    let mut r = [0u8; 16 + MAX_IDIOMA_SISTEMA];
    let n = if dashos::canal_escribir(sesiones, &IDIOMA_SISTEMA.to_le_bytes(), &[suyo]) == 0 { dashos::canal_leer_plazo(lectura, &mut r, &mut [], 3_000_000).0 } else { -1 };
    dashos::cerrar(lectura);
    if n < 16 || r[0..4] != [0; 4] {
        return None;
    }
    let palabra = |i: usize| u32::from_le_bytes(r[i..i + 4].try_into().unwrap());
    let largo = (palabra(12) as usize).min(n as usize - 16);
    let t = core::str::from_utf8(&r[16..16 + largo]).ok()?;
    let (mut idioma, mut teclado, mut idiomas) = (String::from(ajustes::IDIOMA_DE_SERIE), String::from("es"), Vec::new());
    for l in t.lines() {
        match l.split_once(' ') {
            Some(("idioma", v)) => idioma = String::from(v),
            Some(("teclado", v)) => teclado = String::from(v),
            Some(("idiomas", v)) => idiomas = v.split(',').filter(|x| !x.is_empty()).map(String::from).collect(),
            _ => {}
        }
    }
    Some((palabra(4) == 1, palabra(8) == 1, idioma, teclado, idiomas))
}

/// Las dos letras con que se dibuja: la normal y la de los títulos.
pub struct Letras<'a> {
    pub regular: &'a mut Fuente,
    pub medium: &'a mut Fuente,
}

/// Lo que se puede tocar en un paso.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Toque {
    /// Un campo de texto (por su número en el paso).
    Campo(usize),
    /// Una fila de la lista de idiomas, de teclados o de zonas (por su número en la lista entera).
    Idioma(usize),
    Teclado(usize),
    Zona(usize),
}

impl Toque {
    pub fn nombre(self) -> String {
        match self {
            Toque::Campo(k) => format!("campo {}", k),
            Toque::Idioma(k) => format!("idioma {}", k),
            Toque::Teclado(k) => format!("teclado {}", k),
            Toque::Zona(k) => format!("zona {}", k),
        }
    }
}

const ALTO_FILA: i32 = 36;
const ALTO_CAMPO: i32 = 56;
const GRIS: Color = 0xff79_747e;

/// Un campo de texto de una línea: lo escrito y, si es una contraseña, puntos en vez de letras.
#[derive(Clone, Debug, Default)]
pub struct Campo {
    pub texto: String,
    pub oculto: bool,
    /// Lo más que se deja escribir, en letras.
    pub max: usize,
}

impl Campo {
    pub fn nuevo(texto: &str, max: usize) -> Campo {
        Campo { texto: String::from(texto), oculto: false, max }
    }

    pub fn clave(max: usize) -> Campo {
        Campo { texto: String::new(), oculto: true, max }
    }

    /// Una tecla: una letra se añade (si cabe y no es de control), Retroceso borra la última. Si cambió algo.
    pub fn tecla(&mut self, t: Tecla) -> bool {
        match t {
            Tecla::Letra(c) if !c.is_control() && self.texto.chars().count() < self.max => {
                self.texto.push(c);
                true
            }
            Tecla::Retroceso => self.texto.pop().is_some(),
            _ => false,
        }
    }

    /// Lo escrito, fuera de la memoria (las contraseñas, al acabar).
    pub fn borrar(&mut self) {
        // SEGURIDAD: se escriben ceros sobre los bytes y la cadena se deja vacía (ceros es UTF-8 válido).
        unsafe { self.texto.as_bytes_mut() }.fill(0);
        self.texto.clear();
    }

    /// El campo con su etiqueta encima del texto (Material 3, con contorno): con el foco, el contorno del primario y el
    /// cursor; con un error, en rojo y con su frase debajo.
    pub fn dibujar(&self, l: &mut Lienzo, f: &mut Letras, tema: &Tema, r: Rect, etiqueta: &str, foco: bool, error: Option<&str>) {
        let caja = Rect::new(r.x, r.y + 8, r.w, ALTO_CAMPO - 8);
        let color = if error.is_some() { tema.error } else if foco { tema.primario } else { tema.contorno };
        l.redondeado(caja, 6, tema.superficie);
        l.borde(caja, 6, if foco { 2 } else { 1 }, color);
        // La etiqueta, cortando el contorno de arriba.
        let m = f.regular.medir(etiqueta, 12).ancho;
        l.rellenar(Rect::new(caja.x + 10, caja.y - 2, m + 8, 4), tema.superficie);
        f.regular.dibujar(l, caja.x + 14, caja.y + 4, etiqueta, 12, color);
        let visible: String = if self.oculto { "•".repeat(self.texto.chars().count().min(40)) } else { self.texto.clone() };
        // Si no cabe, lo del final (lo que se está escribiendo).
        let mut t = visible.as_str();
        while f.regular.medir(t, 16).ancho > caja.w - 32 && !t.is_empty() {
            let mut c = t.chars();
            c.next();
            t = c.as_str();
        }
        f.regular.dibujar(l, caja.x + 16, caja.y + 31, t, 16, tema.sobre_superficie);
        if foco {
            let x = caja.x + 16 + f.regular.medir(t, 16).ancho + 1;
            l.rellenar(Rect::new(x, caja.y + 14, 2, 22), tema.primario);
        }
        if let Some(e) = error {
            f.regular.dibujar(l, caja.x + 4, caja.y + caja.h + 16, e, 12, tema.error);
        }
    }
}

/// Una lista de filas para elegir una: la elegida resaltada, con una marca; las que no caben, desplazando.
fn lista(l: &mut Lienzo, f: &mut Letras, tema: &Tema, r: Rect, filas: &[String], elegida: Option<usize>, desde: usize, encima: Option<usize>, toque: fn(usize) -> Toque, zonas: &mut Vec<(Rect, Toque)>) {
    l.redondeado(r, 12, tema.variante_superficie);
    l.recortar(r);
    let caben = (r.h / ALTO_FILA).max(1) as usize;
    for (i, t) in filas.iter().enumerate().skip(desde).take(caben) {
        let y = r.y + (i - desde) as i32 * ALTO_FILA;
        let fila = Rect::new(r.x + 4, y + 2, r.w - 8, ALTO_FILA - 4);
        let es = elegida == Some(i);
        if es {
            l.redondeado(fila, 8, tema.contenedor_primario);
        } else if encima == Some(i) {
            l.redondeado(fila, 8, tema.superficie);
        }
        let color = if es { tema.sobre_contenedor_primario } else { tema.sobre_superficie };
        if es {
            // La marca: un punto del primario.
            l.redondeado(Rect::new(fila.x + 12, fila.y + fila.h / 2 - 4, 8, 8), 4, tema.primario);
        }
        f.regular.dibujar(l, fila.x + 30, fila.y + fila.h / 2 + 6, t, 15, color);
        zonas.push((fila, toque(i)));
    }
    l.soltar_recorte();
    if filas.len() > caben {
        // Cuánto se ve: una barrita a la derecha.
        let alto = (r.h as usize * caben / filas.len()).max(16) as i32;
        let y = r.y + ((r.h - alto) as usize * desde / (filas.len() - caben).max(1)) as i32;
        l.redondeado(Rect::new(r.x + r.w - 6, y, 3, alto), 2, GRIS);
    }
}

/// Que `elegida` se vea en una lista de `caben` filas que empieza en `desde`.
fn a_la_vista(desde: usize, elegida: usize, caben: usize, total: usize) -> usize {
    let d = if elegida < desde { elegida } else if elegida >= desde + caben { elegida + 1 - caben } else { desde };
    d.min(total.saturating_sub(caben))
}

/// Paso del idioma y el teclado: dos listas y una línea para probar el teclado (escribir en ella usa el teclado
/// elegido: quien lo enseña cambia su mapa al elegir otro).
pub struct PasoIdioma {
    /// Los idiomas, como se guardan (`english`, `español`).
    pub idiomas: Vec<String>,
    pub idioma: usize,
    pub teclado: usize,
    pub prueba: Campo,
    desde_idioma: usize,
    /// Las filas que caben en cada lista la última vez que se dibujó (para desplazar con las flechas).
    caben: usize,
}

impl PasoIdioma {
    /// Con los idiomas que hay (`ajustes::idiomas`) y lo que está puesto (si no, el de serie y su teclado).
    pub fn nuevo(idiomas: Vec<String>, idioma: &str, teclado: Option<&str>) -> PasoIdioma {
        let i = idiomas.iter().position(|x| x == idioma).unwrap_or(0);
        let t = teclado.unwrap_or_else(|| ajustes::teclado_por_idioma(idioma));
        let k = ajustes::TECLADOS.iter().position(|x| x.0 == t).unwrap_or(0);
        PasoIdioma { idiomas, idioma: i, teclado: k, prueba: Campo::nuevo("", 60), desde_idioma: 0, caben: 4 }
    }

    pub fn idioma(&self) -> &str {
        self.idiomas.get(self.idioma).map_or(ajustes::IDIOMA_DE_SERIE, |s| s.as_str())
    }

    pub fn teclado(&self) -> &'static str {
        ajustes::TECLADOS[self.teclado.min(ajustes::TECLADOS.len() - 1)].0
    }

    pub fn titulo() -> &'static str {
        tr(30, "Language and keyboard")
    }

    pub fn subtitulo() -> &'static str {
        tr(31, "They are used now, while you try DashOS, and they will be the ones of the installed system.")
    }

    /// Un toque: elegir idioma (y se propone su teclado) o teclado. Lo que cambió: (idioma, teclado).
    pub fn tocar(&mut self, t: Toque) -> (bool, bool) {
        match t {
            Toque::Idioma(k) if k < self.idiomas.len() && k != self.idioma => {
                self.idioma = k;
                let t = ajustes::teclado_por_idioma(self.idioma());
                let antes = self.teclado;
                self.teclado = ajustes::TECLADOS.iter().position(|x| x.0 == t).unwrap_or(self.teclado);
                (true, antes != self.teclado)
            }
            Toque::Teclado(k) if k < ajustes::TECLADOS.len() && k != self.teclado => {
                self.teclado = k;
                (false, true)
            }
            _ => (false, false),
        }
    }

    /// Una tecla: las flechas mueven el idioma (arriba y abajo) y el teclado (izquierda y derecha, o en su lista); lo
    /// demás va a la línea de prueba. Lo que cambió: (idioma, teclado, prueba).
    pub fn tecla(&mut self, t: Tecla) -> (bool, bool, bool) {
        match t {
            Tecla::Arriba if self.idioma > 0 => {
                let (a, b) = self.tocar(Toque::Idioma(self.idioma - 1));
                (a, b, false)
            }
            Tecla::Abajo if self.idioma + 1 < self.idiomas.len() => {
                let (a, b) = self.tocar(Toque::Idioma(self.idioma + 1));
                (a, b, false)
            }
            _ => (false, false, self.prueba.tecla(t)),
        }
    }

    /// Lo dibuja en `r`: los idiomas a la izquierda, los teclados a la derecha y la línea de prueba debajo.
    pub fn dibujar(&mut self, l: &mut Lienzo, f: &mut Letras, tema: &Tema, r: Rect, encima: Option<Toque>) -> Vec<(Rect, Toque)> {
        let mut zonas = Vec::new();
        let medio = 16;
        let w = (r.w - medio) / 2;
        let alto_lista = (r.h - 24 - 8 - ALTO_CAMPO - 40).max(ALTO_FILA * 2);
        f.medium.dibujar(l, r.x, r.y + 16, tr(32, "Language"), 15, tema.sobre_superficie);
        f.medium.dibujar(l, r.x + w + medio, r.y + 16, tr(33, "Keyboard"), 15, tema.sobre_superficie);
        let li = Rect::new(r.x, r.y + 28, w, alto_lista);
        let lt = Rect::new(r.x + w + medio, r.y + 28, w, alto_lista);
        self.caben = (alto_lista / ALTO_FILA).max(1) as usize;
        self.desde_idioma = a_la_vista(self.desde_idioma, self.idioma, self.caben, self.idiomas.len());
        let nombres: Vec<String> = self.idiomas.iter().map(|i| ajustes::nombre_idioma(i)).collect();
        let sobre = |t: fn(usize) -> Toque| encima.and_then(|e| (0..64).find(|&k| t(k) == e));
        lista(l, f, tema, li, &nombres, Some(self.idioma), self.desde_idioma, sobre(Toque::Idioma), Toque::Idioma, &mut zonas);
        let teclados: Vec<String> = ajustes::TECLADOS.iter().map(|t| format!("{}  ·  {}", t.1, t.0)).collect();
        lista(l, f, tema, lt, &teclados, Some(self.teclado), 0, sobre(Toque::Teclado), Toque::Teclado, &mut zonas);
        let y = li.y + li.h + 16;
        let campo = Rect::new(r.x, y, r.w, ALTO_CAMPO);
        self.prueba.dibujar(l, f, tema, campo, tr(34, "Type here to try the keyboard"), true, None);
        zonas.push((campo, Toque::Campo(0)));
        let pista = format!("{} {}", tr(35, "For example:"), ajustes::PRUEBA_TECLADO);
        f.regular.dibujar(l, r.x + 4, y + ALTO_CAMPO + 18, &pista, 13, tema.sobre_variante_superficie);
        zonas
    }
}

/// Paso de la zona horaria: un buscador y la lista de las que casan; la elegida, debajo.
pub struct PasoZona {
    pub filtro: Campo,
    todas: Vec<&'static str>,
    vistas: Vec<&'static str>,
    pub zona: &'static str,
    desde: usize,
    caben: usize,
}

impl PasoZona {
    /// Con las zonas que hay y la que se propone.
    pub fn nuevo(todas: Vec<&'static str>, propuesta: &str) -> PasoZona {
        let zona = todas.iter().copied().find(|z| *z == propuesta).or(todas.first().copied()).unwrap_or("UTC");
        let vistas = todas.clone();
        let mut p = PasoZona { filtro: Campo::nuevo("", 40), todas, vistas, zona, desde: 0, caben: 6 };
        p.desde = p.vistas.iter().position(|z| *z == zona).unwrap_or(0);
        p
    }

    pub fn titulo() -> &'static str {
        tr(36, "Time zone")
    }

    /// Su nombre en el paso a paso de arriba.
    pub fn corto() -> &'static str {
        tr(64, "Zone")
    }

    pub fn subtitulo() -> &'static str {
        tr(37, "The clock and the dates of the computer go by it. Type to look for your city.")
    }

    /// Las que se ven con el filtro de ahora.
    pub fn vistas(&self) -> &[&'static str] {
        &self.vistas
    }

    fn filtrar(&mut self) {
        self.vistas = ajustes::buscar_zonas(&self.todas, &self.filtro.texto);
        self.desde = 0;
        // Con una sola que case, esa.
        if self.vistas.len() == 1 {
            self.zona = self.vistas[0];
        }
    }

    pub fn tocar(&mut self, t: Toque) -> bool {
        match t {
            Toque::Zona(k) if k < self.vistas.len() => {
                self.zona = self.vistas[k];
                true
            }
            _ => false,
        }
    }

    /// Una tecla: arriba y abajo mueven la elegida por las que se ven; lo demás, al buscador. Si cambió algo.
    pub fn tecla(&mut self, t: Tecla) -> bool {
        let k = self.vistas.iter().position(|z| *z == self.zona);
        match t {
            Tecla::Arriba => k.filter(|&k| k > 0).is_some_and(|k| self.tocar(Toque::Zona(k - 1))),
            Tecla::Abajo => match k {
                Some(k) => self.tocar(Toque::Zona(k + 1)),
                None => self.tocar(Toque::Zona(0)),
            },
            _ => {
                let c = self.filtro.tecla(t);
                if c {
                    self.filtrar();
                }
                c
            }
        }
    }

    /// La rueda del ratón: `n` filas abajo (o arriba, si es negativo).
    pub fn desplazar(&mut self, n: i32) {
        let max = self.vistas.len().saturating_sub(self.caben) as i32;
        self.desde = (self.desde as i32 + n).clamp(0, max) as usize;
    }

    pub fn dibujar(&mut self, l: &mut Lienzo, f: &mut Letras, tema: &Tema, r: Rect, encima: Option<Toque>) -> Vec<(Rect, Toque)> {
        let mut zonas = Vec::new();
        let campo = Rect::new(r.x, r.y, r.w, ALTO_CAMPO);
        self.filtro.dibujar(l, f, tema, campo, tr(38, "Search"), true, None);
        zonas.push((campo, Toque::Campo(0)));
        let lr = Rect::new(r.x, r.y + ALTO_CAMPO + 12, r.w, (r.h - ALTO_CAMPO - 12 - 32).max(ALTO_FILA));
        self.caben = (lr.h / ALTO_FILA).max(1) as usize;
        let nombres: Vec<String> = self.vistas.iter().map(|z| ajustes::nombre_zona(z)).collect();
        let elegida = self.vistas.iter().position(|z| *z == self.zona);
        if let Some(k) = elegida {
            self.desde = a_la_vista(self.desde, k, self.caben, self.vistas.len());
        }
        let sobre = encima.and_then(|e| match e {
            Toque::Zona(k) => Some(k),
            _ => None,
        });
        if nombres.is_empty() {
            l.redondeado(lr, 12, tema.variante_superficie);
            f.regular.dibujar(l, lr.x + 16, lr.y + 28, tr(39, "No time zone has that name."), 14, tema.sobre_variante_superficie);
        } else {
            lista(l, f, tema, lr, &nombres, elegida, self.desde, sobre, Toque::Zona, &mut zonas);
        }
        let t = format!("{} {}", tr(40, "Chosen:"), ajustes::nombre_zona(self.zona));
        f.medium.dibujar(l, r.x + 4, lr.y + lr.h + 24, &t, 14, tema.sobre_superficie);
        zonas
    }
}

/// Los campos del paso de la cuenta, por orden (el de Tab).
pub const COMPLETO: usize = 0;
pub const USUARIO: usize = 1;
pub const EQUIPO: usize = 2;
pub const CLAVE: usize = 3;
pub const REPITE: usize = 4;

/// Paso de la cuenta: quién eres (nombre y nombre de usuario), el nombre del equipo y la contraseña dos veces. Es la
/// cuenta de administrador (S6b). El nombre de usuario y el del equipo se proponen hasta que se tocan.
pub struct PasoCuenta {
    pub campos: [Campo; 5],
    pub foco: usize,
    usuario_tocado: bool,
    /// Lo que no vale, en qué campo, tras pedir seguir.
    pub error: Option<(usize, Mal)>,
}

impl PasoCuenta {
    pub fn nuevo(equipo: &str) -> PasoCuenta {
        PasoCuenta {
            campos: [
                Campo::nuevo("", crate::cuentas::MAX_COMPLETO),
                Campo::nuevo("", crate::cuentas::MAX_NOMBRE),
                Campo::nuevo(equipo, ajustes::MAX_EQUIPO),
                Campo::clave(128),
                Campo::clave(128),
            ],
            foco: COMPLETO,
            usuario_tocado: false,
            error: None,
        }
    }

    pub fn titulo() -> &'static str {
        tr(41, "Your account")
    }

    /// Su nombre en el paso a paso de arriba.
    pub fn corto() -> &'static str {
        tr(65, "Account")
    }

    pub fn subtitulo() -> &'static str {
        tr(42, "It will be the administrator of this computer. The password opens your files: do not forget it.")
    }

    /// Una tecla: Tab y Mayúsculas+Tab pasan de campo; lo demás, al del foco. Si cambió algo.
    pub fn tecla(&mut self, t: Tecla) -> bool {
        match t {
            Tecla::Tabulador | Tecla::Abajo => {
                self.foco = (self.foco + 1) % self.campos.len();
                true
            }
            Tecla::TabuladorAtras | Tecla::Arriba => {
                self.foco = (self.foco + self.campos.len() - 1) % self.campos.len();
                true
            }
            _ => {
                let c = self.campos[self.foco].tecla(t);
                if c {
                    if self.foco == USUARIO {
                        self.usuario_tocado = true;
                    }
                    if self.foco == COMPLETO && !self.usuario_tocado {
                        self.campos[USUARIO].texto = ajustes::usuario_propuesto(&self.campos[COMPLETO].texto);
                    }
                    if self.error.is_some_and(|e| e.0 == self.foco || (e.0 == REPITE && self.foco == CLAVE)) {
                        self.error = None;
                    }
                }
                c
            }
        }
    }

    pub fn tocar(&mut self, t: Toque) -> bool {
        match t {
            Toque::Campo(k) if k < self.campos.len() => {
                self.foco = k;
                true
            }
            _ => false,
        }
    }

    /// Lo que se escribió, comprobado (con `ya`, las cuentas que haya). Si no vale, deja el error en su campo y el foco
    /// en él.
    pub fn comprobar(&mut self, ya: &crate::cuentas::Cuentas) -> Result<(), Mal> {
        let c = &self.campos;
        let r = ajustes::comprobar_cuenta(ya, c[USUARIO].texto.trim(), c[COMPLETO].texto.trim())
            .map_err(|m| (if m == Mal::Cuenta(crate::cuentas::Fallo::CompletoMalo) { COMPLETO } else { USUARIO }, m))
            .and_then(|_| if ajustes::equipo_valido(&ajustes::equipo_normal(&c[EQUIPO].texto)) { Ok(()) } else { Err((EQUIPO, Mal::Equipo)) })
            .and_then(|_| ajustes::comprobar_claves(c[CLAVE].texto.as_bytes(), c[REPITE].texto.as_bytes()).map_err(|m| (if m == Mal::ClaveCorta { CLAVE } else { REPITE }, m)));
        match r {
            Ok(()) => {
                self.error = None;
                Ok(())
            }
            Err((k, m)) => {
                self.error = Some((k, m));
                self.foco = k;
                Err(m)
            }
        }
    }

    /// Las contraseñas, fuera de la memoria.
    pub fn borrar_claves(&mut self) {
        self.campos[CLAVE].borrar();
        self.campos[REPITE].borrar();
    }

    pub fn dibujar(&mut self, l: &mut Lienzo, f: &mut Letras, tema: &Tema, r: Rect, _encima: Option<Toque>) -> Vec<(Rect, Toque)> {
        let mut zonas = Vec::new();
        let etiquetas = [tr(43, "Your name"), tr(44, "User name"), tr(45, "Computer name"), tr(46, "Password"), tr(47, "Password again")];
        let medio = 16;
        let w = (r.w - medio) / 2;
        let paso = ALTO_CAMPO + 22;
        // Dos columnas: quién (nombre y usuario) y equipo a la izquierda; las contraseñas a la derecha.
        let sitios = [
            Rect::new(r.x, r.y, w, ALTO_CAMPO),
            Rect::new(r.x, r.y + paso, w, ALTO_CAMPO),
            Rect::new(r.x, r.y + 2 * paso, w, ALTO_CAMPO),
            Rect::new(r.x + w + medio, r.y, w, ALTO_CAMPO),
            Rect::new(r.x + w + medio, r.y + paso, w, ALTO_CAMPO),
        ];
        for k in 0..self.campos.len() {
            let error = self.error.filter(|e| e.0 == k).map(|e| texto_mal(e.1));
            self.campos[k].dibujar(l, f, tema, sitios[k], etiquetas[k], self.foco == k, error);
            zonas.push((sitios[k], Toque::Campo(k)));
        }
        // Lo que vale cada uno, en pequeño, bajo los que no tienen error.
        let ayudas = [
            (USUARIO, tr(48, "Letters without accents, digits, - or _; it starts with a letter.")),
            (EQUIPO, tr(49, "How the computer is seen on the network and in the logs.")),
            (REPITE, tr(50, "8 characters or more.")),
        ];
        for (k, t) in ayudas {
            if self.error.is_none_or(|e| e.0 != k) {
                let s = sitios[k];
                let t = recortar(f.regular, t, 12, s.w - 8);
                f.regular.dibujar(l, s.x + 4, s.y + s.h + 16, &t, 12, tema.sobre_variante_superficie);
            }
        }
        // El aviso de que es administradora, al pie.
        let y = r.y + 3 * paso + 8;
        if y + 24 < r.y + r.h {
            let t = recortar(f.regular, tr(51, "This account can install programs and change the settings of everyone. You can make more accounts later."), 13, r.w);
            f.regular.dibujar(l, r.x, y + 16, &t, 13, tema.sobre_variante_superficie);
        }
        zonas
    }
}

/// Las dos líneas de un resumen de lo elegido (sin la contraseña): idioma, teclado y zona; y la cuenta con el equipo.
pub fn lineas_resumen(idioma: &str, teclado: &str, zona: &str, completo: &str, usuario: &str, equipo: &str) -> [String; 2] {
    let quien = if completo.is_empty() { String::from(usuario) } else { format!("{} ({})", completo, usuario) };
    [
        format!("{} {}  ·  {} {}  ·  {} {}", tr(66, "Language:"), idioma, tr(67, "Keyboard:"), teclado, tr(68, "Time zone:"), zona),
        format!("{} {}, {}  ·  {} {}", tr(69, "Account:"), quien, tr(70, "administrator"), tr(71, "Computer:"), equipo),
    ]
}

/// Lo que va sobre el código de recuperación de la cuenta nueva.
pub fn texto_codigo(usuario: &str) -> String {
    format!("{} {}", tr(72, "Write down the recovery code of"), format!("{}: {}", usuario, tr(73, "it opens your files if you forget the password.")))
}

/// Lo que dice un fallo, en el idioma del catálogo del kit.
pub fn texto_mal(m: Mal) -> &'static str {
    use crate::cuentas::Fallo;
    match m {
        Mal::UsuarioVacio => tr(52, "Write a user name."),
        Mal::Cuenta(Fallo::Reservado) => tr(53, "That name belongs to the system: choose another."),
        Mal::Cuenta(Fallo::YaExiste) => tr(54, "There is already an account with that name."),
        Mal::Cuenta(Fallo::CompletoMalo) => tr(55, "Up to 48 characters, without colons."),
        Mal::Cuenta(_) => tr(56, "Up to 16 letters without accents, digits, - or _, starting with a letter."),
        Mal::ClaveCorta => tr(57, "The password needs 8 characters or more."),
        Mal::ClavesDistintas => tr(58, "The two passwords are not the same."),
        Mal::Equipo => tr(59, "Up to 63 letters without accents, digits or -, not at the start or the end."),
        Mal::Teclado => tr(60, "That keyboard is not available."),
        Mal::Zona => tr(61, "That time zone is not available."),
        Mal::Idioma => tr(62, "That language is not available."),
    }
}

/// `texto` en una línea de `ancho`: entero si cabe; si no, recortado con "…".
fn recortar(f: &mut Fuente, texto: &str, tam: u32, ancho: i32) -> String {
    if f.medir(texto, tam).ancho <= ancho {
        return String::from(texto);
    }
    let mut t = String::new();
    for c in texto.chars() {
        let mut p = t.clone();
        p.push(c);
        p.push('…');
        if f.medir(&p, tam).ancho > ancho {
            break;
        }
        t.push(c);
    }
    t.push('…');
    t
}
