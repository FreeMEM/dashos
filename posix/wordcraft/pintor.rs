// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. If a copy of the MPL was not
// distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! R7 (docs/RUST_STD_LOOP.md): el `Painter` de egui-wgpu, dibujando por CPU. Toma el sitio de `egui-wgpu/src/winit.rs`
//! con las mismas funciones públicas que usa eframe, así que un programa de eframe se compila sin tocarlo: egui da los
//! triángulos, `egui_software_backend` los dibuja y softbuffer los lleva a la ventana por memoria compartida.
//!
//! No hay adaptador ni dispositivo de wgpu: `render_state` contesta `None`, que eframe y los programas ya contemplan (es
//! lo que pasa con glow). No vale para quien dibuje con sus propios `PaintCallback` de wgpu.

use crate::{RenderState, RendererOptions, SurfaceConfig, WgpuConfiguration, WgpuError};
use core::num::NonZeroU32;
use egui::{ColorImage, Context, ViewportId, ViewportIdMap, ViewportIdSet};
use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};
use std::sync::Arc;
use winit::window::Window;

/// El lado mayor de una textura. Lo usa egui para su tabla de letras.
const LADO_TEXTURA: usize = 8192;

type Pantalla = Box<dyn wgpu::wgt::WgpuHasDisplayHandle>;

struct Superficie {
    superficie: softbuffer::Surface<Pantalla, Arc<Window>>,
    tam: (NonZeroU32, NonZeroU32),
}

/// Lo que hace falta para dibujar egui en ventanas de winit. Todas las ventanas comparten el mismo.
pub struct Painter {
    config: WgpuConfiguration,
    /// Hasta la primera ventana. eframe la pone en la configuración antes de crear el `Painter`.
    contexto: Option<softbuffer::Context<Pantalla>>,
    dibujo: EguiSoftwareRender,
    superficies: ViewportIdMap<Superficie>,
    transparente: bool,
    transparentes: ViewportIdMap<bool>,
}

fn sin_superficie(que: &str, e: &dyn core::fmt::Display) -> WgpuError {
    log::error!("pintor por CPU: {que}: {e}");
    WgpuError::NoSurfaceFormatsAvailable
}

/// La pide `RenderState::create`, que aquí no se llama nunca.
#[allow(clippy::unused_async)]
pub async fn catch_errors<T>(_device: &wgpu::Device, f: impl FnOnce() -> T) -> Result<T, wgpu::Error> {
    Ok(f())
}

impl Painter {
    #[allow(clippy::unused_async)]
    pub async fn new(
        _context: Context,
        config: WgpuConfiguration,
        support_transparent_backbuffer: bool,
        _options: RendererOptions,
    ) -> Self {
        let contexto = match &config.wgpu_setup {
            crate::WgpuSetup::CreateNew(nuevo) => nuevo.display_handle.as_ref().map(|p| (**p).clone_for_wgpu()),
            crate::WgpuSetup::Existing(_) => None,
        }
        .and_then(|p| {
            softbuffer::Context::new(p)
                .map_err(|e| log::error!("pintor por CPU: softbuffer::Context: {e}"))
                .ok()
        });
        log::info!("graphics: egui drawn by the processor (egui_software_backend, softbuffer)");
        Self {
            config,
            contexto,
            dibujo: EguiSoftwareRender::new(ColorFieldOrder::Bgra),
            superficies: Default::default(),
            transparente: support_transparent_backbuffer,
            transparentes: Default::default(),
        }
    }

    /// softbuffer no lleva transparencia: se apunta para contestarla, y la ventana sale opaca.
    pub fn set_viewport_transparent(&mut self, viewport_id: ViewportId, transparent: Option<bool>) {
        match transparent {
            Some(t) if t != self.transparente => {
                self.transparentes.insert(viewport_id, t);
            }
            _ => {
                self.transparentes.remove(&viewport_id);
            }
        }
    }

    pub fn has_surface(&self, viewport_id: ViewportId) -> bool {
        self.superficies.contains_key(&viewport_id)
    }

    pub fn viewport_transparent(&self, viewport_id: ViewportId) -> bool {
        self.transparentes.get(&viewport_id).copied().unwrap_or(self.transparente)
    }

    pub fn render_state(&self) -> Option<RenderState> {
        None
    }

    pub fn surface_config(&self) -> SurfaceConfig {
        self.config.surface
    }

    pub fn set_surface_config(&mut self, surface_config: SurfaceConfig) {
        self.config.surface = surface_config;
    }

    #[allow(clippy::unused_async)]
    pub async fn set_window(&mut self, viewport_id: ViewportId, window: Option<Arc<Window>>) -> Result<(), WgpuError> {
        let Some(window) = window else {
            self.superficies.clear();
            return Ok(());
        };
        if self.superficies.contains_key(&viewport_id) {
            return Ok(());
        }
        let Some(contexto) = &self.contexto else {
            return Err(sin_superficie("ventana", &"no hay conexión con el compositor"));
        };
        let superficie = softbuffer::Surface::new(contexto, window).map_err(|e| sin_superficie("softbuffer::Surface", &e))?;
        self.superficies.insert(viewport_id, Superficie { superficie, tam: (NonZeroU32::MIN, NonZeroU32::MIN) });
        Ok(())
    }

    #[allow(clippy::unused_async)]
    pub async fn init_render_state_without_surface(
        &mut self,
        _target_format: fn(&wgpu::AdapterInfo) -> wgpu::TextureFormat,
    ) -> Result<(), WgpuError> {
        Ok(())
    }

    pub async fn set_window_checked(&mut self, viewport_id: ViewportId, window: Arc<Window>) -> Result<(), WgpuError> {
        self.set_window(viewport_id, Some(window)).await
    }

    #[allow(clippy::unused_self)]
    pub fn max_texture_side(&self) -> Option<usize> {
        Some(LADO_TEXTURA)
    }

    /// El tamaño se mira en cada cuadro.
    pub fn on_window_resize_state_change(&mut self, _viewport_id: ViewportId, _resizing: bool) {}

    pub fn on_window_resized(&mut self, _viewport_id: ViewportId, _ancho: NonZeroU32, _alto: NonZeroU32) {}

    /// Dibuja un cuadro. `None` si no se ha enseñado nada.
    #[allow(clippy::too_many_arguments)]
    pub fn paint_and_update_textures(
        &mut self,
        viewport_id: ViewportId,
        pixels_per_point: f32,
        clear_color: [f32; 4],
        clipped_primitives: &[epaint::ClippedPrimitive],
        textures_delta: &mut epaint::textures::TexturesDelta,
        capture_data: Vec<egui::ScreenshotCallback>,
        window: &Arc<Window>,
    ) -> Option<f32> {
        let s = self.superficies.get_mut(&viewport_id)?;
        let tam = window.inner_size();
        let tam = (NonZeroU32::new(tam.width)?, NonZeroU32::new(tam.height)?);
        if s.tam != tam {
            s.superficie.resize(tam.0, tam.1).map_err(|e| log::error!("pintor por CPU: resize: {e}")).ok()?;
            s.tam = tam;
        }
        let mut buf = s.superficie.buffer_mut().map_err(|e| log::error!("pintor por CPU: buffer_mut: {e}")).ok()?;
        let c = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
        buf.fill(c(clear_color[0]) << 16 | c(clear_color[1]) << 8 | c(clear_color[2]));
        let (ancho, alto) = (tam.0.get() as usize, tam.1.get() as usize);
        let mut destino = BufferMutRef::new(bytemuck::cast_slice_mut(&mut buf), ancho, alto);
        self.dibujo.render(&mut destino, clipped_primitives, textures_delta, pixels_per_point);
        textures_delta.set.clear();
        textures_delta.free.clear();
        if !capture_data.is_empty() {
            let rgb: Vec<u8> = buf.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
            let imagen = Arc::new(ColorImage::from_rgb([ancho, alto], &rgb));
            for pedida in capture_data {
                pedida.complete(Arc::clone(&imagen));
            }
        }
        window.pre_present_notify();
        buf.present().map_err(|e| log::error!("pintor por CPU: present: {e}")).ok()?;
        Some(0.0)
    }

    pub fn gc_viewports(&mut self, active_viewports: &ViewportIdSet) {
        self.superficies.retain(|id, _| active_viewports.contains(id));
        self.transparentes.retain(|id, _| active_viewports.contains(id));
    }

    pub fn destroy(&mut self) {
        self.superficies.clear();
    }
}
