/* kit-c: el kit de interfaz de DashOS (Material 3) con ABI de C. Lo usan los programas de Dash (las funciones mui_*
   con ./dash --dashos); explicación en kit-c/src/lib.rs.

   Cada cosa es un número (> 0); 0, nada. Los textos van en UTF-8. Los que se devuelven valen hasta unas cuantas
   llamadas después: quien los quiera, que los copie. Un solo hilo. El montón es el del programa: malloc y free.
   Se enlaza con libkit_c.a (make -C kernel kit-c en DashOS: ../build/libkit_c.a). El sonido (dash_sonido_*, al final)
   es lo único con un hilo propio. */
#ifndef KIT_C_H
#define KIT_C_H

#include <stddef.h>
#include <stdint.h>

/* La tabla de llaves: quien lanza el programa (inicio o sesiones) dice qué es cada llave con que nace. dash_llave da
   el número de la que se llama así ("ventanas", "archivos", "sesiones", "selector"...), o 0 si no la tiene. Sin
   kit-c es la llamada 56 del kernel (docs/referencia/kernel.md). */
int32_t dash_llave(const char *nombre);

/* La consola: un programa lanzado desde el Shell nativo tiene que hablarle por su canal de arranque (el protocolo de
   shell/src/protocolo.rs). Si acaba sin decirle con qué código, el Shell lo da por un fallo (código 20), y lo que
   escribe por otro sitio no sale en su ventana. Estas funciones lo hacen todo; kit-c/src/consola.rs lo explica.
   Sin Shell (lanzado por la barra, el Workbench o inicio): sin argumentos ni cajón, escribir va al registro del
   sistema y leer da 0 (el final). Los textos que devuelven valen mientras dure el programa. Un solo hilo.

   dash_con_iniciar   lee lo que dio quien lo lanzó (la primera vez; las demás lo hacen solas si hace falta).
                      1 si hay un Shell al otro lado, 0 si no.
   dash_con_args      los argumentos tal cual se escribieron, sin partir, como en el Amiga ("" si no hay).
   dash_con_nombre    el nombre con que lo llamaron ("SYS:Programs/eco"; "" si no se dijo).
   dash_con_cajon     el cajón actual de quien lo lanzó ("Work:proyectos"; "" sin Shell).
   dash_con_info      0 columnas y 1 filas de la consola (0 si no hay); 2: 1 si la entrada es el teclado de una
                      consola; 3: 1 si la salida va a una consola (no a un fichero ni a otra orden: sin colores).
   dash_con_escribir  escribe largo bytes (o hasta el cero, con largo < 0) en la salida (errores 0) o en la de errores
                      (1). Devuelve los bytes escritos, o DASH_CON_SIN_SHELL (el Shell ya no está: lo que quedaba va
                      al registro), DASH_CON_ROTO (Ctrl-C: acabar con 20) o DASH_CON_SIN_LECTOR (ya nadie lee la
                      salida, la orden siguiente de una tubería acabó: acabar con 0).
   dash_con_leer      lee como mucho max bytes de la entrada: del teclado, una línea con su salto; de un fichero o de
                      un tubo, las líneas que quepan. Devuelve los bytes leídos, 0 al final de la entrada (y siempre
                      sin Shell), DASH_CON_SIN_SHELL o DASH_CON_ROTO. Sin cero al final.
   dash_con_roto      1 si se pulsó Ctrl-C (o Break): el programa tiene que acabar, con dash_con_salir(20). Pregunta al
                      Shell si hace falta, para un programa que tarda sin escribir. 0 si no (y sin Shell).
   dash_con_salir     dice al Shell que se acaba, con ese código (el que ve el Shell en su indicador). Solo avisa:
                      después el programa acaba él. Una vez basta; sin Shell, nada. */
#define DASH_CON_SIN_SHELL  (-1)
#define DASH_CON_ROTO       (-2)
#define DASH_CON_SIN_LECTOR (-3)
int32_t dash_con_iniciar(void);
const char *dash_con_args(void);
const char *dash_con_nombre(void);
const char *dash_con_cajon(void);
int32_t dash_con_info(int32_t que);
int32_t dash_con_escribir(const char *datos, int32_t largo, int32_t errores);
/* Para el runtime de Dash (runtime/dashos/dos.c): dash_arranque da el cajón actual del Shell y el nombre con que se
   llamó al programa (1 si los hay, 0 sin Shell o si no caben); dash_resolver, un camino con nombre ("Home:x",
   "Packages:TitanKaizark") por la tabla de nombres del proceso: la raíz del servicio de archivos de su capa `capa`
   (0 la primera) y, en sub, el camino dentro de ella; -1 si no. */
int32_t dash_arranque(char *actual, int32_t cap, char *llamada, int32_t cap_llamada);
int32_t dash_resolver(const char *camino, int32_t capa, char *sub, int32_t cap);
int32_t dash_con_leer(char *destino, int32_t max);
int32_t dash_con_roto(void);
void dash_con_salir(int32_t codigo);

/* La llave del canal "ventanas" con el compositor para un programa sin tabla de llaves. Con tabla manda
   dash_llave("ventanas"), se diga aquí lo que se diga: ya no hace falta llamarla. */
void dash_ui_usar_llave(int32_t llave);

int32_t dash_ui_app_begin(const char *titulo, const char *base);   /* 0 sin compositor */
void dash_ui_app_end(void);

int32_t dash_ui_window_begin(const char *titulo, int32_t id);
void dash_ui_window_end(void);
int32_t dash_ui_window_open(int32_t ventana);                    /* 1 abierta, 0 no */
void dash_ui_window_close(int32_t ventana);

int32_t dash_ui_group_begin(int32_t horizontal);
void dash_ui_group_end(void);
int32_t dash_ui_text(const char *texto);
int32_t dash_ui_label(const char *texto);
int32_t dash_ui_button(const char *texto);
int32_t dash_ui_string(const char *inicial, int32_t maximo);
int32_t dash_ui_checkbox(int32_t marcada);
int32_t dash_ui_cycle(const char *opciones);                      /* "Una|Dos|Tres" */
int32_t dash_ui_slider(int32_t min, int32_t max, int32_t valor);
int32_t dash_ui_gauge(int32_t max);                               /* una barra que se llena, de 0 a max */
/* Un desplegable cuyas opciones son líneas (dash_ui_list_*) y que se lee y se pone por su texto. */
int32_t dash_ui_combo(const char *texto, const char *opciones);
/* Otros grupos, que también cierra dash_ui_group_end: con marco y título ("", sin título); en dos columnas, etiqueta y
   control; y de páginas, una por hijo, con los botones que las eligen arriba. El número del de páginas es el de sus
   botones: su valor es la página que se ve, y dash_ui_on(h, 1, id) avisa al cambiar. */
int32_t dash_ui_frame_begin(const char *titulo);
int32_t dash_ui_columns_begin(int32_t columnas);
int32_t dash_ui_register_begin(const char *titulos);              /* "Una|Dos|Tres" */

/* Una zona de dibujo (el mui_canvas de Dash): se pinta en sus píxeles ARGB, a la medida con que se ve, y se enseña
   con _show. info: 0 qué pasó (1 pulsar, 2 soltar, 3 arrastrar, 4 rueda, 5 tecla), 1-2 x e y del clic o de la rueda,
   3-4 el puntero ahora, 5 encima, 6 botón pulsado, 7 rueda (+1 arriba, -1 abajo), 8 tecla (código de Linux), 9
   pulsada, 10 letra (Unicode), 11 modificadores (1 Mayús, 2 Alt, 4 AltGr, 8 Ctrl, 16 Bloq Mayús), 12-13 ancho y alto,
   14 el botón del último pulsar o soltar (1 izquierdo, 2 derecho, 3 medio), 15 el último arrastre (1 moviéndose con el
   botón pulsado, 2 soltado, 0 un clic sin mover: lo de mui_canvas_drag) */
int32_t dash_ui_canvas(int32_t ancho_min, int32_t alto_min);
uint32_t *dash_ui_canvas_pixels(int32_t zona, int32_t *ancho, int32_t *alto);
void dash_ui_canvas_show(int32_t zona);
int32_t dash_ui_canvas_info(int32_t zona, int32_t que);
void dash_ui_canvas_take_tab(int32_t zona, int32_t si);
/* En crudo (1), para SDL sobre kit-c: cada tecla es un evento al pulsarla y al soltarla (también Mayús, Ctrl, Alt),
   Tab es suyo, el botón derecho y el medio también dan pulsar y soltar (info 14), y la ventana va sin margen ni
   esquinas redondas: la zona es toda la ventana y el ratón va en sus coordenadas. Tiene el teclado sin hacer clic. */
void dash_ui_canvas_raw(int32_t zona, int32_t si);
/* De tamaño fijo (1), el que pidió al crearla, o que crece con su grupo (0) */
void dash_ui_canvas_fixed(int32_t obj, int32_t si);

int32_t dash_ui_list(void);
void dash_ui_list_insert(int32_t lista, int32_t pos, const char *texto);   /* pos < 0: al final */
void dash_ui_list_remove(int32_t lista, int32_t pos);
void dash_ui_list_clear(int32_t lista);
int32_t dash_ui_list_count(int32_t lista);
const char *dash_ui_list_get(int32_t lista, int32_t pos);

/* Los menús de la ventana (S10): en una fila dentro de ella o, si el ajuste del sistema lo dice, en la barra de arriba;
   el programa no cambia (docs/bitacoras/menus.md). `tecla`, la de MUI ("Q"): se enseña y vale como Ctrl+Q. */
int32_t dash_ui_menu_begin(const char *titulo);
int32_t dash_ui_menu_item(const char *titulo, const char *tecla, int32_t id);
void dash_ui_menu_separator(void);
void dash_ui_menu_end(void);
/* Desde los menús en la barra (todo lo de antes sigue igual):
   - una casilla o una opción (las opciones seguidas, sin separador entre medias, son un grupo); elegirla la cambia, y
     dash_ui_get_value / dash_ui_set_value dicen y ponen si está marcada;
   - un submenú, un nivel: lo que va entre _sub_begin y _sub_end; uno dentro de otro es un error, como en el Amiga
     (_sub_begin da 0 y lo que va hasta su _sub_end no se pone);
   - dash_ui_set_enabled también sobre un menú entero o un submenú. */
int32_t dash_ui_menu_check(const char *titulo, const char *tecla, int32_t id, int32_t marcada);
int32_t dash_ui_menu_radio(const char *titulo, const char *tecla, int32_t id, int32_t marcada);
int32_t dash_ui_menu_sub_begin(const char *titulo);
void dash_ui_menu_sub_end(void);

/* clase: 0 pulsar, 1 cambiar (valor o texto), 2 cerrar la ventana, 3 doble clic en una lista; en una zona, 4 ratón o
   teclado, 5 el puntero se mueve encima (o sale), 6 hay que pintarla (al verse y con cada tamaño nuevo), 7 al arrastrar
   y al soltar tras arrastrar (info 15). Los de 5 y 7 sin recoger cuentan como uno */
void dash_ui_on(int32_t objeto, int32_t clase, int32_t id);
const char *dash_ui_get_text(int32_t objeto);
void dash_ui_set_text(int32_t objeto, const char *texto);
int32_t dash_ui_get_value(int32_t objeto);
void dash_ui_set_value(int32_t objeto, int32_t valor);
void dash_ui_set_enabled(int32_t objeto, int32_t activo);
/* el peso de un control al repartir lo que sobra en su grupo (100 por defecto, como MUIA_Weight; 0: no crece) */
void dash_ui_set_weight(int32_t objeto, int32_t peso);
/* C4: enseñar u ocultar un control o un grupo (el número que da dash_ui_group_begin); lo oculto no ocupa sitio.
   dash_ui_get_size: 0 ancho, 1 alto, 2 x, 3 y en la ventana (0 si no se ve). El foco del teclado (dash_ui_active da el
   control que lo tiene, o 0) y el cursor de un campo, en letras. */
void dash_ui_set_visible(int32_t objeto, int32_t ver);
int32_t dash_ui_get_size(int32_t objeto, int32_t que);
void dash_ui_set_active(int32_t objeto);
int32_t dash_ui_active(int32_t ventana);
int32_t dash_ui_get_cursor(int32_t objeto);
void dash_ui_set_cursor(int32_t objeto, int32_t pos);
/* El portapapeles del sistema para copiar, cortar y pegar en los campos de texto (UTF-8): leer copia en bufer como
   mucho max bytes y devuelve cuántos; poner lo cambia. Sin llamarla, lo copiado solo se pega en el programa. */
void dash_ui_portapapeles(size_t (*leer)(char *bufer, size_t max), void (*poner)(const char *texto, size_t n));
/* x86-64: la frecuencia del TSC que el kernel dio al programa (la llama el arranque de Dash) */
void dash_ui_tsc(uint64_t frecuencia);
/* El siguiente evento sin esperar: 0 si no hay, -1 si no queda ventana */
int32_t dash_ui_poll_event(void);
/* C4: el temporizador, uno solo (dash_ui_wait_event da id dentro de ms; ms o id 0 lo quita), un botón pulsado por el
   programa, si la ventana es la activa (la del teclado) y la barra entre dos partes (aún sin arrastre). */
void dash_ui_timer(int32_t ms, int32_t id);
void dash_ui_press(int32_t objeto);
int32_t dash_ui_window_active(int32_t ventana);
int32_t dash_ui_balance(void);

/* Botones separados por "|": devuelve 1, 2... desde la izquierda y 0 el último (o al cerrar) */
int32_t dash_ui_request(int32_t ventana, const char *titulo, const char *texto, const char *botones);
int32_t dash_ui_wait_event(void);                                 /* -1: acabar */
/* Como dash_ui_wait_event, esperando como mucho ms: 0 si no llegó nada (en el escritorio, también si otro hilo
   despierta al programa) */
int32_t dash_ui_wait_event_until(int32_t ms);

/* El sonido: una corriente por el servicio de sonido de DashOS (kit-c/src/sonido.rs). Muestras de 16 bits con signo
   intercaladas, 1 o 2 canales, de 8000 a 192000 Hz (lo que toma el servicio tal cual; otra cosa da 0). Una corriente a la
   vez. La llave: "sonido" de la tabla de llaves o, si no, la pide a sesiones; sin permiso, sesiones pregunta a quien está
   delante y dash_sonido_abrir espera la respuesta (hasta un minuto). Lo negado no se vuelve a pedir.

   dash_sonido_abrir     distinto de 0 si se abrió. Con rellenar, un hilo de kit-c la llama cuando cabe más en el
                         anillo (unos 85 ms: al bajar de la mitad y cada 20 ms), con los bytes que caben (cuadros
                         enteros); rellenar los da con dash_sonido_escribir desde ese hilo, y no tiene que tocar el resto
                         de kit-c (es de un solo hilo). Sin rellenar (NULL), el programa escribe cuando quiere.
   dash_sonido_escribir  los bytes escritos: sin rellenar, todos (espera a que quepan); con él, lo que quepa.
   dash_sonido_cerrar    para el hilo (espera a que acabe su rellenar) y el servicio suena lo que quedaba. Hay que
                         llamarla antes de acabar: un hilo vivo no deja acabar al proceso con la llamada salir (2). */
int32_t dash_sonido_abrir(int32_t canales, int32_t hz, void (*rellenar)(void *dato, int32_t bytes), void *dato);
int32_t dash_sonido_escribir(const void *datos, int32_t bytes);
void dash_sonido_cerrar(void);

#endif
