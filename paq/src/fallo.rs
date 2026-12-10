//! Por qué no se hace una transacción de Paq, en llano, y su número: el que contesta el servicio `paq` a `sesiones` en
//! una tanda (de -301 en adelante, para no chocar con los de `archivos`, `sesiones` y las cuentas), con el que la orden
//! `Paq` dice qué pasó.

use alloc::string::String;
use alloc::vec::Vec;
use crate::textos::{tr, trf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fallo {
    /// El servicio de archivos dijo que no (el estado y la ruta).
    Disco(i32, String),
    /// Otro `Paq` está trabajando en ese sitio.
    Ocupado(String),
    /// Una firma que no vale (de qué).
    Firma(String),
    /// Un paquete que no es el del índice: otra huella u otro tamaño (cuál).
    Huella(String),
    /// Un paquete que no se instala: su nombre y por qué (rutas que se salen, enlaces, el manifiesto...).
    Paquete(String, String),
    /// El plan no vale: lo que rompería, lo que falta, lo que choca (una línea cada cosa).
    Plan(Vec<String>),
    /// No está en ningún repositorio (o no esa versión).
    NoEsta(String),
    /// Lo instalado cambió desde que se hizo el plan.
    PlanViejo(String),
    /// No cabe en el disco.
    Lleno(String),
    /// Lo de Paq en el disco está estropeado.
    Danado(String),
    /// Algo que Paq aún no hace.
    AunNo(String),
    /// Un índice que no vale (cortado, de otro repositorio, caducado, más viejo que el último visto).
    Indice(String),
}

/// Los números, en el orden de arriba.
const NUMEROS: [i32; 12] = [-301, -302, -303, -304, -305, -306, -307, -308, -309, -310, -311, -312];

impl Fallo {
    pub fn estado(&self) -> i32 {
        let i = match self {
            Fallo::Disco(..) => 0,
            Fallo::Ocupado(_) => 1,
            Fallo::Firma(_) => 2,
            Fallo::Huella(_) => 3,
            Fallo::Paquete(..) => 4,
            Fallo::Plan(_) => 5,
            Fallo::NoEsta(_) => 6,
            Fallo::PlanViejo(_) => 7,
            Fallo::Lleno(_) => 8,
            Fallo::Danado(_) => 9,
            Fallo::AunNo(_) => 10,
            Fallo::Indice(_) => 11,
        };
        NUMEROS[i]
    }
}

/// Lo que dice un estado de Paq sin el detalle (el de una tanda: el detalle lo apunta el servicio en el registro).
pub fn texto_de_estado(e: i32) -> Option<&'static str> {
    Some(match e {
        -301 => tr(513, "the disk did not allow it"),
        -302 => tr(514, "another Paq is working"),
        -303 => tr(515, "a signature is not valid"),
        -304 => tr(516, "a package is not the one the index says (it was changed)"),
        -305 => tr(517, "a package is badly made and is not installed"),
        -306 => tr(518, "the plan cannot be carried out"),
        -307 => tr(519, "it is not in any repository"),
        -308 => tr(520, "what is installed changed since the plan was made: ask again"),
        -309 => tr(521, "it does not fit on the disk"),
        -310 => tr(522, "the Paq data on the disk is damaged"),
        -311 => tr(523, "Paq cannot do that yet"),
        -312 => tr(524, "an index is not valid"),
        _ => return None,
    })
}

impl core::fmt::Display for Fallo {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Fallo::Disco(e, r) => f.write_str(&trf(525, "cannot do it with {} (disk error {})", &[r, e])),
            Fallo::Ocupado(r) => f.write_str(&trf(526, "another Paq is working on {}; wait until it finishes", &[r])),
            Fallo::Firma(q) => f.write_str(&trf(527, "the signature of {} is not valid: nothing is touched", &[q])),
            Fallo::Huella(q) => f.write_str(&trf(528, "{} is not the package the index says (it was changed): nothing is touched", &[q])),
            Fallo::Paquete(n, por) => f.write_str(&trf(529, "package {} is not installed: {}", &[n, por])),
            Fallo::Plan(l) => {
                f.write_str(tr(530, "cannot be done: "))?;
                for (i, x) in l.iter().enumerate() {
                    if i > 0 {
                        f.write_str("; ")?;
                    }
                    f.write_str(x)?;
                }
                Ok(())
            }
            Fallo::NoEsta(n) => f.write_str(&trf(531, "there is no package {} in the repositories", &[n])),
            Fallo::PlanViejo(q) => f.write_str(&trf(532, "what is installed changed since the plan was made ({}): ask again", &[q])),
            Fallo::Lleno(q) => f.write_str(&trf(533, "it does not fit: {}", &[q])),
            Fallo::Danado(q) => f.write_str(&trf(534, "the Paq data is damaged: {}", &[q])),
            Fallo::AunNo(q) => f.write_str(&trf(535, "Paq cannot {} yet", &[q])),
            Fallo::Indice(q) => write!(f, "{q}"),
        }
    }
}
