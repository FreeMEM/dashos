//! virtio-sound (virtio 1.2, §5.14), solo la salida: un flujo PCM que va al servicio de sonido de DashOS por un
//! `ExtremoSonido` (todo es una caja, tarea 4; diseño en `docs/diseño/S19-sonido.md`, "La caja Linux": cada flujo de
//! virtio-sound es un flujo del servicio, y dentro Linux usa su PipeWire de siempre por ALSA).
//!
//! Sin jacks ni mapas de canales; la cola de eventos se deja como está (el invitado le da búferes y no se usan) y la de
//! captura no se atiende (no hay flujos de entrada). Los búferes de la cola de salida se quedan aquí hasta que lo suyo
//! ha sonado (el extremo lo ha consumido), como pide §5.14.6.8: así el invitado avanza al ritmo al que el servicio
//! toca, sin reloj propio. Devolverlos en cuanto caben no vale: el invitado ve su búfer vacío de golpe y lo toma por un
//! fallo de ritmo (ALSA para el flujo).
//!
//! Lo de cada búfer se lee de la memoria del invitado lo más tarde posible, como lee una tarjeta por DMA: solo se
//! adelanta al extremo `ADELANTO_MS` de sonido. El invitado da los períodos al aparato antes de llenarlos, y quien
//! escribe en el búfer de ALSA justo a tiempo (PipeWire) los llena después: leídos al llegar, sonaban ceros. Al sondear
//! se escribe lo que toque y se devuelve lo que ya sonó (el lado de DashOS patea a la vCPU mientras haya búferes
//! esperando).

use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::vec::Vec;

use super::cola::{Cadena, ColaPartida};
use super::consola::copiar_config;
use super::{AparatoVirtio, ErrorVirtio};
use crate::memoria::MemoriaInvitado;

pub const ID_SONIDO: u32 = 25;

const COLA_CONTROL: u16 = 0;
const COLA_EVENTOS: u16 = 1;
const COLA_SALIDA: u16 = 2;
const COLA_ENTRADA: u16 = 3;

// Órdenes de la cola de control (§5.14.6).
pub const R_JACK_INFO: u32 = 1;
pub const R_PCM_INFO: u32 = 0x0100;
pub const R_PCM_SET_PARAMS: u32 = 0x0101;
pub const R_PCM_PREPARE: u32 = 0x0102;
pub const R_PCM_RELEASE: u32 = 0x0103;
pub const R_PCM_START: u32 = 0x0104;
pub const R_PCM_STOP: u32 = 0x0105;
pub const R_CHMAP_INFO: u32 = 0x0200;

// Respuestas.
pub const S_OK: u32 = 0x8000;
pub const S_BAD_MSG: u32 = 0x8001;
pub const S_NOT_SUPP: u32 = 0x8002;

/// Formatos (el número de su bit en `formats`).
pub const FMT_S16: u8 = 5;
pub const FMT_S32: u8 = 17;
pub const FMT_FLOAT: u8 = 19;
/// Frecuencias (el número de su bit en `rates`).
pub const RATE_44100: u8 = 6;
pub const RATE_48000: u8 = 7;
/// Sentido de un flujo.
pub const SALIDA: u8 = 0;

/// Lo que mide un `virtio_snd_pcm_info`.
const LARGO_PCM_INFO: usize = 32;
/// Lo más que se lee de un búfer de salida de una vez, y lo más que puede esperar en búferes.
const TROZO: usize = 4096;
const MAX_ESPERANDO: usize = 1 << 20;
/// Cuánto sonido se adelanta al extremo (lo escrito que aún no ha sonado), en milisegundos.
const ADELANTO_MS: usize = 15;

/// Lo que hace DashOS con el sonido del invitado.
pub trait ExtremoSonido {
    /// El invitado prepara el flujo: canales, formato (`FMT_*`) y frecuencia en Hz. Verdad si se puede tocar así.
    fn abrir(&mut self, canales: u8, formato: u8, hz: u32) -> bool;
    /// Escribe lo que quepa de `datos` (muestras en el formato abierto); devuelve cuánto.
    fn escribir(&mut self, datos: &[u8]) -> usize;
    /// Los bytes ya consumidos (los que han sonado o están sonando) desde `abrir`.
    fn consumido(&mut self) -> u64;
    /// Si hay búferes del invitado esperando a que quepan (para que DashOS sepa cuándo patear a la vCPU).
    fn esperando(&mut self, _si: bool) {}
    /// El invitado para el flujo (puede volver a empezar sin preparar otra vez).
    fn parar(&mut self) {}
    /// El invitado suelta el flujo.
    fn cerrar(&mut self) {}
}

/// Un búfer de salida del invitado: su cadena, cuántas muestras trae (en bytes, tras la cabecera), cuántas se han
/// escrito ya en el extremo y, cuando está entero, hasta qué byte del flujo llega (vuelve al invitado cuando el extremo
/// ha consumido hasta ahí).
struct Pendiente {
    cadena: Cadena,
    largo: usize,
    hecho: usize,
    fin: Option<u64>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Estado {
    Suelto,
    ConParametros,
    Preparado,
    Tocando,
}

pub struct Sonido {
    extremo: Box<dyn ExtremoSonido>,
    /// Canales, formato y frecuencia (`RATE_*`) que dijo el invitado.
    parametros: Option<(u8, u8, u8)>,
    estado: Estado,
    pendientes: VecDeque<Pendiente>,
    esperando_bytes: usize,
    /// Los bytes escritos en el extremo desde `abrir`.
    escritos: u64,
    /// Lo más que se adelanta al extremo, en bytes (`ADELANTO_MS` con los parámetros del flujo).
    adelanto: usize,
    trozo: Vec<u8>,
}

/// Los bytes de una muestra de un canal.
fn bytes_muestra(formato: u8) -> usize {
    if formato == FMT_S16 { 2 } else { 4 }
}

fn hz(rate: u8) -> Option<u32> {
    match rate {
        RATE_44100 => Some(44100),
        RATE_48000 => Some(48000),
        _ => None,
    }
}

impl Sonido {
    pub fn nuevo(extremo: Box<dyn ExtremoSonido>) -> Self {
        Self {
            extremo,
            parametros: None,
            estado: Estado::Suelto,
            pendientes: VecDeque::new(),
            esperando_bytes: 0,
            escritos: 0,
            adelanto: 0,
            trozo: alloc::vec![0; TROZO],
        }
    }

    /// La respuesta a una orden de control (lo que se escribe en la parte escribible de su cadena).
    fn control(&mut self, peticion: &[u8]) -> Vec<u8> {
        let u32_en = |i: usize| peticion.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        let estado = |s: u32| s.to_le_bytes().to_vec();
        let Some(orden) = u32_en(0) else { return estado(S_BAD_MSG) };
        match orden {
            R_PCM_INFO => {
                let (Some(desde), Some(cuantos), Some(largo)) = (u32_en(4), u32_en(8), u32_en(12)) else { return estado(S_BAD_MSG) };
                if desde.checked_add(cuantos).is_none_or(|h| h > 1) || (largo as usize) < LARGO_PCM_INFO {
                    return estado(S_BAD_MSG);
                }
                let mut r = estado(S_OK);
                for _ in 0..cuantos {
                    let mut info = [0u8; LARGO_PCM_INFO];
                    // hda_fn_nid (0), features (0), formats, rates, sentido, canales mínimos y máximos.
                    let formatos: u64 = (1 << FMT_S16) | (1 << FMT_S32) | (1 << FMT_FLOAT);
                    let frecuencias: u64 = (1 << RATE_44100) | (1 << RATE_48000);
                    info[8..16].copy_from_slice(&formatos.to_le_bytes());
                    info[16..24].copy_from_slice(&frecuencias.to_le_bytes());
                    info[24] = SALIDA;
                    info[25] = 1;
                    info[26] = 2;
                    r.extend_from_slice(&info);
                    r.resize(r.len() + largo as usize - LARGO_PCM_INFO, 0);
                }
                r
            }
            R_PCM_SET_PARAMS => {
                let (Some(flujo), Some(p)) = (u32_en(4), peticion.get(20..24)) else { return estado(S_BAD_MSG) };
                let (canales, formato, rate) = (p[0], p[1], p[2]);
                if flujo != 0 || !(1..=2).contains(&canales) || ![FMT_S16, FMT_S32, FMT_FLOAT].contains(&formato) || hz(rate).is_none() {
                    return estado(S_NOT_SUPP);
                }
                if matches!(self.estado, Estado::Tocando) {
                    return estado(S_BAD_MSG);
                }
                self.parametros = Some((canales, formato, rate));
                self.estado = Estado::ConParametros;
                estado(S_OK)
            }
            R_PCM_PREPARE | R_PCM_START | R_PCM_STOP | R_PCM_RELEASE => {
                if u32_en(4) != Some(0) {
                    return estado(S_BAD_MSG);
                }
                // Tras soltar se puede preparar otra vez con los mismos parámetros (§5.14.6.6.1).
                match (orden, self.estado, self.parametros) {
                    (_, _, None) => estado(S_BAD_MSG),
                    (R_PCM_PREPARE, Estado::Tocando, _) => estado(S_BAD_MSG),
                    (R_PCM_PREPARE, _, Some((c, f, r))) => {
                        let hz = hz(r).unwrap_or(48000);
                        if self.extremo.abrir(c, f, hz) {
                            self.estado = Estado::Preparado;
                            self.escritos = 0;
                            let cuadro = c as usize * bytes_muestra(f);
                            self.adelanto = (hz as usize * ADELANTO_MS / 1000 * cuadro).max(cuadro);
                            // Lo que esperaba de antes ya no se tocará: cuenta como escrito y sonado.
                            for p in self.pendientes.iter_mut() {
                                self.esperando_bytes -= p.largo - p.hecho;
                                p.hecho = p.largo;
                                p.fin = Some(0);
                            }
                            estado(S_OK)
                        } else {
                            estado(S_NOT_SUPP)
                        }
                    }
                    (R_PCM_START, Estado::Preparado, _) => {
                        self.estado = Estado::Tocando;
                        estado(S_OK)
                    }
                    (R_PCM_STOP, Estado::Tocando, _) => {
                        self.estado = Estado::Preparado;
                        self.extremo.parar();
                        estado(S_OK)
                    }
                    (R_PCM_RELEASE, Estado::Preparado | Estado::ConParametros, _) => {
                        self.estado = Estado::Suelto;
                        self.extremo.cerrar();
                        estado(S_OK)
                    }
                    _ => estado(S_BAD_MSG),
                }
            }
            R_JACK_INFO | R_CHMAP_INFO => estado(S_NOT_SUPP),
            _ => estado(S_NOT_SUPP),
        }
    }

    fn atender_control(&mut self, colas: &mut [ColaPartida], mem: &mut dyn MemoriaInvitado) -> Result<bool, ErrorVirtio> {
        let mut usados = false;
        let cola = &mut colas[COLA_CONTROL as usize];
        for _ in 0..cola.tam {
            let Some(c) = cola.siguiente(mem)? else { break };
            let mut peticion = [0u8; 64];
            let n = c.lector().leer(mem, &mut peticion)?;
            let r = self.control(&peticion[..n]);
            let escritos = c.escritor().escribir(mem, &r)?;
            cola.devolver(mem, c.cabeza, escritos as u32)?;
            usados = true;
        }
        Ok(usados && cola.quiere_aviso(mem)?)
    }

    /// Recoge los búferes nuevos de la cola de salida (su flujo y sus muestras).
    fn recoger(&mut self, colas: &mut [ColaPartida], mem: &mut dyn MemoriaInvitado) -> Result<bool, ErrorVirtio> {
        let mut usados = false;
        let cola = &mut colas[COLA_SALIDA as usize];
        for _ in 0..cola.tam {
            let Some(c) = cola.siguiente(mem)? else { break };
            let mut cab = [0u8; 4];
            let n = c.lector().leer(mem, &mut cab)?;
            let largo = c.bytes_lectura().saturating_sub(4) as usize;
            let vale = n == 4 && u32::from_le_bytes(cab) == 0 && matches!(self.estado, Estado::Tocando | Estado::Preparado);
            if !vale || self.esperando_bytes + largo > MAX_ESPERANDO {
                // Un búfer de otro flujo, fuera de tiempo o de más: se devuelve sin tocar, con error.
                let mut st = [0u8; 8];
                st[0..4].copy_from_slice(&S_BAD_MSG.to_le_bytes());
                let escritos = c.escritor().escribir(mem, &st)?;
                cola.devolver(mem, c.cabeza, escritos as u32)?;
                usados = true;
                continue;
            }
            // Las muestras se leen al tocarlas (`tocar`), no ahora.
            self.esperando_bytes += largo;
            self.pendientes.push_back(Pendiente { cadena: c, largo, hecho: 0, fin: None });
        }
        Ok(usados && cola.quiere_aviso(mem)?)
    }

    /// Pasa al extremo lo que quepa de lo que espera, y devuelve los búferes que ya han sonado.
    fn tocar(&mut self, colas: &mut [ColaPartida], mem: &mut dyn MemoriaInvitado) -> Result<bool, ErrorVirtio> {
        let mut usados = false;
        if self.estado == Estado::Tocando {
            let sin_sonar = self.escritos.saturating_sub(self.extremo.consumido()) as usize;
            let mut margen = self.adelanto.saturating_sub(sin_sonar);
            for p in self.pendientes.iter_mut() {
                while p.hecho < p.largo && margen > 0 {
                    let quiero = (p.largo - p.hecho).min(margen).min(TROZO);
                    let mut lec = p.cadena.lector();
                    lec.saltar(4 + p.hecho as u64);
                    let n = lec.leer(mem, &mut self.trozo[..quiero])?;
                    if n == 0 {
                        // La cadena traía menos de lo que decía: se da por acabada.
                        self.esperando_bytes -= p.largo - p.hecho;
                        p.largo = p.hecho;
                        break;
                    }
                    let e = self.extremo.escribir(&self.trozo[..n]).min(n);
                    p.hecho += e;
                    self.esperando_bytes -= e;
                    self.escritos += e as u64;
                    margen -= e;
                    if e < n {
                        margen = 0;
                    }
                }
                if p.hecho < p.largo {
                    break;
                }
                p.fin.get_or_insert(self.escritos);
            }
        }
        let consumido = self.extremo.consumido();
        while let Some(p) = self.pendientes.front() {
            if p.fin.is_none_or(|f| f > consumido) {
                break;
            }
            let p = self.pendientes.pop_front().unwrap();
            let mut st = [0u8; 8];
            st[0..4].copy_from_slice(&S_OK.to_le_bytes());
            let escritos = p.cadena.escritor().escribir(mem, &st)?;
            colas[COLA_SALIDA as usize].devolver(mem, p.cadena.cabeza, escritos as u32)?;
            usados = true;
        }
        self.extremo.esperando(!self.pendientes.is_empty());
        Ok(usados && colas[COLA_SALIDA as usize].quiere_aviso(mem)?)
    }

    /// Devuelve todos los búferes que esperan (al soltar o reiniciar), como tocados.
    fn devolver_todo(&mut self, colas: &mut [ColaPartida], mem: &mut dyn MemoriaInvitado) -> Result<bool, ErrorVirtio> {
        let mut usados = false;
        while let Some(p) = self.pendientes.pop_front() {
            let mut st = [0u8; 8];
            st[0..4].copy_from_slice(&S_OK.to_le_bytes());
            let escritos = p.cadena.escritor().escribir(mem, &st)?;
            colas[COLA_SALIDA as usize].devolver(mem, p.cadena.cabeza, escritos as u32)?;
            usados = true;
        }
        self.esperando_bytes = 0;
        self.extremo.esperando(false);
        Ok(usados && colas[COLA_SALIDA as usize].quiere_aviso(mem)?)
    }
}

impl AparatoVirtio for Sonido {
    fn tipo(&self) -> u32 {
        ID_SONIDO
    }

    fn caracteristicas(&self) -> u64 {
        0
    }

    fn colas_max(&self) -> &[u16] {
        &[64, 64, 256, 64]
    }

    fn leer_config(&self, desp: u64, datos: &mut [u8]) {
        // jacks, streams y chmaps.
        let mut c = [0u8; 12];
        c[4..8].copy_from_slice(&1u32.to_le_bytes());
        copiar_config(&c, desp, datos);
    }

    fn reiniciar(&mut self) {
        // Las cadenas que esperaban ya no valen (el invitado reinició sus colas): se olvidan.
        self.pendientes.clear();
        self.esperando_bytes = 0;
        if self.estado != Estado::Suelto {
            self.extremo.cerrar();
        }
        self.estado = Estado::Suelto;
        self.parametros = None;
        self.extremo.esperando(false);
    }

    fn atender(&mut self, cola: u16, colas: &mut [ColaPartida], mem: &mut dyn MemoriaInvitado) -> Result<bool, ErrorVirtio> {
        match cola {
            COLA_CONTROL => {
                let antes = self.estado;
                let mut aviso = self.atender_control(colas, mem)?;
                if antes != Estado::Suelto && self.estado == Estado::Suelto {
                    aviso |= self.devolver_todo(colas, mem)?;
                } else if self.estado == Estado::Tocando {
                    aviso |= self.tocar(colas, mem)?;
                }
                Ok(aviso)
            }
            COLA_SALIDA => {
                let a = self.recoger(colas, mem)?;
                let b = self.tocar(colas, mem)?;
                Ok(a || b)
            }
            COLA_EVENTOS | COLA_ENTRADA => Ok(false),
            _ => Ok(false),
        }
    }

    fn sondear(&mut self, colas: &mut [ColaPartida], mem: &mut dyn MemoriaInvitado) -> Result<bool, ErrorVirtio> {
        if self.pendientes.is_empty() || colas.get(COLA_SALIDA as usize).is_none_or(|c| !c.lista) {
            return Ok(false);
        }
        self.tocar(colas, mem)
    }
}
