//! El tema (K6): los colores de Material 3 y sus capas de estado.
//!
//! El esquema de referencia de Material 3 (el violeta de la especificación, m3.material.io, "baseline"), claro y
//! oscuro, y `Tema::desde_color`, que saca el esquema de cualquier color base (Material You, con HCT: `color.rs`). El
//! de referencia es el que sale del violeta 0x6750A4; la prueba lo comprueba.
//! Estados: encima, foco y pulsado ponen una capa del color del contenido con 8 %, 10 % y 10 % de opacidad; un
//! control desactivado enseña su contenido al 38 % y su fondo al 12 %.

use crate::textos::tr;
use crate::color::{Paletas, Visto};
use crate::lienzo::Color;
use crate::piel::Piel;
use core::sync::atomic::{AtomicU32, Ordering};

/// Radio de las esquinas de las ventanas (decisión del usuario del 2026-11-13: "que no sean tan redondeadas").
pub const RADIO_VENTANA: i32 = 8;
/// Radio de las esquinas de los diálogos y paneles (preguntas de `guardian`, panel rápido, menús grandes).
pub const RADIO_DIALOGO: i32 = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tema {
    pub primario: Color,
    pub sobre_primario: Color,
    pub contenedor_primario: Color,
    pub sobre_contenedor_primario: Color,
    pub superficie: Color,
    pub sobre_superficie: Color,
    pub variante_superficie: Color,
    pub sobre_variante_superficie: Color,
    pub contorno: Color,
    pub variante_contorno: Color,
    /// El secundario (el anillo de foco de Material 3) y el contenedor terciario con su texto (lo elegido en un menú).
    pub secundario: Color,
    pub contenedor_terciario: Color,
    pub sobre_contenedor_terciario: Color,
    /// El color de error (un campo con error); el mismo con cualquier acento (Material 3: matiz 25, croma 84).
    pub error: Color,
    /// Radio de las esquinas de los botones (Material 3: completamente redondos, la mitad del alto).
    pub radio_boton: i32,
    /// Tamaño de letra de las etiquetas (label large: 14) y del texto (body large: 16; con las medidas compactas, el de
    /// las medidas, ver `Tema::letra`).
    pub letra_etiqueta: u32,
    pub letra_texto: u32,
    /// S50: los relieves, los degradados y los bordes del tema, si los tiene (Zafiro); sin ella, Material 3 liso.
    pub piel: Option<&'static Piel>,
}

/// Lo que miden los controles y los huecos entre ellos. Material 3 está hecho para el dedo (botón de 40, campo de 56,
/// fila de 56); en un escritorio con ratón desaprovecha mucho sitio (lo dijo el usuario el 2026-12-04, "debería ser
/// mucho más compacto"). `COMPACTA` sale de medir el mismo diálogo en GTK 4 (Adwaita: controles de 34, huecos de 6,
/// márgenes de 12, letra de 14,7) y en Qt 6 (Fusion: 25, huecos de 6, márgenes de 11).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Medidas {
    /// Alto de un botón y lo que lleva a cada lado del texto (a la mitad en uno de texto).
    pub boton: i32,
    pub boton_relleno: i32,
    /// Alto de un campo de texto o un desplegable, y su relleno a la izquierda del texto.
    pub campo: i32,
    pub campo_relleno: i32,
    /// La zona de una casilla (su capa de estado; la casilla, dentro) y su lado.
    pub casilla_zona: i32,
    pub casilla: i32,
    /// Alto de una fila de lista, de una opción de menú, de un deslizador, de un interruptor y de los segmentos.
    pub fila: i32,
    pub menu_opcion: i32,
    pub deslizador: i32,
    pub interruptor: i32,
    pub segmentado: i32,
    /// Entre controles de un grupo; alrededor de una ventana y de un diálogo.
    pub hueco: i32,
    pub margen: i32,
    pub margen_dialogo: i32,
    /// La letra del texto, si es más pequeña que la del tema (14 en las compactas, como la de GTK; 0, la del tema).
    pub letra: u32,
    /// Botones como los de un escritorio (GTK, Qt): esquinas de este radio (0: las del tema, redondos del todo) y,
    /// los normales, con el fondo del contenedor alto y el texto de siempre, no del primario (el primario queda
    /// para los tonales).
    pub boton_radio: i32,
    pub boton_neutro: bool,
}

impl Medidas {
    pub const MATERIAL: Medidas = Medidas {
        boton: 40,
        boton_relleno: 24,
        campo: 56,
        campo_relleno: 16,
        casilla_zona: 40,
        casilla: 18,
        fila: 56,
        menu_opcion: 44,
        deslizador: 44,
        interruptor: 48,
        segmentado: 48,
        hueco: 8,
        margen: 16,
        margen_dialogo: 24,
        letra: 0,
        boton_radio: 0,
        boton_neutro: false,
    };

    pub const COMPACTA: Medidas = Medidas {
        boton: 32,
        boton_relleno: 16,
        campo: 34,
        campo_relleno: 10,
        casilla_zona: 24,
        casilla: 16,
        fila: 30,
        menu_opcion: 30,
        deslizador: 28,
        interruptor: 34,
        segmentado: 32,
        hueco: 6,
        margen: 12,
        margen_dialogo: 12,
        letra: 14,
        boton_radio: 6,
        boton_neutro: true,
    };
}

/// Si el programa usa las medidas de Material 3 (para el dedo) en vez de las compactas (de serie). Una sola para
/// todo el programa: la miran también las cosas que no tienen el tema a mano (dónde cae un clic en una lista). Las
/// pruebas comprueban las medidas de Material 3 (las de la especificación), salvo `medidas_compactas`.
static MEDIDAS_MATERIAL: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(cfg!(test));

/// Las medidas de los controles de este programa.
pub fn medidas() -> Medidas {
    if MEDIDAS_MATERIAL.load(Ordering::Relaxed) { Medidas::MATERIAL } else { Medidas::COMPACTA }
}

impl Tema {
    /// La letra del texto: la del tema o, si es más pequeña, la de las medidas.
    pub fn letra(&self) -> u32 {
        match medidas().letra {
            0 => self.letra_texto,
            l => l.min(self.letra_texto),
        }
    }
}

/// Pasa a las medidas de Material 3 (sí) o a las compactas (no), antes de medir nada.
pub fn usar_medidas_material(si: bool) {
    MEDIDAS_MATERIAL.store(si, Ordering::Relaxed);
}

impl Tema {
    pub const CLARO: Tema = Tema {
        primario: 0xff67_50a4,
        sobre_primario: 0xffff_ffff,
        contenedor_primario: 0xffea_ddff,
        sobre_contenedor_primario: 0xff21_005d,
        superficie: 0xfffe_f7ff,
        sobre_superficie: 0xff1d_1b20,
        variante_superficie: 0xffe7_e0ec,
        sobre_variante_superficie: 0xff49_454f,
        contorno: 0xff79_747e,
        variante_contorno: 0xffca_c4d0,
        secundario: 0xff62_5b71,
        contenedor_terciario: 0xffff_d8e4,
        sobre_contenedor_terciario: 0xff31_111d,
        error: 0xffb3_261e,
        radio_boton: 20,
        letra_etiqueta: 14,
        letra_texto: 16,
        piel: None,
    };

    pub const OSCURO: Tema = Tema {
        primario: 0xffd0_bcff,
        sobre_primario: 0xff38_1e72,
        contenedor_primario: 0xff4f_378b,
        sobre_contenedor_primario: 0xffea_ddff,
        superficie: 0xff14_1218,
        sobre_superficie: 0xffe6_e0e9,
        variante_superficie: 0xff49_454f,
        sobre_variante_superficie: 0xffca_c4d0,
        contorno: 0xff93_8f99,
        variante_contorno: 0xff49_454f,
        secundario: 0xffcc_c2dc,
        contenedor_terciario: 0xff63_3b48,
        sobre_contenedor_terciario: 0xffff_d8e4,
        error: 0xfff2_b8b5,
        radio_boton: 20,
        letra_etiqueta: 14,
        letra_texto: 16,
        piel: None,
    };
}

/// Los colores de acento que ofrece el centro de control (S10c); el primero, el violeta de referencia.
pub const ACENTOS: [(&str, Color); 4] = [("Violeta", 0xff67_50a4), ("Azul", 0xff00_61a4), ("Verde", 0xff38_6a20), ("Naranja", 0xff8b_5000)];

/// El nombre del acento número `i` de `ACENTOS`, en el idioma del usuario (el 4, `MONOCROMO`; del 5 al 7, los temas
/// fijos de S50, `ZAFIRO`, `TERMINAL`, `AMBAR` y `OCHO`).
pub fn nombre_acento(i: usize) -> &'static str {
    match i {
        0 => tr(10, "Violet"),
        1 => tr(11, "Blue"),
        2 => tr(12, "Green"),
        3 => tr(13, "Orange"),
        4 => tr(26, "Monochrome"),
        5 => tr(28, "Sapphire"),
        6 => tr(29, "Terminal"),
        7 => tr(108, "Amber"),
        8 => tr(109, "Eight Colors"),
        _ => "",
    }
}

/// El esquema monocromo (dms-barra, para el escritorio del usuario en shiva): el `scheme-monochrome` de matugen, el que
/// usa DMS con "dynamic" y ese esquema. Todos los papeles en grises, sin tono: el primario blanco en oscuro y negro en
/// claro, las superficies grises neutras. No sale del fondo (sin croma, el fondo no cambia nada): son los valores de
/// matugen tal cual (la paleta neutra de Material 3 con croma 0). Su "color" en el protocolo del tema es el negro puro:
/// un fondo negro puro tampoco tiene tono, así que lo que daría es esto mismo.
pub const MONOCROMO: Color = 0xff00_0000;
/// Sus trece colores (en el orden de `Tema::colores`), claro y oscuro; el error, el de matugen.
const MONO_CLARO: [Color; COLORES] = [
    0xff00_0000, 0xffe2_e2e2, 0xff3b_3b3b, 0xffff_ffff, 0xfff9_f9f9, 0xff1b_1b1b, 0xffe2_e2e2, 0xff47_4747, 0xff77_7777, 0xffc6_c6c6,
    0xff5e_5e5e, 0xff74_7474, 0xffff_ffff,
];
const MONO_OSCURO: [Color; COLORES] = [
    0xffff_ffff, 0xff1b_1b1b, 0xffd4_d4d4, 0xff00_0000, 0xff13_1313, 0xffe2_e2e2, 0xff47_4747, 0xffc6_c6c6, 0xff91_9191, 0xff47_4747,
    0xffc6_c6c6, 0xff91_9191, 0xff00_0000,
];

/// El tema monocromo.
pub fn monocromo(oscuro: bool) -> Tema {
    fijo(MONOCROMO, oscuro).unwrap()
}

/// S50: los temas con colores puestos a mano, no sacados de un color (lo pidió el usuario el 2026-12-08: "uno tendiendo
/// más a AmigaOS4 / MorphOS (...) y luego otro un enfoque más hacker, como mi web"). Como el monocromo, su "color" en el
/// protocolo del tema es una llave: un color de fondo que diera justo esa no cambia nada que se note.
/// Zafiro: el gris acero y el azul de AmigaOS 4, con el naranja de secundario, y los relieves de su piel (`kit::piel`).
pub const ZAFIRO: Color = 0xff2f_5f9e;
/// Ámbar: plata y pizarra, con azul petróleo y ámbar, al estilo de MorphOS (lo pidió el usuario, 2027-01-01).
pub const AMBAR: Color = 0xffd9_8a1c;
/// Ocho colores: los escritorios Amiga de ocho colores de los noventa (ver `kit::piel`).
pub const OCHO: Color = 0xff3b_67a2;
/// Terminal: la web de freemem.space (casi negro, tinta gris clara, el verde de acento, líneas finas grises).
pub const TERMINAL: Color = 0xff9b_ff7f;

const ZAFIRO_CLARO: [Color; COLORES] = [
    0xff2f_5f9e, 0xffff_ffff, 0xffc8_daf1, 0xff0a_2140, 0xffdf_e4ea, 0xff17_212d, 0xffcd_d5df, 0xff3a_4654, 0xff6b_788a, 0xff9a_a6b5,
    0xff8a_4f08, 0xfff3_dcc0, 0xff3d_2200,
];
const ZAFIRO_OSCURO: [Color; COLORES] = [
    0xff8f_b8ec, 0xff0a_2140, 0xff2a_4c7c, 0xffd6_e6fa, 0xff26_2e3a, 0xffdf_e5ee, 0xff34_404f, 0xffb9_c2ce, 0xff7d_8aa0, 0xff46_5164,
    0xfff0_a94a, 0xff4a_3418, 0xfffb_e0bd,
];
const AMBAR_CLARO: [Color; COLORES] = [
    0xff2e_6488, 0xffff_ffff, 0xfffb_e9cb, 0xff3a_2404, 0xffe9_edf0, 0xff1d_262e, 0xffdb_e1e6, 0xff44_505a, 0xff74_808a, 0xffb9_c2c9,
    0xff8a_5206, 0xfffb_e9cb, 0xff3a_2404,
];
pub(crate) const AMBAR_OSCURO: [Color; COLORES] = [
    0xff8c_c4e4, 0xff06_2333, 0xff5a_3c0c, 0xffff_e3b5, 0xff22_2a32, 0xffe8_edf1, 0xff33_3d47, 0xffba_c4cd, 0xff82_8e99, 0xff46_525e,
    0xfff4_b455, 0xff4a_340f, 0xffff_e3b5,
];
const OCHO_CLARO: [Color; COLORES] = [
    0xff0f_2b54, 0xffff_ffff, 0xff3b_67a2, 0xffff_ffff, 0xff95_9595, 0xff00_0000, 0xffaf_afaf, 0xff1c_1c1c, 0xff3a_3a3a, 0xff7b_7b7b,
    0xff4a_2a16, 0xffff_a997, 0xff00_0000,
];
const OCHO_OSCURO: [Color; COLORES] = [
    0xffa9_c6ee, 0xff0a_1c36, 0xff3b_67a2, 0xffff_ffff, 0xff42_4242, 0xffff_ffff, 0xff55_5555, 0xffd8_d8d8, 0xff8e_8e8e, 0xff6a_6a6a,
    0xffff_a997, 0xff6b_4a3a, 0xffff_e3dc,
];
const TERMINAL_CLARO: [Color; COLORES] = [
    0xff1b_6e10, 0xffff_ffff, 0xffd4_f5c8, 0xff0b_2a05, 0xfff4_f4f0, 0xff14_1414, 0xffe2_e2dc, 0xff47_4747, 0xff6a_6a6a, 0xffc9_c9c9,
    0xff7a_6000, 0xffe2_e2dc, 0xff1b_6e10,
];
const TERMINAL_OSCURO: [Color; COLORES] = [
    0xff9b_ff7f, 0xff0b_0b0b, 0xff1f_3a18, 0xffb9_ffa5, 0xff0b_0b0b, 0xffe2_e2e2, 0xff1a_1a1a, 0xff9a_9a9a, 0xff3a_3a3a, 0xff2a_2a2a,
    0xffff_e372, 0xff26_2626, 0xff9b_ff7f,
];

/// Los temas fijos: su llave, sus trece colores claro y oscuro (en el orden de `Tema::colores`) y su error.
const FIJOS: [(Color, &[Color; COLORES], &[Color; COLORES], Color, Color); 5] = [
    (MONOCROMO, &MONO_CLARO, &MONO_OSCURO, 0xffba_1a1a, 0xffff_b4ab),
    (ZAFIRO, &ZAFIRO_CLARO, &ZAFIRO_OSCURO, 0xffba_1a1a, 0xffff_b4ab),
    (AMBAR, &AMBAR_CLARO, &AMBAR_OSCURO, 0xffb3_261e, 0xffff_b4ab),
    (OCHO, &OCHO_CLARO, &OCHO_OSCURO, 0xff60_0000, 0xffff_b4ab),
    (TERMINAL, &TERMINAL_CLARO, &TERMINAL_OSCURO, 0xffc4_1010, 0xffff_9f9f),
];

/// S50: lo que cambia un tema además del color. DMS lo llama "estilo de las esquinas" (Material, fijo, cuadrado).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Estilo {
    /// El radio más grande de una esquina (`i32::MAX`: el de cada control). Los círculos no cambian.
    pub tope_radio: i32,
    /// Si todo el texto va en la letra mono (Roboto Mono), como la web freemem.space.
    pub letra_mono: bool,
    /// Si los menús van con las filas juntas (30 en vez de 44), como los de un escritorio con ratón.
    pub menus_juntos: bool,
}

/// El estilo del tema de esa llave: Terminal, esquinas casi rectas (como la web, de 2 px) y letra mono; Zafiro, esquinas
/// de 4 y menús juntos (lo demás suyo, en su piel); los demás, los de siempre.
pub fn estilo(color: Color) -> Estilo {
    match color | 0xff00_0000 {
        TERMINAL => Estilo { tope_radio: 2, letra_mono: true, menus_juntos: false },
        ZAFIRO => Estilo { tope_radio: 4, letra_mono: false, menus_juntos: true },
        AMBAR => Estilo { tope_radio: 10, letra_mono: false, menus_juntos: true },
        OCHO => Estilo { tope_radio: 0, letra_mono: false, menus_juntos: true },
        _ => Estilo { tope_radio: i32::MAX, letra_mono: false, menus_juntos: false },
    }
}

/// Pone el estilo del tema del sistema en este programa (lo llama `Tema::del_sistema`).
pub fn poner_estilo(color: Color) {
    let e = estilo(color);
    crate::lienzo::poner_tope_radio(e.tope_radio);
    crate::texto::usar_letra_mono(e.letra_mono);
    crate::menus::usar_menus_juntos(e.menus_juntos);
}

/// La piel del tema de esa llave, si tiene.
pub fn piel(color: Color, oscuro: bool) -> Option<&'static Piel> {
    match color | 0xff00_0000 {
        ZAFIRO => Some(if oscuro { &crate::piel::ZAFIRO_OSCURA } else { &crate::piel::ZAFIRO_CLARA }),
        AMBAR => Some(if oscuro { &crate::piel::AMBAR_OSCURA } else { &crate::piel::AMBAR_CLARA }),
        OCHO => Some(if oscuro { &crate::piel::OCHO_OSCURA } else { &crate::piel::OCHO_CLARA }),
        _ => None,
    }
}

/// El tema fijo de esa llave, si lo es.
pub fn fijo(color: Color, oscuro: bool) -> Option<Tema> {
    let color = color | 0xff00_0000;
    let &(_, claro, os, e_claro, e_oscuro) = FIJOS.iter().find(|f| f.0 == color)?;
    let mut t = Tema::de_colores(if oscuro { os } else { claro }, oscuro);
    t.error = if oscuro { e_oscuro } else { e_claro };
    t.piel = piel(color, oscuro);
    Some(t)
}

/// Los esquemas de los `ACENTOS`, ya calculados con `desde_color` (en el PC; la prueba `tabla_igual_que_el_calculo`
/// lo comprueba): color, oscuro, y primario, sobre primario, contenedor primario, sobre contenedor primario,
/// superficie, sobre superficie, variante de superficie, sobre variante, contorno y variante de contorno.
const TABLA: [(Color, bool, [Color; 10]); 8] = [
    (0xff6750a4, false, [0xff6750a4, 0xffffffff, 0xffe9ddff, 0xff22005d, 0xfffdf7ff, 0xff1d1b20, 0xffe7e0eb, 0xff49454e, 0xff7a757f, 0xffcac4cf]), // violeta
    (0xff6750a4, true, [0xffcfbcff, 0xff381e72, 0xff4f378a, 0xffe9ddff, 0xff141218, 0xffe6e0e9, 0xff49454e, 0xffcac4cf, 0xff948f99, 0xff49454e]), // violeta
    (0xff0061a4, false, [0xff0061a4, 0xffffffff, 0xffd1e4ff, 0xff001d36, 0xfff8f9ff, 0xff191c20, 0xffdfe2eb, 0xff43474e, 0xff73777f, 0xffc3c6cf]), // azul
    (0xff0061a4, true, [0xff9fcaff, 0xff003259, 0xff00497d, 0xffd1e4ff, 0xff111418, 0xffe1e2e8, 0xff43474e, 0xffc3c6cf, 0xff8d9199, 0xff43474e]), // azul
    (0xff386a20, false, [0xff386a1f, 0xffffffff, 0xffb8f397, 0xff062100, 0xfff8faf0, 0xff191d16, 0xffdfe4d7, 0xff43483e, 0xff74796d, 0xffc3c8bb]), // verde
    (0xff386a20, true, [0xff9cd67e, 0xff103800, 0xff205107, 0xffb8f397, 0xff11140e, 0xffe1e4d9, 0xff43483e, 0xffc3c8bb, 0xff8d9286, 0xff43483e]), // verde
    (0xff8b5000, false, [0xff8b5000, 0xffffffff, 0xffffdcbe, 0xff2d1600, 0xfffff8f5, 0xff211a14, 0xfff2dfd1, 0xff51453a, 0xff837468, 0xffd5c3b5]), // naranja
    (0xff8b5000, true, [0xffffb871, 0xff4a2800, 0xff6a3c00, 0xffffdcbe, 0xff19120c, 0xffefe0d5, 0xff51453a, 0xffd5c3b5, 0xff9e8e81, 0xff51453a]), // naranja
];

/// Los papeles que se añadieron después a los esquemas de los `ACENTOS` (sin el violeta, que es la referencia), aparte
/// de `TABLA` para no rehacerla: color, oscuro, y secundario, contenedor terciario y sobre contenedor terciario. También
/// los comprueba `tabla_igual_que_el_calculo`.
const TABLA_OTROS: [(Color, bool, [Color; 3]); 6] = [
    (0xff0061a4, false, [0xff535f70, 0xfff3daff, 0xff251431]), // azul
    (0xff0061a4, true, [0xffbbc7db, 0xff523f5f, 0xfff3daff]), // azul
    (0xff386a20, false, [0xff55624c, 0xffbbebec, 0xff002020]), // verde
    (0xff386a20, true, [0xffbdcbb0, 0xff1e4e4f, 0xffbbebec]), // verde
    (0xff8b5000, false, [0xff735a42, 0xffdce8b4, 0xff161e00]), // naranja
    (0xff8b5000, true, [0xffe1c1a4, 0xff414b24, 0xffdce8b4]), // naranja
];

fn tabla_otros(color: Color, oscuro: bool) -> [Color; 3] {
    TABLA_OTROS.iter().find(|t| t.0 == color && t.1 == oscuro).map_or_else(
        || {
            let t = Tema::desde_color(color, oscuro);
            [t.secundario, t.contenedor_terciario, t.sobre_contenedor_terciario]
        },
        |t| t.2,
    )
}

impl Tema {
    /// El esquema del tema del sistema (S10c): el de referencia, ya hecho, para el violeta de serie; si no,
    /// `desde_color`. Sin FPU (DashOS compila sin ella), `desde_color` cuesta de 180 a 340 ms en QEMU: un programa que
    /// lo calcula al abrir su ventana tarda en atender la entrada.
    pub fn del_sistema(color: Color, oscuro: bool) -> Tema {
        // Fuera de las pruebas: en ellas las de píxeles cuentan con las esquinas de siempre, y van en paralelo.
        #[cfg(not(test))]
        poner_estilo(color | 0xff00_0000);
        Tema::de_muestra(color, oscuro)
    }

    /// El mismo esquema que `del_sistema`, sin poner su estilo en el programa (las esquinas y la letra son de todo él):
    /// para enseñar un tema que no es el puesto.
    pub fn de_muestra(color: Color, oscuro: bool) -> Tema {
        let color = color | 0xff00_0000;
        if color == 0xff67_50a4 {
            return if oscuro { Tema::OSCURO } else { Tema::CLARO };
        }
        if let Some(t) = fijo(color, oscuro) {
            return t;
        }
        // Los acentos del centro de control, de la tabla (con sus otros papeles, de `TABLA_OTROS`); uno que llegó ya
        // hecho (el del fondo, C3: lo calcula el centro y lo reparte el compositor), o calculado aquí antes; si no, se
        // calcula (y se recuerda).
        if let Some(&(_, _, r)) = TABLA.iter().find(|t| t.0 == color && t.1 == oscuro) {
            let o = tabla_otros(color, oscuro);
            return Tema::de_colores(&[r[0], r[1], r[2], r[3], r[4], r[5], r[6], r[7], r[8], r[9], o[0], o[1], o[2]], oscuro);
        }
        if let Some(t) = RECIBIDOS.iter().chain(&CALCULADOS).find_map(|h| h.leer(color, oscuro)) {
            return t;
        }
        let t = Tema::desde_color(color, oscuro);
        let k = SIGUIENTE.fetch_add(1, Ordering::Relaxed) as usize % CALCULADOS.len();
        CALCULADOS[k].poner(color, oscuro, &t.colores());
        t
    }

    /// Los diez colores del esquema, en el orden de la tabla y del protocolo del tema: primario, sobre primario,
    /// contenedor primario, sobre contenedor primario, superficie, sobre superficie, variante de superficie, sobre
    /// variante, contorno y variante de contorno.
    pub fn colores(&self) -> [Color; COLORES] {
        [
            self.primario,
            self.sobre_primario,
            self.contenedor_primario,
            self.sobre_contenedor_primario,
            self.superficie,
            self.sobre_superficie,
            self.variante_superficie,
            self.sobre_variante_superficie,
            self.contorno,
            self.variante_contorno,
            self.secundario,
            self.contenedor_terciario,
            self.sobre_contenedor_terciario,
        ]
    }

    /// El tema de esos colores (lo demás, de la referencia del modo).
    pub fn de_colores(r: &[Color; COLORES], oscuro: bool) -> Tema {
        Tema {
            primario: r[0],
            sobre_primario: r[1],
            contenedor_primario: r[2],
            sobre_contenedor_primario: r[3],
            superficie: r[4],
            sobre_superficie: r[5],
            variante_superficie: r[6],
            sobre_variante_superficie: r[7],
            contorno: r[8],
            variante_contorno: r[9],
            secundario: r[10],
            contenedor_terciario: r[11],
            sobre_contenedor_terciario: r[12],
            ..if oscuro { Tema::OSCURO } else { Tema::CLARO }
        }
    }

    /// El esquema de un color base: cada papel es un tono de una paleta (Material 3: primario 40 en claro y 80 en
    /// oscuro, superficie 98 y 6...).
    pub fn desde_color(base: Color, oscuro: bool) -> Tema {
        let p = Paletas::desde(base);
        let (pr, nv, ne) = (&p.primaria, &p.neutra_variante, &p.neutra);
        // Las condiciones de visión, una vez para los trece colores.
        let v = Visto::nuevo();
        let t = |claro: f64, os: f64| if oscuro { os } else { claro };
        Tema {
            primario: v.tono(pr, t(40.0, 80.0)),
            sobre_primario: v.tono(pr, t(100.0, 20.0)),
            contenedor_primario: v.tono(pr, t(90.0, 30.0)),
            sobre_contenedor_primario: v.tono(pr, t(10.0, 90.0)),
            superficie: v.tono(ne, t(98.0, 6.0)),
            sobre_superficie: v.tono(ne, t(10.0, 90.0)),
            variante_superficie: v.tono(nv, t(90.0, 30.0)),
            sobre_variante_superficie: v.tono(nv, t(30.0, 80.0)),
            contorno: v.tono(nv, t(50.0, 60.0)),
            variante_contorno: v.tono(nv, t(80.0, 30.0)),
            secundario: v.tono(&p.secundaria, t(40.0, 80.0)),
            contenedor_terciario: v.tono(&p.terciaria, t(90.0, 30.0)),
            sobre_contenedor_terciario: v.tono(&p.terciaria, t(10.0, 90.0)),
            ..if oscuro { Tema::OSCURO } else { Tema::CLARO }
        }
    }
}

/// Los dos esquemas de un color (claro y oscuro, diez colores cada uno, en el orden de `Tema::colores`): lo que el
/// centro de control calcula una vez para el color del fondo y reparte (C3; sin FPU, de 400 a 700 ms en QEMU).
/// Los colores de un esquema (los diez de siempre y secundario, contenedor terciario y su texto) y los de los dos
/// modos juntos, como van en el protocolo del tema (`esquema`, versión 2) y en `Prefs/apariencia`.
pub const COLORES: usize = 13;
pub const ESQUEMAS: usize = 2 * COLORES;

pub fn esquemas(color: Color) -> [Color; ESQUEMAS] {
    let mut r = [0; ESQUEMAS];
    if let Some(&(_, claro, oscuro, _, _)) = FIJOS.iter().find(|f| f.0 == color | 0xff00_0000) {
        r[..COLORES].copy_from_slice(claro);
        r[COLORES..].copy_from_slice(oscuro);
        return r;
    }
    r[..COLORES].copy_from_slice(&Tema::desde_color(color, false).colores());
    r[COLORES..].copy_from_slice(&Tema::desde_color(color, true).colores());
    r
}

/// Recuerda los esquemas de `color` que llegaron ya hechos (el evento `esquema` de `dashos_tema_v1`): con ellos,
/// `del_sistema` no calcula. Solo se guardan los últimos.
pub fn recordar_esquemas(color: Color, colores: &[Color; ESQUEMAS]) {
    let color = color | 0xff00_0000;
    RECIBIDOS[0].poner(color, false, colores[..COLORES].try_into().unwrap());
    RECIBIDOS[1].poner(color, true, colores[COLORES..].try_into().unwrap());
}

/// Lo mismo, desde el cuerpo del evento `esquema` de `dashos_tema_v1` tal como llega (el color, el largo del arreglo,
/// 104, y los 26 colores en little-endian). `false` si no tiene esa forma (y no se recuerda nada).
pub fn recordar_evento_esquema(cuerpo: &[u8]) -> bool {
    if cuerpo.len() != 8 + 4 * ESQUEMAS || u32::from_le_bytes(cuerpo[4..8].try_into().unwrap()) as usize != 4 * ESQUEMAS {
        return false;
    }
    let color = u32::from_le_bytes(cuerpo[0..4].try_into().unwrap());
    let colores: [Color; ESQUEMAS] = core::array::from_fn(|i| u32::from_le_bytes(cuerpo[8 + 4 * i..12 + 4 * i].try_into().unwrap()));
    recordar_esquemas(color, &colores);
    true
}

/// Si los esquemas de `color` llegaron ya hechos.
pub fn recibido(color: Color) -> bool {
    RECIBIDOS[0].leer(color | 0xff00_0000, false).is_some()
}

/// Un esquema guardado: color, modo y sus diez colores. Sin `unsafe` ni cerrojos: la versión es impar mientras se
/// escribe, y quien lee la mira antes y después (si cambió, no vale).
struct Hueco {
    version: AtomicU32,
    color: AtomicU32,
    oscuro: AtomicU32,
    c: [AtomicU32; COLORES],
}

impl Hueco {
    const fn new() -> Hueco {
        Hueco { version: AtomicU32::new(0), color: AtomicU32::new(0), oscuro: AtomicU32::new(0), c: [const { AtomicU32::new(0) }; COLORES] }
    }

    fn poner(&self, color: Color, oscuro: bool, c: &[Color; COLORES]) {
        self.version.fetch_add(1, Ordering::AcqRel);
        self.color.store(color, Ordering::Release);
        self.oscuro.store(oscuro as u32, Ordering::Release);
        for (a, &v) in self.c.iter().zip(c) {
            a.store(v, Ordering::Release);
        }
        self.version.fetch_add(1, Ordering::AcqRel);
    }

    fn leer(&self, color: Color, oscuro: bool) -> Option<Tema> {
        let v = self.version.load(Ordering::Acquire);
        if v % 2 == 1 || v == 0 || self.color.load(Ordering::Acquire) != color || self.oscuro.load(Ordering::Acquire) != oscuro as u32 {
            return None;
        }
        let c: [Color; COLORES] = core::array::from_fn(|i| self.c[i].load(Ordering::Acquire));
        (self.version.load(Ordering::Acquire) == v).then(|| Tema::de_colores(&c, oscuro))
    }
}

/// Los esquemas que llegaron hechos (claro y oscuro del último color) y los últimos calculados aquí.
static RECIBIDOS: [Hueco; 2] = [const { Hueco::new() }; 2];
static CALCULADOS: [Hueco; 4] = [const { Hueco::new() }; 4];
static SIGUIENTE: AtomicU32 = AtomicU32::new(0);

/// El estado de un control, para su capa.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Estado {
    pub encima: bool,
    pub foco: bool,
    /// El foco se movió o se usó con el teclado (el `:focus-visible` de la web): se ve el anillo de foco y su capa.
    /// Tras un clic, no.
    pub anillo: bool,
    pub pulsado: bool,
    pub desactivado: bool,
}

/// `color` con su opacidad multiplicada por `opacidad` (de 0 a 255).
/// `a` con un `cuanto` (de 255) de `b`, canal a canal: los tonos intermedios entre dos papeles del esquema.
pub fn mezcla(a: Color, b: Color, cuanto: u32) -> Color {
    let canal = |s: u32| {
        let (x, y) = ((a >> s) & 0xff, (b >> s) & 0xff);
        ((x * (255 - cuanto) + y * cuanto + 127) / 255) << s
    };
    0xff00_0000 | canal(16) | canal(8) | canal(0)
}

impl Tema {
    fn oscuro(&self) -> bool {
        (self.superficie >> 8 & 0xff) < 0x80
    }

    /// Los contenedores de superficie de Material 3 (bajo, normal y alto: tonos 96, 94 y 92 en claro; 10, 12 y 17 en
    /// oscuro), sacados de la superficie hacia su texto, así guardan el matiz del acento sin otra paleta.
    /// Con piel, los suyos.
    pub fn contenedor_bajo(&self) -> Color {
        if let Some(p) = self.piel {
            return p.contenedores[0];
        }
        mezcla(self.superficie, self.sobre_superficie, if self.oscuro() { 12 } else { 6 })
    }

    pub fn contenedor(&self) -> Color {
        if let Some(p) = self.piel {
            return p.contenedores[1];
        }
        mezcla(self.superficie, self.sobre_superficie, if self.oscuro() { 18 } else { 12 })
    }

    pub fn contenedor_alto(&self) -> Color {
        if let Some(p) = self.piel {
            return p.contenedores[2];
        }
        mezcla(self.superficie, self.sobre_superficie, if self.oscuro() { 33 } else { 18 })
    }

    /// El contenedor secundario (lo elegido en una lista, un botón tonal): la superficie con algo del primario. Con
    /// piel, el color de lo elegido.
    pub fn contenedor_secundario(&self) -> Color {
        if let Some(p) = self.piel {
            return p.seleccion;
        }
        mezcla(self.superficie, self.primario, if self.oscuro() { 80 } else { 40 })
    }

    pub fn sobre_contenedor_secundario(&self) -> Color {
        if let Some(p) = self.piel {
            return p.sobre_seleccion;
        }
        self.sobre_superficie
    }
}

pub fn con_opacidad(color: Color, opacidad: u32) -> Color {
    let a = (color >> 24) * opacidad / 255;
    a << 24 | (color & 0x00ff_ffff)
}

/// La capa de estado que va encima de un control, del color de su contenido: `None` si no hay.
pub fn capa(estado: Estado, contenido: Color) -> Option<Color> {
    if estado.desactivado {
        return None;
    }
    // Material 3: pulsado 10 %, foco 10 %, encima 8 % (de 255: 26, 26 y 20). El foco, solo si vino del teclado.
    let opacidad = if estado.pulsado || estado.anillo { 26 } else if estado.encima { 20 } else { return None };
    Some(con_opacidad(contenido, opacidad))
}

/// El contenido de un control desactivado: al 38 % (97 de 255).
pub fn apagado(color: Color) -> Color {
    con_opacidad(color, 97)
}

/// El fondo de un control desactivado: al 12 % (31 de 255).
pub fn fondo_apagado(color: Color) -> Color {
    con_opacidad(color, 31)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn capas_de_estado() {
        let c = Tema::CLARO.sobre_primario;
        assert_eq!(capa(Estado::default(), c), None);
        assert_eq!(capa(Estado { encima: true, ..Default::default() }, c), Some(0x14ff_ffff));
        assert_eq!(capa(Estado { pulsado: true, encima: true, ..Default::default() }, c), Some(0x1aff_ffff));
        assert_eq!(capa(Estado { desactivado: true, pulsado: true, ..Default::default() }, c), None);
        assert_eq!(apagado(0xff1d_1b20), 0x611d_1b20);
        assert_eq!(fondo_apagado(0xff1d_1b20), 0x1f1d_1b20);
    }

    /// Cada canal a 1 como mucho del esperado (el redondeo de la búsqueda).
    fn cerca(a: Color, b: Color) -> bool {
        (0..3).all(|i| ((a >> (8 * i)) & 0xff).abs_diff((b >> (8 * i)) & 0xff) <= 1)
    }

    fn igual_que(t: Tema, r: Tema) {
        let pares = [
            ("primario", t.primario, r.primario),
            ("sobre_primario", t.sobre_primario, r.sobre_primario),
            ("contenedor_primario", t.contenedor_primario, r.contenedor_primario),
            ("sobre_contenedor_primario", t.sobre_contenedor_primario, r.sobre_contenedor_primario),
            ("superficie", t.superficie, r.superficie),
            ("sobre_superficie", t.sobre_superficie, r.sobre_superficie),
            ("variante_superficie", t.variante_superficie, r.variante_superficie),
            ("sobre_variante_superficie", t.sobre_variante_superficie, r.sobre_variante_superficie),
            ("contorno", t.contorno, r.contorno),
            ("variante_contorno", t.variante_contorno, r.variante_contorno),
            ("secundario", t.secundario, r.secundario),
            ("contenedor_terciario", t.contenedor_terciario, r.contenedor_terciario),
            ("sobre_contenedor_terciario", t.sobre_contenedor_terciario, r.sobre_contenedor_terciario),
            ("error", t.error, r.error),
        ];
        for (nombre, a, b) in pares {
            assert!(cerca(a, b), "{nombre}: {a:08x} y la referencia {b:08x}");
        }
    }

    /// Contraste WCAG 2 entre dos colores (de 1 a 21): luminancia relativa en sRGB lineal.
    fn contraste(a: Color, b: Color) -> f64 {
        let lum = |c: Color| {
            let canal = |k: u32| {
                let v = ((c >> (8 * k)) & 0xff) as f64 / 255.0;
                if v <= 0.040_45 { v / 12.92 } else { libm::pow((v + 0.055) / 1.055, 2.4) }
            };
            0.2126 * canal(2) + 0.7152 * canal(1) + 0.0722 * canal(0)
        };
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// S10c (C3): con cualquier color de acento, en claro y en oscuro, el texto se lee sobre su fondo (4,5:1 como
    /// mínimo, lo de WCAG AA para texto normal). Los de la ventana de Apariencia del centro de control y 300 al azar.
    #[test]
    fn contraste_con_cualquier_color() {
        let mut semillas = alloc::vec![0xff67_50a4u32, 0xff00_61a4, 0xff38_6a20, 0xff8b_5000, 0xffb3_261e, 0xff00_0000, 0xffff_ffff, 0xffff_ff00];
        let mut x = 0x2545_f491_4f6c_dd1du64;
        for _ in 0..300 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            semillas.push(0xff00_0000 | (x as u32 & 0xff_ffff));
        }
        for &c in &semillas {
            for oscuro in [false, true] {
                let t = Tema::desde_color(c, oscuro);
                for (nombre, texto, fondo) in [
                    ("sobre_superficie", t.sobre_superficie, t.superficie),
                    ("sobre_primario", t.sobre_primario, t.primario),
                    ("sobre_contenedor_primario", t.sobre_contenedor_primario, t.contenedor_primario),
                    ("sobre_variante_superficie", t.sobre_variante_superficie, t.variante_superficie),
                    ("sobre_contenedor_terciario", t.sobre_contenedor_terciario, t.contenedor_terciario),
                ] {
                    let k = contraste(texto, fondo);
                    assert!(k >= 4.5, "{c:08x} oscuro {oscuro}: {nombre} {k:.2}");
                }
            }
        }
    }

    /// Para rehacer `TABLA_OTROS`: `cargo test -- --nocapture imprimir_tabla_otros --ignored`.
    #[test]
    #[ignore]
    fn imprimir_tabla_otros() {
        extern crate std;
        for &(nombre, c) in ACENTOS.iter().skip(1) {
            for oscuro in [false, true] {
                let t = Tema::desde_color(c, oscuro);
                std::println!(
                    "    (0x{c:08x}, {oscuro}, [0x{:08x}, 0x{:08x}, 0x{:08x}]), // {}",
                    t.secundario,
                    t.contenedor_terciario,
                    t.sobre_contenedor_terciario,
                    nombre.to_lowercase()
                );
            }
        }
    }

    /// C3 (S10c): los colores sacados de imágenes de todo tipo (muy saturadas, grises, casi negras, casi blancas) dan
    /// esquemas que se leen: el texto sobre la superficie y sus contenedores, sobre el primario y sobre los
    /// contenedores, a 4,5:1 como poco (WCAG AA para texto normal), en claro y en oscuro. Sin semilla (gris), la de
    /// serie, como hace el centro.
    #[test]
    fn contraste_con_colores_del_fondo() {
        use alloc::vec::Vec;
        // Imágenes de 96 × 64 hechas con una función de (x, y), con un poco de ruido.
        let hacer = |f: &dyn Fn(u32, u32) -> (u32, u32, u32)| -> Vec<u32> {
            let mut x = 0x2545_f491u32;
            (0..96 * 64)
                .map(|i| {
                    x ^= x << 13;
                    x ^= x >> 17;
                    x ^= x << 5;
                    let (r, g, b) = f(i % 96, i / 96);
                    let ruido = |v: u32, k: u32| (v as i32 + ((x >> k) & 7) as i32 - 3).clamp(0, 255) as u32;
                    0xff00_0000 | ruido(r, 0) << 16 | ruido(g, 3) << 8 | ruido(b, 6)
                })
                .collect()
        };
        let imagenes: Vec<(&str, Vec<u32>)> = alloc::vec![
            ("rojo puro", hacer(&|_, _| (255, 0, 0))),
            ("verde puro", hacer(&|_, _| (0, 255, 0))),
            ("azul puro", hacer(&|_, _| (0, 0, 255))),
            ("amarillo puro", hacer(&|_, _| (255, 255, 0))),
            ("magenta y cian", hacer(&|x, _| if x < 48 { (255, 0, 255) } else { (0, 255, 255) })),
            ("arcoíris", hacer(&|x, _| {
                let h = x * 6 * 256 / 96;
                let (s, f) = (h / 256, h % 256);
                [(255, f, 0), (255 - f, 255, 0), (0, 255, f), (0, 255 - f, 255), (f, 0, 255), (255, 0, 255 - f)][s as usize % 6]
            })),
            ("grises", hacer(&|x, y| (x * 2 + y, x * 2 + y, x * 2 + y))),
            ("casi negra", hacer(&|x, _| (8 + x / 12, 6, 14 + x / 8))),
            ("negra con un toque", hacer(&|x, y| if x > 80 && y > 50 { (0, 120, 200) } else { (4, 4, 6) })),
            ("casi blanca", hacer(&|x, _| (250 - x / 16, 247, 242 + x / 16))),
            ("blanca con rosa", hacer(&|x, _| if x < 10 { (255, 120, 180) } else { (252, 250, 250) })),
            ("naranja apagado", hacer(&|x, y| (150 + x / 2, 110 + y / 2, 80))),
        ];
        for (nombre, px) in &imagenes {
            let semilla = crate::semilla::semilla(px, 96, 64).unwrap_or(ACENTOS[0].1);
            for oscuro in [false, true] {
                let t = Tema::desde_color(semilla, oscuro);
                for (papel, texto, fondo) in [
                    ("sobre_superficie", t.sobre_superficie, t.superficie),
                    ("sobre_superficie en contenedor_bajo", t.sobre_superficie, t.contenedor_bajo()),
                    ("sobre_superficie en contenedor", t.sobre_superficie, t.contenedor()),
                    ("sobre_superficie en contenedor_alto", t.sobre_superficie, t.contenedor_alto()),
                    ("sobre_variante en contenedor_alto", t.sobre_variante_superficie, t.contenedor_alto()),
                    ("sobre_primario", t.sobre_primario, t.primario),
                    ("sobre_contenedor_primario", t.sobre_contenedor_primario, t.contenedor_primario),
                    ("sobre_contenedor_secundario", t.sobre_contenedor_secundario(), t.contenedor_secundario()),
                    ("sobre_variante_superficie", t.sobre_variante_superficie, t.variante_superficie),
                ] {
                    let k = contraste(texto, fondo);
                    assert!(k >= 4.5, "{nombre} (semilla {semilla:08x}), oscuro {oscuro}: {papel} {k:.2}");
                }
            }
        }
    }

    /// Lo que llega hecho se usa sin calcular, y lo calculado se recuerda.
    #[test]
    fn esquemas_recibidos_y_recordados() {
        let color = 0xff3a_6b8c;
        let mut falsos = [0u32; ESQUEMAS];
        for (i, c) in falsos.iter_mut().enumerate() {
            *c = 0xff00_0000 | i as u32;
        }
        assert!(!recibido(color));
        // Del evento tal cual: uno mal formado no se recuerda.
        let mut cuerpo = alloc::vec::Vec::from(color.to_le_bytes());
        cuerpo.extend_from_slice(&(4 * ESQUEMAS as u32).to_le_bytes());
        cuerpo.extend(falsos.iter().flat_map(|c| c.to_le_bytes()));
        assert!(!recordar_evento_esquema(&cuerpo[..cuerpo.len() - 4]));
        assert!(!recibido(color));
        assert!(recordar_evento_esquema(&cuerpo));
        assert!(recibido(color));
        assert_eq!(Tema::del_sistema(color, false).colores(), falsos[..COLORES]);
        assert_eq!(Tema::del_sistema(color, true).colores(), falsos[COLORES..]);
        // Otro color: se calcula y la segunda vez sale igual (recordado).
        let otro = 0xff7a_2b4c;
        let a = Tema::del_sistema(otro, true);
        assert_eq!(a, Tema::desde_color(otro, true));
        assert_eq!(Tema::del_sistema(otro, true), a);
        assert_eq!(esquemas(otro)[COLORES..], a.colores());
    }

    /// El monocromo: los grises de matugen, sin tono, y que se leen (WCAG AA, como los demás); sus esquemas, iguales
    /// por `del_sistema` y por `esquemas` (lo que reparte el centro).
    #[test]
    fn monocromo_sin_tono_y_que_se_lee() {
        for oscuro in [false, true] {
            let t = Tema::del_sistema(MONOCROMO, oscuro);
            for c in t.colores() {
                let (r, g, b) = (c >> 16 & 0xff, c >> 8 & 0xff, c & 0xff);
                assert!(r == g && g == b, "{c:08x}: con tono");
            }
            assert_eq!(t.primario, if oscuro { 0xffff_ffff } else { 0xff00_0000 });
            assert_eq!(esquemas(MONOCROMO)[if oscuro { COLORES } else { 0 }..][..COLORES], t.colores());
            for (papel, texto, fondo) in [
                ("sobre_superficie", t.sobre_superficie, t.superficie),
                ("sobre_superficie en contenedor_alto", t.sobre_superficie, t.contenedor_alto()),
                ("sobre_primario", t.sobre_primario, t.primario),
                ("sobre_contenedor_primario", t.sobre_contenedor_primario, t.contenedor_primario),
                ("sobre_variante_superficie", t.sobre_variante_superficie, t.variante_superficie),
            ] {
                assert!(contraste(texto, fondo) >= 4.5, "oscuro {oscuro}: {papel}");
            }
        }
    }

    /// S50: Terminal pone las esquinas casi rectas, salvo los círculos; los demás temas, no.
    #[test]
    fn terminal_de_esquinas_rectas() {
        use crate::lienzo::{radio_con_tope, Rect};
        let tope = estilo(TERMINAL).tope_radio;
        assert_eq!(tope, 2);
        assert_eq!(radio_con_tope(Rect::new(0, 0, 100, 40), 12, tope), 2);
        assert_eq!(radio_con_tope(Rect::new(0, 0, 10, 10), 5, tope), 5);
        assert_eq!(radio_con_tope(Rect::new(0, 0, 100, 40), 1, tope), 1);
        let tope = estilo(ZAFIRO).tope_radio;
        assert_eq!(radio_con_tope(Rect::new(0, 0, 100, 40), 12, tope), 4);
        let tope = estilo(MONOCROMO).tope_radio;
        assert_eq!(radio_con_tope(Rect::new(0, 0, 100, 40), 12, tope), 12);
    }

    /// S50: los temas fijos se leen (WCAG AA) y salen igual por `del_sistema` y por `esquemas`.
    #[test]
    fn temas_fijos_que_se_leen() {
        for llave in [ZAFIRO, TERMINAL, AMBAR, OCHO] {
            for oscuro in [false, true] {
                let t = Tema::del_sistema(llave, oscuro);
                assert_eq!(esquemas(llave)[if oscuro { COLORES } else { 0 }..][..COLORES], t.colores());
                for (papel, texto, fondo) in [
                    ("sobre_superficie", t.sobre_superficie, t.superficie),
                    ("sobre_superficie en contenedor_alto", t.sobre_superficie, t.contenedor_alto()),
                    ("sobre_primario", t.sobre_primario, t.primario),
                    ("sobre_contenedor_primario", t.sobre_contenedor_primario, t.contenedor_primario),
                    ("sobre_variante_superficie", t.sobre_variante_superficie, t.variante_superficie),
                    ("sobre_contenedor_terciario", t.sobre_contenedor_terciario, t.contenedor_terciario),
                    ("primario en superficie", t.primario, t.superficie),
                    ("error en superficie", t.error, t.superficie),
                    ("sobre_contenedor_secundario", t.sobre_contenedor_secundario(), t.contenedor_secundario()),
                    ("sobre_superficie en contenedor_bajo", t.sobre_superficie, t.contenedor_bajo()),
                    ("sobre_superficie en contenedor", t.sobre_superficie, t.contenedor()),
                    ("sobre_variante en contenedor", t.sobre_variante_superficie, t.contenedor()),
                ] {
                    assert!(contraste(texto, fondo) >= 4.5, "{llave:08x} oscuro {oscuro}: {papel} {}", contraste(texto, fondo));
                }
                // Con piel, también lo suyo: el texto sobre cada parada de sus relieves.
                let Some(p) = t.piel else { continue };
                let mut pares = alloc::vec![
                    ("acento en superficie", p.acento, t.superficie, 4.5),
                    ("texto en un hueco", t.sobre_superficie, p.hueco, 4.5),
                    ("texto de un menú", t.sobre_superficie, p.menu, 4.5),
                ];
                for (papel, tinta, fondo, pide) in [
                    ("botón", p.tinta_boton, p.boton, 4.5),
                    ("botón encima", p.tinta_boton, p.boton_encima, 4.5),
                    ("botón hundido", p.tinta_boton, p.boton_hundido, 4.5),
                    ("barra", t.sobre_superficie, p.barra, 4.5),
                    ("dock", t.sobre_superficie, p.dock, 4.5),
                    ("dock abierto", t.sobre_superficie, p.dock_abierto, 4.5),
                    ("título inactivo", p.titulo_inactivo.tinta, p.titulo_inactivo.fondo, 4.5),
                ] {
                    pares.extend(fondo.iter().map(|x| (papel, tinta, x.1, pide)));
                }
                // En los azules, la letra va en medium y con sombra, y por la mitad de la barra: ahí, 3:1 (WCAG para
                // texto en negrita y controles); en la parada más clara, la de arriba, no hay letra.
                for (papel, tinta, fondo) in [("principal", p.tinta_principal, p.principal), ("título activo", p.titulo_activo.tinta, p.titulo_activo.fondo)] {
                    pares.extend(fondo.iter().skip(1).map(|x| (papel, tinta, x.1, 3.0)));
                }
                for (papel, tinta, fondo, pide) in pares {
                    let k = contraste(tinta, fondo);
                    assert!(k >= pide, "{llave:08x} oscuro {oscuro}: {papel} {tinta:08x} en {fondo:08x}, {k:.2}");
                }
            }
        }
    }

    /// La tabla de los acentos da lo mismo que calcularlo (si `desde_color` cambia, la tabla se rehace).
    #[test]
    fn tabla_igual_que_el_calculo() {
        for &(_, c) in ACENTOS.iter().skip(1) {
            for oscuro in [false, true] {
                igual_que(Tema::del_sistema(c, oscuro), Tema::desde_color(c, oscuro));
                assert_eq!(Tema::del_sistema(c, oscuro).primario, Tema::desde_color(c, oscuro).primario);
            }
        }
        // Un color que no está en la tabla, calculado.
        assert_eq!(Tema::del_sistema(0xff12_3456, true).superficie, Tema::desde_color(0xff12_3456, true).superficie);
    }

    /// El esquema de referencia de Material 3 es el del violeta 0x6750A4: el claro y el oscuro salen de él.
    #[test]
    fn la_referencia_sale_del_violeta() {
        igual_que(Tema::desde_color(0xff67_50a4, false), Tema::CLARO);
        igual_que(Tema::desde_color(0xff67_50a4, true), Tema::OSCURO);
    }

    /// Las otras paletas del violeta, con los valores de la referencia: secundario, terciario.
    #[test]
    fn otras_paletas() {
        let p = Paletas::desde(0xff67_50a4);
        assert!(cerca(p.secundaria.tono(40.0), 0xff62_5b71), "{:08x}", p.secundaria.tono(40.0));
        assert!(cerca(p.terciaria.tono(40.0), 0xff7d_5260), "{:08x}", p.terciaria.tono(40.0));
    }

    /// HCT de vuelta: un color pasado a HCT y otra vez a sRGB es el mismo.
    #[test]
    fn hct_de_ida_y_vuelta() {
        for c in [0xff67_50a4u32, 0xffb3_261e, 0xff00_6a60, 0xff12_3456, 0xffff_d700, 0xff80_8080, 0xff00_00ff] {
            let h = crate::color::Hct::desde(c);
            let v = crate::color::Hct::color(h.matiz, h.croma, h.tono);
            assert!(cerca(v, c), "{c:08x} → {h:?} → {v:08x}");
        }
    }

    /// Otro color base da otro tema, con su matiz, y los papeles siguen contrastando.
    #[test]
    fn otro_color_base() {
        let verde = Tema::desde_color(0xff38_6a20, false);
        let h = crate::color::Hct::desde(verde.primario);
        assert!((h.matiz - crate::color::Hct::desde(0xff38_6a20).matiz).abs() < 2.0);
        assert!((h.tono - 40.0).abs() < 0.5);
    }

    #[test]
    fn claro_y_oscuro_contrastan() {
        // El texto sobre la superficie se lee: luminancia muy distinta en los dos temas.
        let luz = |c: Color| (((c >> 16) & 0xff) * 299 + ((c >> 8) & 0xff) * 587 + (c & 0xff) * 114) / 1000;
        for t in [Tema::CLARO, Tema::OSCURO, Tema::desde_color(0xff38_6a20, false), Tema::desde_color(0xffb3_261e, true)] {
            assert!(luz(t.superficie).abs_diff(luz(t.sobre_superficie)) > 180);
            assert!(luz(t.primario).abs_diff(luz(t.sobre_primario)) > 100);
        }
    }
}
