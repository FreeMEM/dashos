//! La cadena de entrada de input.device: los eventos del compositor como `struct InputEvent` para los manejadores
//! que ponen los programas (`IND_ADDHANDLER`; ProTracker 4.1 lee así el ratón y el teclado).
//!
//! Escrito de los autodocs de input.device, `devices/inputevent.h` y el RKRM (Devices, "Input Device"). Sin código de
//! nadie.
//!
//! Con algún manejador puesto, la caja pide a intuition que retenga los eventos del compositor (`retener_entrada`) en
//! vez de atenderlos en el acto. Luego, con la pila de una tarea (como BOOPSI), los toma (`tomar_entrada`), los pasa a
//! los manejadores como una lista de `InputEvent` (`como_input_event`) y devuelve a intuition los que dejaron pasar
//! (`atender_entrada`). Sin manejadores, todo sigue como antes.
//!
//! El ratón va como `IECLASS_RAWMOUSE`: los botones, con su código (`IECODE_LBUTTON`..., con `IECODE_UP_PREFIX` al
//! soltar) y el movimiento con `IECODE_NOBUTTON` y lo que se movió (`ie_X`, `ie_Y`, con `IEQUALIFIER_RELATIVEMOUSE`)
//! desde donde estuvo por última vez en esa superficie, o desde su (0, 0) la primera vez: los programas que llevan su
//! propio puntero sumando lo que se mueve (ProTracker 4.1, desde el (0, 0) de su pantalla) lo tienen donde el de verdad. Las teclas, como `IECLASS_RAWKEY` con su código crudo del
//! Amiga (`$80` al soltar). Los calificadores, los de ese momento (teclas y botones).

use alloc::vec::Vec;

use caja_exec::{Exec, Memoria};

use crate::compositor::Evento;
use crate::estructuras::ie;
use crate::teclado::{self, Calificadores};
use crate::{CajaGrafica, Compositor, Superficie};

/// `ie_Class` (`devices/inputevent.h`).
pub const IECLASS_RAWKEY: u8 = 0x01;
pub const IECLASS_RAWMOUSE: u8 = 0x02;
/// `IEQUALIFIER_RELATIVEMOUSE`: `ie_X` e `ie_Y` son lo que se movió.
pub const RELATIVEMOUSE: u16 = 0x8000;

/// Un evento para la cadena de entrada (los campos de `struct InputEvent` que se rellenan).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventoEntrada {
    pub clase: u8,
    pub codigo: u16,
    pub calif: u16,
    pub x: i16,
    pub y: i16,
}

#[derive(Default)]
pub(crate) struct Estado {
    /// Si se retienen los eventos del compositor (hay manejadores) y los retenidos.
    pub retener: bool,
    pub retenidos: Vec<(Superficie, Evento)>,
    /// Dónde estuvo el ratón por última vez en cada superficie, y los calificadores, para la cadena.
    raton: alloc::collections::BTreeMap<Superficie, (i32, i32)>,
    calif: Calificadores,
    /// Los botones del ratón tal como están (`botones_raton`), los coma o no un manejador.
    botones: Calificadores,
}

impl<C: Compositor> CajaGrafica<C> {
    /// Con `si`, los eventos del compositor esperan en `tomar_entrada` en vez de atenderse en el acto (la caja lo pide
    /// mientras haya manejadores de input.device). Al quitarlo, lo retenido se atiende.
    pub fn retener_entrada<M: Memoria>(&mut self, ex: &mut Exec<M>, si: bool) {
        self.entrada.retener = si;
        if !si && !self.entrada.retenidos.is_empty() {
            let v = core::mem::take(&mut self.entrada.retenidos);
            self.atender_entrada(ex, v);
        }
    }

    /// Los botones del ratón que están pulsados ahora (`IEQUALIFIER_LEFTBUTTON`, `RBUTTON`, `MIDBUTTON`), tal como
    /// llegan del compositor, aunque un manejador de input.device se haya comido el evento: para los programas que los
    /// leen del hardware (CIA-A, `POTGOR`; ProTracker 4.1), por los chips del modo mixto.
    pub fn botones_raton(&self) -> u16 {
        self.entrada.botones.bits & (ie::LEFTBUTTON | ie::RBUTTON | ie::MIDBUTTON)
    }

    /// Apunta los botones de estos eventos del compositor (`botones_raton`).
    pub(crate) fn apuntar_botones(&mut self, eventos: &[(Superficie, Evento)]) {
        for (_, e) in eventos {
            if let Evento::Boton { boton, pulsado } = *e {
                self.entrada.botones.boton(boton, pulsado);
            }
        }
    }

    /// Si hay eventos retenidos para la cadena de entrada.
    pub fn entrada_pendiente(&self) -> bool {
        !self.entrada.retenidos.is_empty()
    }

    /// Los eventos retenidos (y ya no lo están).
    pub fn tomar_entrada(&mut self) -> Vec<(Superficie, Evento)> {
        core::mem::take(&mut self.entrada.retenidos)
    }

    /// Lo que va en la cadena de entrada de cada evento, en orden (`None`: no es del ratón ni del teclado, o una tecla
    /// sin código del Amiga). Apunta dónde queda el ratón y los calificadores.
    pub fn como_input_event(&mut self, eventos: &[(Superficie, Evento)]) -> Vec<Option<EventoEntrada>> {
        let mut v = Vec::with_capacity(eventos.len());
        for (s, e) in eventos {
            let st = &mut self.entrada;
            let r = match *e {
                Evento::Raton { x, y } => {
                    let (x0, y0) = st.raton.get(s).copied().unwrap_or((0, 0));
                    let (dx, dy) = (x - x0, y - y0);
                    if st.raton.len() >= 1024 && !st.raton.contains_key(s) {
                        st.raton.clear();
                    }
                    st.raton.insert(*s, (x, y));
                    Some(EventoEntrada {
                        clase: IECLASS_RAWMOUSE,
                        codigo: ie::IECODE_NOBUTTON,
                        calif: st.calif.bits | RELATIVEMOUSE,
                        x: dx.clamp(i16::MIN as i32, i16::MAX as i32) as i16,
                        y: dy.clamp(i16::MIN as i32, i16::MAX as i32) as i16,
                    })
                }
                Evento::Boton { boton, pulsado } => {
                    let codigo = match boton {
                        crate::compositor::BTN_LEFT => Some(ie::IECODE_LBUTTON),
                        crate::compositor::BTN_RIGHT => Some(ie::IECODE_RBUTTON),
                        crate::compositor::BTN_MIDDLE => Some(ie::IECODE_MBUTTON),
                        _ => None,
                    };
                    st.calif.boton(boton, pulsado);
                    codigo.map(|c| EventoEntrada {
                        clase: IECLASS_RAWMOUSE,
                        codigo: if pulsado { c } else { c | ie::IECODE_UP_PREFIX },
                        calif: st.calif.bits | RELATIVEMOUSE,
                        x: 0,
                        y: 0,
                    })
                }
                Evento::Tecla { codigo, pulsada, repeticion, .. } => {
                    st.calif.tecla(codigo, pulsada);
                    teclado::crudo(codigo).map(|(c, numerico)| {
                        let mut q = st.calif.bits;
                        if numerico {
                            q |= ie::NUMERICPAD;
                        }
                        if repeticion {
                            q |= ie::REPEAT;
                        }
                        EventoEntrada {
                            clase: IECLASS_RAWKEY,
                            codigo: if pulsada { c as u16 } else { c as u16 | ie::IECODE_UP_PREFIX },
                            calif: q,
                            x: 0,
                            y: 0,
                        }
                    })
                }
                _ => None,
            };
            v.push(r);
        }
        v
    }

    /// Atiende estos eventos (los que dejó pasar la cadena de entrada), como `atender` los del compositor.
    pub fn atender_entrada<M: Memoria>(&mut self, ex: &mut Exec<M>, eventos: Vec<(Superficie, Evento)>) {
        for (s, e) in eventos {
            if let Err(f) = self.evento(ex, s, e) {
                self.avisar(ex, "(evento)", f);
            }
        }
        self.presentar(ex);
    }
}
