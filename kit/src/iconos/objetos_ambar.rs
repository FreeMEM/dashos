//! S50: los iconos del tema Ámbar. Carpetas de cristal azul con su marca en blanco, y cada aplicación en una placa redonda
//! de color con un brillo arriba. Todos los dibujos son de DashOS, MPL-2.0 como el resto del kit.

use super::coleccion::Familia;
use super::objetos::{cosa, linea, lleno, Marca, Objeto, Objetos, Pieza};
use crate::lienzo::Color;
use crate::piel::Degradado;

const SUELO: Degradado = &[(0, 0x3800_0000)];
const VIDRIO: Degradado = &[(0, 0xff6c_b3d6), (255, 0xff1f_5f86)];
const ATRAS: Degradado = &[(0, 0xff2f_536c), (255, 0xff27_475f)];
const PAPEL: Degradado = &[(0, 0xffff_ffff), (255, 0xffe6_edf2)];
const BRILLO: Degradado = &[(0, 0x66ff_ffff), (255, 0x2eff_ffff)];
const PLATA: Degradado = &[(0, 0xfff7_f9fa), (128, 0xffd9_dfe4), (255, 0xffaa_b5be)];
const LINEA_PLATA: Color = 0xff5d_6973;
const LINEA_PAPEL: Color = 0xff8a_98a4;
const RENGLON: Color = 0xffa9_b7c2;

const AZUL: Degradado = &[(0, 0xff5f_a9cf), (255, 0xff1d_587c)];
const GRIS: Degradado = &[(0, 0xff98_a4af), (255, 0xff49_555f)];
const VERDE: Degradado = &[(0, 0xff58_b58f), (255, 0xff1c_6a50)];
const AMBAR: Degradado = &[(0, 0xfff2_b559), (255, 0xffb8_6d0c)];
const PIZARRA: Degradado = &[(0, 0xff5a_6672), (255, 0xff1f_272f)];
const TEJA: Degradado = &[(0, 0xffd0_705c), (255, 0xff8a_3121)];

/// Los colores de las marcas de una hoja que no van en azul.
const FAMILIAS: &[(Familia, Color)] =
    &[(Familia::Terciario, 0xffb8_6d0c), (Familia::Error, 0xffa8_3626), (Familia::Amiga, 0xffc8_5a18), (Familia::Neutro, 0xff4c_5964)];

const BLANCA: Marca = Marca { x: 12, y: 12, lado: 24, tinta: 0xffff_ffff, familias: &[], siempre: true };

/// La placa de una aplicación, con su brillo.
const fn placa(fondo: Degradado) -> [Pieza; 2] {
    [
        lleno(fondo, "M14 3h20a11 11 0 0 1 11 11v20a11 11 0 0 1-11 11H14A11 11 0 0 1 3 34V14A11 11 0 0 1 14 3z"),
        lleno(BRILLO, "M3 14A11 11 0 0 1 14 3h20a11 11 0 0 1 11 11v6C34 27 15 19 3 26z"),
    ]
}

static PLACA_AZUL: [Pieza; 2] = placa(AZUL);
static PLACA_GRIS: [Pieza; 2] = placa(GRIS);
static PLACA_VERDE: [Pieza; 2] = placa(VERDE);
static PLACA_AMBAR: [Pieza; 2] = placa(AMBAR);
static PLACA_PIZARRA: [Pieza; 2] = placa(PIZARRA);
static PLACA_TEJA: [Pieza; 2] = placa(TEJA);

const fn aplicacion(piezas: &'static [Pieza]) -> Objeto {
    Objeto { caja: 48, piezas, marca: Some(BLANCA) }
}

pub static AMBAR_OBJETOS: Objetos = Objetos(&[
    (
        "carpeta",
        Objeto {
            caja: 64,
            piezas: &[
                lleno(SUELO, "M33 52.500a26 3.500 0 1 0 .1 0z"),
                lleno(ATRAS, "M7 15a4 4 0 0 1 4-4h14l5 5h22a4 4 0 0 1 4 4v10H7z"),
                lleno(PAPEL, "M12 19h40v14H12z"),
                lleno(VIDRIO, "M5 25a4 4 0 0 1 4-4h47a4 4 0 0 1 4 4l-2.500 25a4 4 0 0 1-4 3.600H11.500a4 4 0 0 1-4-3.600z"),
                lleno(BRILLO, "M5.200 26a4 4 0 0 1 4-4h46.500a4 4 0 0 1 4 4l-.6 7C42 41 22 31 5.800 36z"),
            ],
            marca: Some(Marca { x: 21, y: 26, lado: 24, tinta: 0xffff_ffff, familias: &[], siempre: false }),
        },
    ),
    (
        "hoja",
        Objeto {
            caja: 64,
            piezas: &[
                lleno(SUELO, "M33 55a21 3.500 0 1 0 .1 0z"),
                cosa(PAPEL, LINEA_PAPEL, 110, "M17 4.500h23l12 12v36a5 5 0 0 1-5 5H17a5 5 0 0 1-5-5v-43a5 5 0 0 1 5-5z"),
                cosa(&[(0, 0xffff_ffff), (255, 0xffc4_d0d9)], LINEA_PAPEL, 110, "M40 4.500v8a4 4 0 0 0 4 4h8z"),
                linea(RENGLON, 150, "M19 14h14M19 20h14M19 26h26"),
            ],
            marca: Some(Marca { x: 20, y: 30, lado: 24, tinta: 0xff2e_6488, familias: FAMILIAS, siempre: false }),
        },
    ),
    ("baldosa", aplicacion(&PLACA_AZUL)),
    (
        "disco",
        Objeto {
            caja: 64,
            piezas: &[
                lleno(SUELO, "M33 48a28 4 0 1 0 .1 0z"),
                cosa(PLATA, LINEA_PLATA, 110, "M15 12h34a5 5 0 0 1 4.700 3.300L60 33v13a5 5 0 0 1-5 5H9a5 5 0 0 1-5-5V33l6.300-17.700A5 5 0 0 1 15 12z"),
                lleno(PIZARRA, "M9 34h46a3 3 0 0 1 3 3v9a3 3 0 0 1-3 3H9a3 3 0 0 1-3-3v-9a3 3 0 0 1 3-3z"),
                linea(0x90ff_ffff, 110, "M15.500 14h33"),
                lleno(&[(0, 0xffff_d08a), (255, 0xffe0_8c1c)], "M50 39a2.700 2.700 0 1 0 .1 0z"),
            ],
            marca: Some(Marca { x: 22, y: 14, lado: 18, tinta: 0xff2e_6488, familias: FAMILIAS, siempre: false }),
        },
    ),
    ("papelera", Objeto { caja: 64, piezas: &[CUBO_SUELO, CUBO, CUBO_RAYAS, CUBO_TAPA, CUBO_ASA], marca: None }),
    (
        "papelera-llena",
        Objeto {
            caja: 64,
            piezas: &[
                CUBO_SUELO,
                cosa(PAPEL, LINEA_PAPEL, 110, "M17 22 21 6l12 3 6-4 8 17z"),
                linea(RENGLON, 130, "M24 12l7 2M36 11l4 7"),
                CUBO,
                CUBO_RAYAS,
            ],
            marca: None,
        },
    ),
    ("terminal-app", aplicacion(&PLACA_PIZARRA)),
    ("gestor-ficheros", aplicacion(&PLACA_AZUL)),
    ("ajustes-app", aplicacion(&PLACA_GRIS)),
    ("navegador", aplicacion(&PLACA_VERDE)),
    ("musica", aplicacion(&PLACA_AMBAR)),
    ("tienda", aplicacion(&PLACA_TEJA)),
    ("monitor-sistema", aplicacion(&PLACA_PIZARRA)),
    ("paquetes-app", aplicacion(&PLACA_TEJA)),
    ("seguridad-app", aplicacion(&PLACA_GRIS)),
    ("calculadora", aplicacion(&PLACA_GRIS)),
    ("reloj", aplicacion(&PLACA_PIZARRA)),
    ("editor-texto", aplicacion(&PLACA_AMBAR)),
    ("visor-imagenes", aplicacion(&PLACA_VERDE)),
]);

const CUBO_SUELO: Pieza = lleno(SUELO, "M33 55.500a20 3.500 0 1 0 .1 0z");
const CUBO: Pieza = cosa(PLATA, LINEA_PLATA, 110, "M13 21h38l-3.500 34a4 4 0 0 1-4 3.500h-23a4 4 0 0 1-4-3.500z");
const CUBO_RAYAS: Pieza = linea(0xff8f_9ba6, 200, "M23 28l1.500 24M32 28v24M41 28l-1.500 24");
const CUBO_TAPA: Pieza = lleno(PIZARRA, "M12 13h40a3 3 0 0 1 3 3v4.500H9V16a3 3 0 0 1 3-3z");
const CUBO_ASA: Pieza = linea(0xff3d_4954, 300, "M25 12V9a1 1 0 0 1 1-1h12a1 1 0 0 1 1 1v3");
