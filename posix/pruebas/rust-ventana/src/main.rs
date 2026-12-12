//! R6 (docs/RUST_STD_LOOP.md): una ventana de egui en el escritorio de DashOS. winit habla Wayland con el compositor,
//! softbuffer le da un búfer de memoria compartida y egui_software_backend dibuja en él por CPU. Dice por la salida
//! estándar cada paso (lo mira la prueba) y se cierra sola tras unos cuadros si se le pasa `--cuadros N`.

use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::Instant;

use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, OwnedDisplayHandle};
use winit::window::{Window, WindowId};

struct Ventana {
    window: Rc<Window>,
    surface: softbuffer::Surface<OwnedDisplayHandle, Rc<Window>>,
    egui_winit: egui_winit::State,
}

struct App {
    contexto: softbuffer::Context<OwnedDisplayHandle>,
    ctx: egui::Context,
    dibujo: EguiSoftwareRender,
    ventana: Option<Ventana>,
    cuadros: u32,
    tope: Option<u32>,
    clics: u32,
    texto: String,
    inicio: Instant,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.ventana.is_some() {
            return;
        }
        let atributos = Window::default_attributes()
            .with_inner_size(winit::dpi::LogicalSize::new(480.0, 320.0))
            .with_title("Rust en DashOS");
        let window = Rc::new(el.create_window(atributos).expect("create_window"));
        println!("rust-ventana: ventana creada");
        let surface = softbuffer::Surface::new(&self.contexto, window.clone()).expect("softbuffer::Surface");
        let egui_winit =
            egui_winit::State::new(self.ctx.clone(), egui::ViewportId::ROOT, &window, Some(window.scale_factor() as f32), None, None);
        window.request_redraw();
        self.ventana = Some(Ventana { window, surface, egui_winit });
    }

    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, ev: WindowEvent) {
        let Some(v) = self.ventana.as_mut() else { return };
        if id != v.window.id() {
            return;
        }
        if v.egui_winit.on_window_event(&v.window, &ev).repaint {
            v.window.request_redraw();
        }
        match ev {
            WindowEvent::CloseRequested => {
                println!("rust-ventana: el compositor la cierra");
                el.exit();
            }
            WindowEvent::RedrawRequested => {
                let tam = v.window.inner_size();
                let (ancho, alto) = (tam.width.max(1), tam.height.max(1));
                v.surface.resize(NonZeroU32::new(ancho).unwrap(), NonZeroU32::new(alto).unwrap()).expect("resize");
                let entrada = v.egui_winit.take_egui_input(&v.window);
                let (clics, texto) = (&mut self.clics, &mut self.texto);
                let salida = self.ctx.run_ui(entrada, |ui| {
                    egui::CentralPanel::default().show_inside(ui, |ui| {
                        ui.heading("Rust con std en DashOS");
                        ui.label("winit + softbuffer + egui, dibujado por CPU");
                        if ui.button(format!("Pulsado {clics} veces")).clicked() {
                            *clics += 1;
                            println!("rust-ventana: botón pulsado ({clics})");
                        }
                        ui.text_edit_singleline(texto);
                    });
                });
                v.egui_winit.handle_platform_output(&v.window, salida.platform_output);
                let primitivas = self.ctx.tessellate(salida.shapes, salida.pixels_per_point);
                let mut buf = v.surface.buffer_mut().expect("buffer_mut");
                buf.fill(0);
                let mut r = BufferMutRef::new(bytemuck::cast_slice_mut(&mut buf), ancho as usize, alto as usize);
                self.dibujo.render(&mut r, &primitivas, &salida.textures_delta, salida.pixels_per_point);
                buf.present().expect("present");
                self.cuadros += 1;
                if self.cuadros == 1 {
                    println!("rust-ventana: primer cuadro de {ancho}x{alto} en {} ms", self.inicio.elapsed().as_millis());
                }
                if self.tope.is_some_and(|t| self.cuadros >= t) {
                    println!("rust-ventana: {} cuadros, adiós", self.cuadros);
                    el.exit();
                } else if self.tope.is_some() {
                    v.window.request_redraw();
                }
            }
            _ => {}
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let tope = args.iter().position(|a| a == "--cuadros").and_then(|i| args.get(i + 1)).and_then(|n| n.parse().ok());
    let inicio = Instant::now();
    let el = EventLoop::new().expect("EventLoop::new");
    el.set_control_flow(ControlFlow::Wait);
    println!("rust-ventana: conectado al compositor");
    let contexto = softbuffer::Context::new(el.owned_display_handle()).expect("softbuffer::Context");
    let mut app = App {
        contexto,
        ctx: egui::Context::default(),
        dibujo: EguiSoftwareRender::new(ColorFieldOrder::Bgra),
        ventana: None,
        cuadros: 0,
        tope,
        clics: 0,
        texto: String::from("Hola desde Rust"),
        inicio,
    };
    el.run_app(&mut app).expect("run_app");
}
