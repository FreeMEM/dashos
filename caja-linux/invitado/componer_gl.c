/* componer_gl: el prototipo del servidor de composición del dominio de gráficos (S38). Compone con la GPU, por
 * OpenGL ES 2 y Mesa, lo mismo que el compositor de DashOS compone hoy por CPU (`wayland/src/escena.rs`): un fondo,
 * cuatro ventanas (dos opacas, una con esquinas redondeadas y una a medias) y la sombra de cada una. El fondo es
 * animado y lo calcula un sombreador (un "plasma"): cambia entero en cada cuadro.
 *
 *     componer_gl [--dispositivo RUTA | --sin-dispositivo] [--ancho N] [--alto N] [--cuadros N] [--modo MODO]
 *     componer_gl --servir unix:RUTA|tcp:IP:PUERTO ...   el servidor de composición (G4; más abajo)
 *
 *   --dispositivo RUTA   el nodo de DRM de la GPU (de serie /dev/dri/renderD128), por GBM
 *   --sin-dispositivo    EGL "surfaceless" de Mesa: elige Mesa (con LIBGL_ALWAYS_SOFTWARE=1, llvmpipe)
 *   --modo fondo         solo el fondo animado
 *          escritorio    el fondo y las cuatro ventanas con sus sombras (de serie)
 *          subida        como escritorio, y además una ventana de 800 x 600 sube entera cada cuadro (un cliente de
 *                        wl_shm que repinta toda su ventana: lo que cuesta pasar sus píxeles a la GPU)
 *          lectura       como escritorio, y además el cuadro entero vuelve a la memoria (glReadPixels): lo que
 *                        costaría devolverlo a DashOS en vez de que la GPU lo saque a la pantalla
 *
 * Antes de medir compone un cuadro con el tiempo a 0 y comprueba píxeles conocidos contra lo que sale de las mismas
 * cuentas en la CPU: "comprobación BIEN" o "comprobación MAL" (y sale con 1). Después mide N cuadros (de serie 300):
 * cada uno se compone entero y se espera a que acabe (glFinish). Dice la mediana y el percentil 95 del tiempo por
 * cuadro y la CPU que gastó el proceso por cuadro (todos sus hilos: con llvmpipe, los suyos). Las líneas empiezan por
 * "componer_gl:".
 *
 * Errores: 2 argumentos malos; 3 sin GPU o sin EGL/GLES; 1 la comprobación falló.
 *
 * Solo usa las interfaces públicas de EGL, GLES2 y GBM (sala limpia: Mesa se ejecuta, no se lee). Se compila igual en
 * el PC (x86-64) y para la caja (aarch64, tools/gpu_componer.py). */
#define _GNU_SOURCE
#include <fcntl.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/sysmacros.h>
#include <time.h>
#include <unistd.h>

#include <EGL/egl.h>
#include <EGL/eglext.h>
#include <GLES3/gl3.h>
#include <gbm.h>

#define MAX_LADO 8192
#define MAX_CUADROS 100000

/* Las sombras, como `escena.rs`: 4 abajo, 14 de difuminado, radio 16, alfa 70 de 255. */
#define SOMBRA_BAJA 4.0
#define SOMBRA_BORROSA 14.0
#define SOMBRA_ALFA (70.0 / 255.0)

struct ventana {
    int x, y, w, h;
    uint32_t color; /* ARGB premultiplicado, como wl_shm */
    int esquinas;   /* radio de las esquinas transparentes (0: ninguna) */
    GLuint tex;
    uint8_t *px;    /* B, G, R, A por píxel: la memoria de un búfer ARGB8888 de wl_shm */
};

static struct ventana ventanas[4] = {
    {100, 80, 800, 600, 0xFFFF0000u, 0, 0, NULL},
    {1100, 120, 700, 500, 0xFF008040u, 0, 0, NULL},
    {500, 350, 900, 650, 0xFF336699u, 16, 0, NULL},
    {1300, 650, 500, 350, 0x80000080u, 0, 0, NULL},
};

static int ancho = 1920, alto = 1080;

static double ahora(clockid_t reloj) {
    struct timespec t;
    clock_gettime(reloj, &t);
    return t.tv_sec * 1e3 + t.tv_nsec / 1e6;
}

static void fallo(int codigo, const char *que) {
    fprintf(stderr, "componer_gl: %s\n", que);
    exit(codigo);
}

/* --- El fondo: la misma cuenta en el sombreador y aquí (para comprobar) --- */

#define PLASMA_GLSL                                                                                                    \
    "float plasma(vec2 p, float t) {\n"                                                                                \
    "  float v = sin(p.x * 0.013 + t) + sin(p.y * 0.017 - t * 1.3) + sin((p.x + p.y) * 0.009 + t * 0.7)\n"            \
    "          + sin(length(p - vec2(960.0, 540.0)) * 0.011 - t);\n"                                                    \
    "  return v;\n"                                                                                                    \
    "}\n"                                                                                                              \
    "vec3 paleta(float v) {\n"                                                                                         \
    "  return 0.25 + 0.2 * cos(6.2831853 * (v * 0.125 + vec3(0.0, 0.33, 0.67)));\n"                                    \
    "}\n"

static void plasma_cpu(double x, double y, double t, double rgb[3]) {
    double dx = x - 960.0, dy = y - 540.0;
    double v = sin(x * 0.013 + t) + sin(y * 0.017 - t * 1.3) + sin((x + y) * 0.009 + t * 0.7) +
               sin(sqrt(dx * dx + dy * dy) * 0.011 - t);
    for (int i = 0; i < 3; i++) rgb[i] = 0.25 + 0.2 * cos(6.2831853 * (v * 0.125 + i * 0.33 + (i == 2 ? 0.01 : 0.0)));
}

/* --- Sombreadores --- */

static const char *vs_rect =
    "attribute vec2 a;\n"
    "uniform vec4 rect;\n" /* x, y, ancho, alto en píxeles, desde arriba a la izquierda */
    "uniform vec2 pantalla;\n"
    "varying vec2 uv;\n"
    "void main() {\n"
    "  uv = a;\n"
    "  vec2 p = rect.xy + a * rect.zw;\n"
    "  gl_Position = vec4(p.x / pantalla.x * 2.0 - 1.0, 1.0 - p.y / pantalla.y * 2.0, 0.0, 1.0);\n"
    "}\n";

static const char *fs_fondo =
    "#ifdef GL_FRAGMENT_PRECISION_HIGH\nprecision highp float;\n#else\nprecision mediump float;\n#endif\n"
    "uniform float t;\n"
    "uniform vec2 pantalla;\n" PLASMA_GLSL
    "void main() {\n"
    "  vec2 p = vec2(gl_FragCoord.x, pantalla.y - gl_FragCoord.y);\n"
    "  gl_FragColor = vec4(paleta(plasma(p, t)), 1.0);\n"
    "}\n";

/* La memoria de wl_shm (B, G, R, A) sube como RGBA: el sombreador da la vuelta a los canales, sin copias en la CPU. */
static const char *fs_ventana =
    "precision mediump float;\n"
    "uniform sampler2D tex;\n"
    "varying vec2 uv;\n"
    "void main() { gl_FragColor = texture2D(tex, uv).bgra; }\n";

static const char *fs_sombra =
    "#ifdef GL_FRAGMENT_PRECISION_HIGH\nprecision highp float;\n#else\nprecision mediump float;\n#endif\n"
    "uniform vec4 ventana;\n" /* la ventana (x, y, ancho, alto) */
    "uniform float radio;\n"
    "uniform vec2 pantalla;\n"
    "void main() {\n"
    "  vec2 p = vec2(gl_FragCoord.x, pantalla.y - gl_FragCoord.y);\n"
    "  float r = min(radio, min(ventana.z, ventana.w) * 0.5);\n"
    "  vec2 c0 = ventana.xy + vec2(r, " "4.0" " + r);\n"
    "  vec2 c1 = ventana.xy + ventana.zw + vec2(-r, 4.0 - r);\n"
    "  vec2 d = max(max(c0 - p, p - c1), 0.0);\n"
    "  float dist = length(d) - r;\n"
    "  float f = clamp(14.0 - dist, 0.0, 14.0) / 14.0;\n"
    "  float a = dist <= 0.0 ? 70.0 / 255.0 : 70.0 / 255.0 * f * f;\n"
    "  gl_FragColor = vec4(0.0, 0.0, 0.0, a);\n"
    "}\n";

static GLuint compilar(GLenum tipo, const char *fuente) {
    GLuint s = glCreateShader(tipo);
    glShaderSource(s, 1, &fuente, NULL);
    glCompileShader(s);
    GLint bien = 0;
    glGetShaderiv(s, GL_COMPILE_STATUS, &bien);
    if (!bien) {
        char log[1024];
        glGetShaderInfoLog(s, sizeof log, NULL, log);
        fprintf(stderr, "componer_gl: el sombreador no compila: %s\n", log);
        exit(3);
    }
    return s;
}

static GLuint programa(const char *fs) {
    GLuint p = glCreateProgram();
    glAttachShader(p, compilar(GL_VERTEX_SHADER, vs_rect));
    glAttachShader(p, compilar(GL_FRAGMENT_SHADER, fs));
    glBindAttribLocation(p, 0, "a");
    glLinkProgram(p);
    GLint bien = 0;
    glGetProgramiv(p, GL_LINK_STATUS, &bien);
    if (!bien) fallo(3, "el programa de GL no enlaza");
    return p;
}

static GLuint p_fondo, p_ventana, p_sombra;

static void rect(GLuint p, double x, double y, double w, double h) {
    glUniform4f(glGetUniformLocation(p, "rect"), x, y, w, h);
    glUniform2f(glGetUniformLocation(p, "pantalla"), ancho, alto);
    glDrawArrays(GL_TRIANGLE_STRIP, 0, 4);
}

static void pintar_ventana_cpu(struct ventana *v, int cuadro) {
    /* El color de la ventana, con una raya que se mueve (para que una subida no sea siempre igual) y las esquinas. */
    uint8_t a = v->color >> 24, r = v->color >> 16, g = v->color >> 8, b = v->color;
    for (int y = 0; y < v->h; y++) {
        for (int x = 0; x < v->w; x++) {
            uint8_t *p = v->px + ((size_t)y * v->w + x) * 4;
            int raya = cuadro > 0 && ((x + cuadro * 4) % 64) < 2;
            p[0] = raya ? a : b;
            p[1] = raya ? a : g;
            p[2] = raya ? a : r;
            p[3] = a;
            if (v->esquinas) {
                int rr = v->esquinas;
                int cx = x < rr ? rr - x : (x >= v->w - rr ? x - (v->w - rr) + 1 : 0);
                int cy = y < rr ? rr - y : (y >= v->h - rr ? y - (v->h - rr) + 1 : 0);
                if (cx * cx + cy * cy > rr * rr) memset(p, 0, 4);
            }
        }
    }
}

static void componer(double t, int modo_ventanas) {
    glViewport(0, 0, ancho, alto);
    glDisable(GL_BLEND);
    glUseProgram(p_fondo);
    glUniform1f(glGetUniformLocation(p_fondo, "t"), t);
    rect(p_fondo, 0, 0, ancho, alto);
    if (!modo_ventanas) return;
    glEnable(GL_BLEND);
    glBlendFunc(GL_ONE, GL_ONE_MINUS_SRC_ALPHA); /* premultiplicado, como Wayland */
    for (int i = 0; i < 4; i++) {
        struct ventana *v = &ventanas[i];
        glUseProgram(p_sombra);
        glUniform4f(glGetUniformLocation(p_sombra, "ventana"), v->x, v->y, v->w, v->h);
        glUniform1f(glGetUniformLocation(p_sombra, "radio"), v->esquinas ? v->esquinas : 16);
        rect(p_sombra, v->x - SOMBRA_BORROSA, v->y + SOMBRA_BAJA - SOMBRA_BORROSA, v->w + 2 * SOMBRA_BORROSA,
             v->h + 2 * SOMBRA_BORROSA);
        glUseProgram(p_ventana);
        glBindTexture(GL_TEXTURE_2D, v->tex);
        rect(p_ventana, v->x, v->y, v->w, v->h);
    }
}

/* Lee el píxel (x, y) contado desde arriba: R, G, B. */
static void leer(int x, int y, int rgb[3]) {
    uint8_t p[4];
    glReadPixels(x, alto - 1 - y, 1, 1, GL_RGBA, GL_UNSIGNED_BYTE, p);
    for (int i = 0; i < 3; i++) rgb[i] = p[i];
}

static int cerca(const int got[3], const double esperado[3], int tol, const char *que) {
    for (int i = 0; i < 3; i++) {
        int e = (int)lround(esperado[i] * 255.0);
        if (abs(got[i] - e) > tol) {
            printf("componer_gl: comprobación MAL en %s: sale (%d, %d, %d), se esperaba (%d, %d, %d)\n", que, got[0],
                   got[1], got[2], (int)lround(esperado[0] * 255), (int)lround(esperado[1] * 255),
                   (int)lround(esperado[2] * 255));
            return 0;
        }
    }
    return 1;
}

static int comprobar(void) {
    componer(0.0, 1);
    glFinish();
    int bien = 1, px[3];
    double e[3], f[3];
    /* El fondo, lejos de todo. */
    plasma_cpu(1880.5, 1060.5, 0.0, e);
    leer(1880, 1060, px);
    bien &= cerca(px, e, 3, "el fondo (1880, 1060)");
    plasma_cpu(30.5, 30.5, 0.0, e);
    leer(30, 30, px);
    bien &= cerca(px, e, 3, "el fondo (30, 30)");
    /* Dentro de la roja, donde no tapa nadie. */
    double rojo[3] = {1, 0, 0};
    leer(150, 150, px);
    bien &= cerca(px, rojo, 1, "la ventana roja");
    /* La esquina transparente de la azul (500, 350): se ve el fondo y la sombra que la roja echa ahí debajo. Basta con
     * que no sea el azul de la ventana. */
    leer(501, 351, px);
    if (abs(px[0] - 0x33) < 4 && abs(px[1] - 0x66) < 4 && abs(px[2] - 0x99) < 4) {
        printf("componer_gl: comprobación MAL: la esquina redondeada de la ventana azul no es transparente\n");
        bien = 0;
    }
    /* La azul por dentro, opaca. */
    double azul[3] = {0x33 / 255.0, 0x66 / 255.0, 0x99 / 255.0};
    leer(900, 700, px);
    bien &= cerca(px, azul, 1, "la ventana azul");
    /* La de alfa 0x80 sobre el fondo (1700, 900), con su sombra entera debajo (como en la CPU: la sombra va antes de
     * la ventana): azul 0x80 + fondo * (1 - sombra) * (1 - 0x80/255). */
    plasma_cpu(1700.5, 900.5, 0.0, f);
    for (int i = 0; i < 3; i++) e[i] = f[i] * (1.0 - SOMBRA_ALFA) * (1.0 - 128.0 / 255.0) + (i == 2 ? 128.0 / 255.0 : 0.0);
    leer(1700, 900, px);
    bien &= cerca(px, e, 4, "la ventana a medias");
    /* Justo debajo de la verde (1100..1800, 120..620), en el centro: la sombra oscurece el fondo como la de la CPU. */
    plasma_cpu(1450.5, 622.5, 0.0, f);
    double y1 = 620 + 4 - 16;
    double dy = 622.5 - y1 > 0 ? 622.5 - y1 : 0;
    double dist = dy - 16, a = dist <= 0 ? SOMBRA_ALFA : SOMBRA_ALFA * pow((14 - dist) / 14, 2);
    for (int i = 0; i < 3; i++) e[i] = f[i] * (1 - a);
    leer(1450, 622, px);
    bien &= cerca(px, e, 4, "la sombra de la verde");
    printf("componer_gl: comprobación %s\n", bien ? "BIEN" : "MAL");
    return bien;
}

static int cmp(const void *a, const void *b) {
    double x = *(const double *)a, y = *(const double *)b;
    return (x > y) - (x < y);
}

/* ============================================================================================================== *
 * El servidor de composición (G4 de S38): el protocolo de escena de `wayland/src/pintor_remoto.rs`.
 *
 *     componer_gl --servir unix:RUTA|tcp:IP:PUERTO [--dispositivo RUTA | --sin-dispositivo] [--permitir-leer]
 *                 [--salida nada|kms] [--tarjeta RUTA] [--max-clientes N] [--mezcla exacta|gpu]
 *
 * Cada cliente (el compositor de DashOS; en las pruebas, varios a la vez) saluda con HOLA, registra su memoria
 * compartida (MEMORIA, con un descriptor de memfd sellado contra encoger, solo por Unix) y manda cuadros: lista de
 * capas y daños. El servidor guarda una textura por superficie y sube solo lo que se le dice (lo nuevo, entero; luego
 * lo dañado), y compone solo los daños encima de su cuadro anterior (un FBO por cliente), con la misma cuenta entera que
 * el pintor de CPU (`wayland/src/pintor.rs`): sale lo mismo, píxel a píxel. Contesta cada cuadro con HECHO.
 *
 * Salidas: "nada" (se queda en el FBO; con --permitir-leer, LEER lo devuelve: pruebas) y "kms" (el cuadro del último
 * cliente que pintó, a la pantalla por KMS: la tarjeta, de serie /dev/dri/card0, con su modo preferido).
 *
 * Lo que llega se valida entero (topes, medidas, ids, memoria, que cada capa lea dentro de su textura): si algo no
 * cuadra, ERROR con un código y un texto, y el cliente se cierra; el servidor sigue con los demás. Un mensaje a medias
 * más de 5 s, o un cliente que no lee sus respuestas en 2 s, también se cierra.
 *
 * Solo interfaces públicas de EGL, GLES 3, GBM y libdrm (sala limpia). Licencias: Mesa (EGL, GLES, GBM) y libdrm son
 * MIT; glibc, LGPL, enlazada dinámicamente. Nada GPL: el servidor es MPL-2.0 como el resto, fuera de la zona GPL.
 * ============================================================================================================== */

#include <errno.h>
#include <poll.h>
#include <signal.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <arpa/inet.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <xf86drm.h>
#include <xf86drmMode.h>

#ifndef F_GET_SEALS
#define F_GET_SEALS 1034
#define F_SEAL_SHRINK 0x0002
#endif

enum {
    P_VERSION = 1,
    P_HOLA = 1, P_MEMORIA = 2, P_OLVIDAR_MEMORIA = 3, P_OLVIDAR = 4, P_CUADRO = 5, P_LEER = 6,
    P_LISTO = 101, P_HECHO = 102, P_PIXELES = 103, P_ERROR = 104,
    P_SUPERFICIE = 1, P_IMAGEN = 2, P_SOMBRA = 3,
    P_LISTO_LEER = 1, P_LISTO_MEMORIA = 2,
};

#define MAX_MENSAJE (64u << 20)
#define MAX_CAPAS 1024
#define MAX_DANOS 256
#define MAX_SUBIDAS 64
#define MAX_PROTO_LADO 16384
#define MAX_SUPERFICIES 1024
#define MAX_MEMORIAS 256
#define MAX_MEMORIA (1ull << 30)
#define MAX_BYTES_TEXTURAS (768ull << 20)
#define MAX_FDS 16
#define MAX_COORD (1 << 20)
#define RADIO_MARCO 8

/* Códigos de ERROR. */
enum { E_MENSAJE = 1, E_ORDEN = 2, E_LIMITE = 3, E_MEMORIA = 4, E_SUPERFICIE = 5, E_GL = 6, E_OCUPADO = 7,
       E_VERSION = 8, E_LEER = 9, E_LENTO = 10 };

struct memoria {
    uint32_t id;
    const uint8_t *base;
    uint64_t tam;
};

struct textura {
    uint32_t id;
    GLuint tex;
    uint32_t ancho, alto;
};

struct cliente {
    int fd, es_unix;
    uint8_t *buf;
    size_t cap, tengo;
    double desde; /* cuándo empezó el mensaje a medias (0: nada a medias) */
    int fds[MAX_FDS], nfds;
    struct memoria mem[MAX_MEMORIAS];
    int nmem;
    struct textura *tex;
    int ntex;
    uint64_t bytes_tex;
    GLuint marco, fbo, marco2, fbo2; /* el segundo, para la mezcla exacta */
    int ancho, alto, saludado;
    unsigned long cuadros;
};

struct capa {
    int tipo, x, y, w, h, ox, oy, opacidad, con_esq, saltar, ex, ey, ew, eh;
    int forzar_alfa;
    GLuint tex;
    int vx, vy, vw, vh, radio;
};

static int max_clientes = 8, permitir_leer = 0, max_textura = 0, exacta = 1;
static struct cliente *clientes[64];
static GLuint s_capa, s_sombra, s_presentar, s_vbo;
static GLuint *imagenes;
static int n_imagenes;
static uint8_t *temporal;
static size_t cap_temporal;

/* --- Sombreadores, con la misma cuenta entera que `pintor.rs` --- */

static const char *vs3 =
    "#version 300 es\n"
    "in vec2 a;\n"
    "uniform vec4 rect;\n"
    "uniform vec2 pantalla;\n"
    "void main() {\n"
    "  vec2 p = rect.xy + a * rect.zw;\n"
    "  gl_Position = vec4(p / pantalla * 2.0 - 1.0, 0.0, 1.0);\n"
    "}\n";

#define ISQRT_GLSL                                                                                                    \
    "int isqrt(int n) {\n"                                                                                             \
    "  if (n <= 0) return 0;\n"                                                                                        \
    "  int s = int(sqrt(float(n)));\n"                                                                                 \
    "  while (s * s > n) s--;\n"                                                                                       \
    "  while ((s + 1) * (s + 1) <= n) s++;\n"                                                                          \
    "  return s;\n"                                                                                                    \
    "}\n"

/* Cómo se mezcla: con la mezcla de la GPU (rápida; en una Radeon sale a veces 1 de diferencia en un canal, por cómo
 * redondea) o "exacta" (de serie): el sombreador lee lo de debajo (el cuadro, `dst`) y hace la cuenta entera de
 * `mezclar` (`wayland/src/escena.rs`); lo pinta en un segundo cuadro y se copia de vuelta. Sale igual que la CPU en
 * cualquier GPU. */
#define MEZCLA_GLSL                                                                                                   \
    "uniform int exacta;\n"                                                                                         \
    "uniform highp sampler2D dst;\n"                                                                                \
    "void nada(ivec2 p) {\n"                                                                                        \
    "  if (exacta == 0) discard;\n"                                                                                 \
    "  color = texelFetch(dst, p, 0);\n"                                                                            \
    "}\n"                                                                                                           \
    "void salir(ivec4 s, ivec2 p) {\n"                                                                              \
    "  if (exacta == 0) { color = vec4(s) / 255.0; return; }\n"                                                    \
    "  ivec3 d = ivec3(round(texelFetch(dst, p, 0).rgb * 255.0));\n"                                                \
    "  ivec3 t = d * (255 - s.a) + 128;\n"                                                                          \
    "  ivec3 v = min(s.rgb + ((t + (t >> 8)) >> 8), 255);\n"                                                        \
    "  color = vec4(vec3(v), 255.0) / 255.0;\n"                                                                     \
    "}\n"

/* La fila de memoria (B, G, R, A) sube tal cual y el cuadro se guarda igual: leído, son los u32 ARGB de la CPU. */
static const char *fs_capa =
    "#version 300 es\n"
    "precision highp float;\nprecision highp int;\n"
    "uniform highp sampler2D tex;\n"
    "uniform ivec2 origen;\n"
    "uniform int forzar, opacidad, con_esq, saltar;\n"
    "uniform ivec4 esq;\n"
    "out vec4 color;\n" ISQRT_GLSL MEZCLA_GLSL
    "void main() {\n"
    "  ivec2 p = ivec2(gl_FragCoord.xy);\n"
    "  if (con_esq != 0) {\n"
    "    int rr = min(" "8" ", min(esq.z / 2, esq.w / 2));\n"
    "    int j = esq.y + esq.w - 1 - p.y;\n"
    "    if (j >= 0 && j < rr) {\n"
    "      int d = 2 * (rr - j) - 1;\n"
    "      int fuera = rr - isqrt((4 * rr * rr - d * d) / 4);\n"
    "      if (p.x < esq.x + fuera || p.x >= esq.x + esq.z - fuera) { nada(p); return; }\n"
    "    }\n"
    "  }\n"
    "  ivec4 v = ivec4(round(texelFetch(tex, p - origen, 0) * 255.0));\n"
    "  if (forzar != 0) v.a = 255;\n"
    "  if (saltar != 0 && v.a == 0) { nada(p); return; }\n"
    "  if (opacidad != 255) { ivec4 t = v * opacidad + 128; v = (t + (t >> 8)) >> 8; }\n"
    "  salir(v, p);\n"
    "}\n";

static const char *fs_sombra3 =
    "#version 300 es\n"
    "precision highp float;\nprecision highp int;\n"
    "uniform ivec4 v;\n"
    "uniform int radio;\n"
    "out vec4 color;\n" ISQRT_GLSL MEZCLA_GLSL
    "void main() {\n"
    "  ivec2 p = ivec2(gl_FragCoord.xy);\n"
    "  int r = min(max(radio, 0), min(v.z / 2, v.w / 2));\n"
    "  int x0 = v.x + r, y0 = v.y + 4 + r, x1 = v.x + v.z - r, y1 = v.y + 4 + v.w - r;\n"
    "  int dx = p.x < x0 ? x0 - p.x : (p.x >= x1 ? p.x - x1 + 1 : 0);\n"
    "  int dy = p.y < y0 ? y0 - p.y : (p.y >= y1 ? p.y - y1 + 1 : 0);\n"
    "  int q = dx * dx + dy * dy;\n"
    "  int lejos = r + 14;\n"
    "  if (q >= lejos * lejos) { nada(p); return; }\n"
    "  int dist = isqrt(q) - r;\n"
    "  int al = 70;\n"
    "  if (dist > 0) { int f = max(14 - dist, 0); al = 70 * f * f / 196; }\n"
    "  if (al == 0) { nada(p); return; }\n"
    "  salir(ivec4(0, 0, 0, al), p);\n"
    "}\n";

/* A la pantalla: el cuadro (B, G, R, A) a XRGB8888, con la fila 0 arriba. */
static const char *fs_presentar =
    "#version 300 es\n"
    "precision highp float;\nprecision highp int;\n"
    "uniform highp sampler2D tex;\n"
    "uniform int alto;\n"
    "out vec4 color;\n"
    "void main() {\n"
    "  ivec2 p = ivec2(gl_FragCoord.xy);\n"
    "  ivec2 t = ivec2(p.x, alto - 1 - p.y);\n"
    "  ivec2 m = textureSize(tex, 0);\n"
    "  if (t.x >= m.x || t.y < 0 || t.y >= m.y) { color = vec4(0.0, 0.0, 0.0, 1.0); return; }\n"
    "  color = vec4(texelFetch(tex, t, 0).bgr, 1.0);\n"
    "}\n";

static GLuint programa3(const char *fs) {
    GLuint p = glCreateProgram();
    glAttachShader(p, compilar(GL_VERTEX_SHADER, vs3));
    glAttachShader(p, compilar(GL_FRAGMENT_SHADER, fs));
    glBindAttribLocation(p, 0, "a");
    glLinkProgram(p);
    GLint bien = 0;
    glGetProgramiv(p, GL_LINK_STATUS, &bien);
    if (!bien) fallo(3, "un programa de GL del servidor no enlaza");
    return p;
}

static void rect3(GLuint p, double x, double y, double w, double h, int ancho_p, int alto_p) {
    glUniform4f(glGetUniformLocation(p, "rect"), x, y, w, h);
    glUniform2f(glGetUniformLocation(p, "pantalla"), ancho_p, alto_p);
    glDrawArrays(GL_TRIANGLE_STRIP, 0, 4);
}

/* --- KMS --- */

static struct {
    int activo, fd, puesto;
    uint32_t conector, crtc;
    drmModeModeInfo modo;
    struct gbm_device *gbm;
    struct gbm_surface *sup;
    EGLSurface es;
    struct gbm_bo *anterior;
} kms;

static void kms_buscar(void) {
    drmModeRes *res = drmModeGetResources(kms.fd);
    if (!res) fallo(3, "la tarjeta no tiene KMS");
    drmModeConnector *con = NULL;
    for (int i = 0; i < res->count_connectors && !con; i++) {
        drmModeConnector *c = drmModeGetConnector(kms.fd, res->connectors[i]);
        if (c && c->connection == DRM_MODE_CONNECTED && c->count_modes > 0) con = c;
        else if (c) drmModeFreeConnector(c);
    }
    if (!con) fallo(3, "ninguna pantalla conectada");
    kms.conector = con->connector_id;
    kms.modo = con->modes[0];
    for (int i = 0; i < con->count_modes; i++)
        if (con->modes[i].type & DRM_MODE_TYPE_PREFERRED) {
            kms.modo = con->modes[i];
            break;
        }
    drmModeEncoder *enc = con->encoder_id ? drmModeGetEncoder(kms.fd, con->encoder_id) : NULL;
    if (enc && enc->crtc_id) kms.crtc = enc->crtc_id;
    for (int e = 0; !kms.crtc && e < con->count_encoders; e++) {
        drmModeEncoder *x = drmModeGetEncoder(kms.fd, con->encoders[e]);
        for (int i = 0; x && i < res->count_crtcs; i++)
            if (x->possible_crtcs & (1u << i)) {
                kms.crtc = res->crtcs[i];
                break;
            }
        if (x) drmModeFreeEncoder(x);
    }
    if (!kms.crtc) fallo(3, "sin CRTC para la pantalla");
    if (enc) drmModeFreeEncoder(enc);
    drmModeFreeConnector(con);
    drmModeFreeResources(res);
    printf("componer_gl: KMS %dx%d@%d en el conector %u, CRTC %u\n", kms.modo.hdisplay, kms.modo.vdisplay,
           kms.modo.vrefresh, kms.conector, kms.crtc);
}

static void destruir_fb(struct gbm_bo *bo, void *datos) {
    (void)bo;
    uint32_t fb = (uint32_t)(uintptr_t)datos;
    if (fb) drmModeRmFB(kms.fd, fb);
}

static void vuelta_hecha(int fd, unsigned int a, unsigned int b, unsigned int c, void *d) {
    (void)fd, (void)a, (void)b, (void)c;
    *(int *)d = 1;
}

/* El cuadro de `c` a la pantalla. */
static void kms_presentar(struct cliente *c) {
    glBindFramebuffer(GL_FRAMEBUFFER, 0);
    glDisable(GL_SCISSOR_TEST);
    glDisable(GL_BLEND);
    glViewport(0, 0, kms.modo.hdisplay, kms.modo.vdisplay);
    glUseProgram(s_presentar);
    glBindTexture(GL_TEXTURE_2D, c->marco);
    glUniform1i(glGetUniformLocation(s_presentar, "alto"), kms.modo.vdisplay);
    rect3(s_presentar, 0, 0, kms.modo.hdisplay, kms.modo.vdisplay, kms.modo.hdisplay, kms.modo.vdisplay);
    eglSwapBuffers(eglGetCurrentDisplay(), kms.es);
    struct gbm_bo *bo = gbm_surface_lock_front_buffer(kms.sup);
    if (!bo) return;
    uint32_t fb = (uint32_t)(uintptr_t)gbm_bo_get_user_data(bo);
    if (!fb) {
        if (drmModeAddFB(kms.fd, gbm_bo_get_width(bo), gbm_bo_get_height(bo), 24, 32, gbm_bo_get_stride(bo),
                         gbm_bo_get_handle(bo).u32, &fb)) {
            gbm_surface_release_buffer(kms.sup, bo);
            return;
        }
        gbm_bo_set_user_data(bo, (void *)(uintptr_t)fb, destruir_fb);
    }
    int hecho = 0;
    if (!kms.puesto || drmModePageFlip(kms.fd, kms.crtc, fb, DRM_MODE_PAGE_FLIP_EVENT, &hecho)) {
        if (drmModeSetCrtc(kms.fd, kms.crtc, fb, 0, 0, &kms.conector, 1, &kms.modo))
            fprintf(stderr, "componer_gl: no se puede poner el modo: %s\n", strerror(errno));
        kms.puesto = 1;
        hecho = 1;
    }
    drmEventContext ev = {.version = 2, .page_flip_handler = vuelta_hecha};
    for (int i = 0; !hecho && i < 10; i++) {
        struct pollfd p = {kms.fd, POLLIN, 0};
        if (poll(&p, 1, 50) > 0) drmHandleEvent(kms.fd, &ev);
    }
    if (kms.anterior) gbm_surface_release_buffer(kms.sup, kms.anterior);
    kms.anterior = bo;
}

/* --- Clientes --- */

static int enviar_todo(struct cliente *c, const void *p, size_t n) {
    const uint8_t *b = p;
    while (n) {
        ssize_t k = send(c->fd, b, n, MSG_NOSIGNAL);
        if (k <= 0) return 0;
        b += k, n -= k;
    }
    return 1;
}

static int responder(struct cliente *c, uint32_t tipo, const uint32_t *pal, int n, const void *extra, size_t largo) {
    uint32_t cab[8];
    cab[0] = tipo;
    cab[1] = 8 + 4 * n + (uint32_t)((largo + 3) & ~3u);
    memcpy(cab + 2, pal, 4 * n);
    if (!enviar_todo(c, cab, 8 + 4 * n)) return 0;
    if (largo && !enviar_todo(c, extra, largo)) return 0;
    static const uint8_t cero[4];
    return (largo & 3) ? enviar_todo(c, cero, 4 - (largo & 3)) : 1;
}

static void cerrar_cliente(struct cliente *c) {
    for (int i = 0; i < c->ntex; i++) glDeleteTextures(1, &c->tex[i].tex);
    for (int i = 0; i < c->nmem; i++) munmap((void *)c->mem[i].base, c->mem[i].tam);
    for (int i = 0; i < c->nfds; i++) close(c->fds[i]);
    GLuint f[2] = {c->fbo, c->fbo2}, t[2] = {c->marco, c->marco2};
    glDeleteFramebuffers(2, f);
    glDeleteTextures(2, t);
    close(c->fd);
    free(c->tex);
    free(c->buf);
    for (int i = 0; i < max_clientes; i++)
        if (clientes[i] == c) clientes[i] = NULL;
    free(c);
}

/* Un error del cliente: se le dice y se le cierra. Devuelve 0 para encadenar. */
static int mal(struct cliente *c, uint32_t codigo, const char *texto) {
    uint32_t p[2] = {codigo, (uint32_t)strlen(texto)};
    responder(c, P_ERROR, p, 2, texto, strlen(texto));
    fprintf(stderr, "componer_gl: cliente %d: error %u: %s\n", c->fd, codigo, texto);
    cerrar_cliente(c);
    return 0;
}

/* Un lector de palabras que no se sale. */
struct lector {
    const uint8_t *p;
    size_t n, i;
    int malo;
};

static uint32_t u32(struct lector *l) {
    if (l->i + 4 > l->n) {
        l->malo = 1;
        return 0;
    }
    uint32_t v;
    memcpy(&v, l->p + l->i, 4);
    l->i += 4;
    return v;
}

static int32_t i32(struct lector *l) { return (int32_t)u32(l); }

static const uint8_t *bytes(struct lector *l, uint64_t n) {
    if (n > l->n - l->i) {
        l->malo = 1;
        return NULL;
    }
    const uint8_t *p = l->p + l->i;
    l->i += (size_t)n;
    return p;
}

static struct textura *textura_de(struct cliente *c, uint32_t id) {
    for (int i = 0; i < c->ntex; i++)
        if (c->tex[i].id == id) return &c->tex[i];
    return NULL;
}

static struct memoria *memoria_de(struct cliente *c, uint32_t id) {
    for (int i = 0; i < c->nmem; i++)
        if (c->mem[i].id == id) return &c->mem[i];
    return NULL;
}

static void parametros_textura(void) {
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
}

/* Sube `w` x `h` píxeles con paso `linea` bytes a (x, y) de la textura ligada. */
static void subir(int x, int y, int w, int h, const uint8_t *px, uint64_t linea) {
    if (linea % 4 == 0) {
        glPixelStorei(GL_UNPACK_ROW_LENGTH, (GLint)(linea / 4));
        glTexSubImage2D(GL_TEXTURE_2D, 0, x, y, w, h, GL_RGBA, GL_UNSIGNED_BYTE, px);
        glPixelStorei(GL_UNPACK_ROW_LENGTH, 0);
        return;
    }
    /* Un paso que no es de píxeles enteros: fila a fila por un búfer. */
    size_t fila = (size_t)w * 4;
    if (cap_temporal < fila) {
        temporal = realloc(temporal, fila);
        cap_temporal = fila;
    }
    for (int j = 0; j < h; j++) {
        memcpy(temporal, px + (uint64_t)j * linea, fila);
        glTexSubImage2D(GL_TEXTURE_2D, 0, x, y + j, w, 1, GL_RGBA, GL_UNSIGNED_BYTE, temporal);
    }
}

static int rect_ok(int x, int y, int w, int h) {
    return w >= 0 && h >= 0 && w <= MAX_PROTO_LADO && h <= MAX_PROTO_LADO && x > -MAX_COORD && x < MAX_COORD &&
           y > -MAX_COORD && y < MAX_COORD;
}

static double ahora_us(clockid_t r) { return ahora(r) * 1000.0; }

/* El marco del cliente, de `ancho` x `alto`. */
static int poner_marco(struct cliente *c, int ancho_m, int alto_m) {
    if (c->marco && c->ancho == ancho_m && c->alto == alto_m) return 1;
    int cuantos = exacta ? 2 : 1;
    if (c->marco) {
        GLuint f[2] = {c->fbo, c->fbo2}, t[2] = {c->marco, c->marco2};
        glDeleteFramebuffers(2, f);
        glDeleteTextures(2, t);
        c->fbo = c->fbo2 = c->marco = c->marco2 = 0;
        c->bytes_tex -= (uint64_t)c->ancho * c->alto * 4 * cuantos;
    }
    c->bytes_tex += (uint64_t)ancho_m * alto_m * 4 * cuantos;
    if (c->bytes_tex > MAX_BYTES_TEXTURAS) return mal(c, E_LIMITE, "demasiada memoria de GPU");
    for (int k = 0; k < cuantos; k++) {
        GLuint *m = k ? &c->marco2 : &c->marco, *f = k ? &c->fbo2 : &c->fbo;
        glGenTextures(1, m);
        glBindTexture(GL_TEXTURE_2D, *m);
        parametros_textura();
        glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA8, ancho_m, alto_m, 0, GL_RGBA, GL_UNSIGNED_BYTE, NULL);
        glGenFramebuffers(1, f);
        glBindFramebuffer(GL_FRAMEBUFFER, *f);
        glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, *m, 0);
        if (glCheckFramebufferStatus(GL_FRAMEBUFFER) != GL_FRAMEBUFFER_COMPLETE)
            return mal(c, E_GL, "el cuadro no se puede pintar");
        glDisable(GL_SCISSOR_TEST);
        glClearColor(0, 0, 0, 0);
        glClear(GL_COLOR_BUFFER_BIT);
    }
    c->ancho = ancho_m, c->alto = alto_m;
    return 1;
}

static void clear_color(uint32_t argb) {
    /* El cuadro guarda los bytes como la memoria: B, G, R, A. */
    glClearColor((argb & 0xFF) / 255.0f, ((argb >> 8) & 0xFF) / 255.0f, ((argb >> 16) & 0xFF) / 255.0f,
                 (argb >> 24) / 255.0f);
}

static int cuadro(struct cliente *c, struct lector *l) {
    double cpu0 = ahora_us(CLOCK_THREAD_CPUTIME_ID), pared0 = ahora_us(CLOCK_MONOTONIC);
    uint32_t numero = u32(l);
    int32_t ancho_m = i32(l), alto_m = i32(l);
    uint32_t fondo = u32(l), banderas = u32(l), n_danos = u32(l), n_capas = u32(l);
    if (l->malo) return mal(c, E_MENSAJE, "CUADRO corto");
    if (ancho_m < 1 || alto_m < 1 || ancho_m > max_textura || alto_m > max_textura)
        return mal(c, E_LIMITE, "medidas del cuadro fuera de lo posible");
    if (banderas & ~1u) return mal(c, E_MENSAJE, "banderas desconocidas");
    if (n_danos > MAX_DANOS || n_capas > MAX_CAPAS) return mal(c, E_LIMITE, "demasiados daños o capas");
    static int32_t danos[MAX_DANOS][4];
    for (uint32_t i = 0; i < n_danos; i++) {
        for (int k = 0; k < 4; k++) danos[i][k] = i32(l);
        if (!rect_ok(danos[i][0], danos[i][1], danos[i][2], danos[i][3])) return mal(c, E_LIMITE, "un daño imposible");
    }
    static struct capa capas[MAX_CAPAS];
    int n_img = 0;
    for (uint32_t k = 0; k < n_capas; k++) {
        struct capa *p = &capas[k];
        memset(p, 0, sizeof *p);
        p->tipo = u32(l);
        p->x = i32(l), p->y = i32(l), p->w = i32(l), p->h = i32(l);
        p->ox = i32(l), p->oy = i32(l);
        uint32_t op = u32(l), transf = u32(l), con_esq = u32(l);
        p->ex = i32(l), p->ey = i32(l), p->ew = i32(l), p->eh = i32(l);
        if (l->malo) return mal(c, E_MENSAJE, "capa corta");
        if (!rect_ok(p->x, p->y, p->w, p->h) || !rect_ok(p->ox, p->oy, 0, 0) || !rect_ok(p->ex, p->ey, p->ew, p->eh))
            return mal(c, E_LIMITE, "una capa fuera de lo posible");
        if (op > 255 || con_esq > 3) return mal(c, E_MENSAJE, "opacidad o banderas malas");
        if (transf != 0) return mal(c, E_MENSAJE, "transformación que no se sabe hacer");
        p->opacidad = op, p->con_esq = con_esq & 1, p->saltar = con_esq >> 1;
        if (p->tipo == P_SOMBRA) {
            p->vx = i32(l), p->vy = i32(l), p->vw = i32(l), p->vh = i32(l), p->radio = i32(l);
            if (l->malo) return mal(c, E_MENSAJE, "sombra corta");
            if (!rect_ok(p->vx, p->vy, p->vw, p->vh) || p->radio < 0 || p->radio > MAX_PROTO_LADO)
                return mal(c, E_LIMITE, "sombra imposible");
        } else if (p->tipo == P_IMAGEN) {
            uint32_t formato = u32(l);
            if (formato > 1) return mal(c, E_MENSAJE, "formato desconocido");
            if (p->w < 1 || p->h < 1 || p->w > max_textura || p->h > max_textura)
                return mal(c, E_LIMITE, "imagen de medidas imposibles");
            const uint8_t *px = bytes(l, (uint64_t)p->w * p->h * 4);
            if (!px) return mal(c, E_MENSAJE, "imagen sin sus píxeles");
            p->forzar_alfa = formato != 0;
            p->ox = p->x, p->oy = p->y;
            if (n_img == n_imagenes) {
                imagenes = realloc(imagenes, sizeof(GLuint) * (n_imagenes + 1));
                glGenTextures(1, &imagenes[n_imagenes++]);
            }
            p->tex = imagenes[n_img++];
            glBindTexture(GL_TEXTURE_2D, p->tex);
            parametros_textura();
            glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA8, p->w, p->h, 0, GL_RGBA, GL_UNSIGNED_BYTE, px);
        } else if (p->tipo == P_SUPERFICIE) {
            uint32_t id = u32(l), w = u32(l), h = u32(l), formato = u32(l), fuente = u32(l), mem = u32(l);
            uint64_t desp = u32(l);
            desp |= (uint64_t)u32(l) << 32;
            uint64_t linea = u32(l);
            uint32_t n_sub = u32(l);
            if (l->malo) return mal(c, E_MENSAJE, "superficie corta");
            if (id == 0 || w < 1 || h < 1 || w > (uint32_t)max_textura || h > (uint32_t)max_textura)
                return mal(c, E_SUPERFICIE, "superficie de medidas imposibles");
            if (formato > 1 || fuente > 1 || n_sub > MAX_SUBIDAS) return mal(c, E_MENSAJE, "superficie mala");
            /* Lo que se pinta, dentro de la superficie. */
            if ((int64_t)p->x < p->ox || (int64_t)p->y < p->oy || (int64_t)p->x + p->w > (int64_t)p->ox + w ||
                (int64_t)p->y + p->h > (int64_t)p->oy + h)
                return mal(c, E_SUPERFICIE, "una capa que lee fuera de su superficie");
            const uint8_t *base = NULL;
            if (fuente == 1) {
                struct memoria *m = memoria_de(c, mem);
                if (!m) return mal(c, E_MEMORIA, "memoria que no existe");
                if (linea < (uint64_t)w * 4 || linea > (uint64_t)MAX_PROTO_LADO * 16)
                    return mal(c, E_MEMORIA, "paso imposible");
                uint64_t fin = (uint64_t)(h - 1) * linea + (uint64_t)w * 4;
                if (desp > m->tam || fin > m->tam - desp) return mal(c, E_MEMORIA, "el búfer se sale de su memoria");
                base = m->base + desp;
            }
            struct textura *t = textura_de(c, id);
            if (!t) {
                if (c->ntex == MAX_SUPERFICIES) return mal(c, E_LIMITE, "demasiadas superficies");
                if (c->ntex % 64 == 0) c->tex = realloc(c->tex, sizeof *c->tex * (c->ntex + 64));
                t = &c->tex[c->ntex++];
                memset(t, 0, sizeof *t);
                t->id = id;
                glGenTextures(1, &t->tex);
            }
            glBindTexture(GL_TEXTURE_2D, t->tex);
            if (t->ancho != w || t->alto != h) {
                c->bytes_tex += (uint64_t)w * h * 4;
                c->bytes_tex -= (uint64_t)t->ancho * t->alto * 4;
                if (c->bytes_tex > MAX_BYTES_TEXTURAS) return mal(c, E_LIMITE, "demasiada memoria de GPU");
                parametros_textura();
                glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA8, w, h, 0, GL_RGBA, GL_UNSIGNED_BYTE, NULL);
                t->ancho = w, t->alto = h;
            }
            for (uint32_t s = 0; s < n_sub; s++) {
                int32_t sx = i32(l), sy = i32(l), sw = i32(l), sh = i32(l);
                if (l->malo) return mal(c, E_MENSAJE, "subida corta");
                if (sx < 0 || sy < 0 || sw < 1 || sh < 1 || (uint32_t)sx + sw > w || (uint32_t)sy + sh > h)
                    return mal(c, E_SUPERFICIE, "una subida fuera de su superficie");
                if (fuente == 1) {
                    subir(sx, sy, sw, sh, base + (uint64_t)sy * linea + (uint64_t)sx * 4, linea);
                } else {
                    const uint8_t *px = bytes(l, (uint64_t)sw * sh * 4);
                    if (!px) return mal(c, E_MENSAJE, "subida sin sus píxeles");
                    subir(sx, sy, sw, sh, px, (uint64_t)sw * 4);
                }
            }
            p->tex = t->tex;
            p->forzar_alfa = formato != 0;
        } else {
            return mal(c, E_MENSAJE, "tipo de capa desconocido");
        }
    }
    if (l->i != l->n) return mal(c, E_MENSAJE, "bytes de más al final del cuadro");
    if (!poner_marco(c, ancho_m, alto_m)) return 0;
    if (glGetError() != GL_NO_ERROR) return mal(c, E_GL, "GL dio un error al subir (¿sin memoria?)");

    /* Componer solo los daños, como la CPU. Con la mezcla exacta, cada capa se pinta en el segundo cuadro leyendo el
     * primero y lo pintado se copia de vuelta. */
    glViewport(0, 0, ancho_m, alto_m);
    glEnable(GL_SCISSOR_TEST);
    glBlendFunc(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);
    glActiveTexture(GL_TEXTURE1);
    glBindTexture(GL_TEXTURE_2D, exacta ? c->marco : 0); /* sin mezcla exacta, nada: el cuadro es el destino */
    glActiveTexture(GL_TEXTURE0);
    for (int k = 0; k < 2; k++) {
        GLuint p = k ? s_sombra : s_capa;
        glUseProgram(p);
        glUniform1i(glGetUniformLocation(p, "exacta"), exacta);
        glUniform1i(glGetUniformLocation(p, "dst"), 1);
        glUniform1i(glGetUniformLocation(p, "tex"), 0);
    }
    for (uint32_t i = 0; i < n_danos; i++) {
        int64_t x0 = danos[i][0] > 0 ? danos[i][0] : 0, y0 = danos[i][1] > 0 ? danos[i][1] : 0;
        int64_t x1 = (int64_t)danos[i][0] + danos[i][2], y1 = (int64_t)danos[i][1] + danos[i][3];
        if (x1 > ancho_m) x1 = ancho_m;
        if (y1 > alto_m) y1 = alto_m;
        if (x1 <= x0 || y1 <= y0) continue;
        glBindFramebuffer(GL_FRAMEBUFFER, c->fbo);
        glScissor(x0, y0, x1 - x0, y1 - y0);
        glDisable(GL_BLEND);
        clear_color(fondo);
        glClear(GL_COLOR_BUFFER_BIT);
        if (!exacta) glEnable(GL_BLEND);
        for (uint32_t k = 0; k < n_capas; k++) {
            struct capa *p = &capas[k];
            int64_t a0 = p->x > x0 ? p->x : x0, b0 = p->y > y0 ? p->y : y0;
            int64_t a1 = (int64_t)p->x + p->w < x1 ? (int64_t)p->x + p->w : x1;
            int64_t b1 = (int64_t)p->y + p->h < y1 ? (int64_t)p->y + p->h : y1;
            if (a1 <= a0 || b1 <= b0) continue;
            if (exacta) {
                glBindFramebuffer(GL_FRAMEBUFFER, c->fbo2);
                glScissor(a0, b0, a1 - a0, b1 - b0);
            }
            if (p->tipo == P_SOMBRA) {
                glUseProgram(s_sombra);
                glUniform4i(glGetUniformLocation(s_sombra, "v"), p->vx, p->vy, p->vw, p->vh);
                glUniform1i(glGetUniformLocation(s_sombra, "radio"), p->radio);
                rect3(s_sombra, p->x, p->y, p->w, p->h, ancho_m, alto_m);
            } else {
                glUseProgram(s_capa);
                glBindTexture(GL_TEXTURE_2D, p->tex);
                glUniform2i(glGetUniformLocation(s_capa, "origen"), p->ox, p->oy);
                glUniform1i(glGetUniformLocation(s_capa, "forzar"), p->forzar_alfa);
                glUniform1i(glGetUniformLocation(s_capa, "opacidad"), p->opacidad);
                glUniform1i(glGetUniformLocation(s_capa, "con_esq"), p->con_esq);
                glUniform1i(glGetUniformLocation(s_capa, "saltar"), p->saltar);
                glUniform4i(glGetUniformLocation(s_capa, "esq"), p->ex, p->ey, p->ew, p->eh);
                rect3(s_capa, p->x, p->y, p->w, p->h, ancho_m, alto_m);
            }
            if (exacta) {
                glBindFramebuffer(GL_READ_FRAMEBUFFER, c->fbo2);
                glBindFramebuffer(GL_DRAW_FRAMEBUFFER, c->fbo);
                glBlitFramebuffer(a0, b0, a1, b1, a0, b0, a1, b1, GL_COLOR_BUFFER_BIT, GL_NEAREST);
            }
        }
        if (banderas & 1) {
            glBindFramebuffer(GL_FRAMEBUFFER, c->fbo);
            glScissor(x0, y0, x1 - x0, y1 - y0);
            glDisable(GL_BLEND);
            clear_color(0xFF000000u);
            glClear(GL_COLOR_BUFFER_BIT);
        }
    }
    glDisable(GL_SCISSOR_TEST);
    glDisable(GL_BLEND);
    if (glGetError() != GL_NO_ERROR) return mal(c, E_GL, "GL dio un error al componer");
    if (kms.activo && n_danos) kms_presentar(c);
    else glFlush();
    c->cuadros++;
    uint32_t r[3] = {numero, (uint32_t)(ahora_us(CLOCK_THREAD_CPUTIME_ID) - cpu0),
                     (uint32_t)(ahora_us(CLOCK_MONOTONIC) - pared0)};
    if (!responder(c, P_HECHO, r, 3, NULL, 0)) return mal(c, E_LENTO, "no lee sus respuestas");
    return 1;
}

/* Un mensaje entero. 0: el cliente se cerró. */
static int atender(struct cliente *c, const uint8_t *m, uint32_t largo) {
    struct lector l = {m + 8, largo - 8, 0, 0};
    uint32_t tipo;
    memcpy(&tipo, m, 4);
    if (!c->saludado && tipo != P_HOLA) return mal(c, E_ORDEN, "lo primero es HOLA");
    switch (tipo) {
    case P_HOLA: {
        uint32_t v = u32(&l);
        u32(&l), u32(&l);
        if (l.malo || l.i != l.n) return mal(c, E_MENSAJE, "HOLA malo");
        if (c->saludado) return mal(c, E_ORDEN, "HOLA repetido");
        if (v != P_VERSION) return mal(c, E_VERSION, "versión del protocolo desconocida");
        c->saludado = 1;
        uint32_t r[3] = {P_VERSION, (uint32_t)max_textura,
                         (permitir_leer ? P_LISTO_LEER : 0) | (c->es_unix ? P_LISTO_MEMORIA : 0)};
        return responder(c, P_LISTO, r, 3, NULL, 0) ? 1 : mal(c, E_LENTO, "no lee sus respuestas");
    }
    case P_MEMORIA: {
        uint32_t id = u32(&l);
        uint64_t tam = u32(&l);
        tam |= (uint64_t)u32(&l) << 32;
        if (l.malo || l.i != l.n) return mal(c, E_MENSAJE, "MEMORIA mala");
        if (!c->es_unix) return mal(c, E_MEMORIA, "sin memoria compartida por este canal");
        if (!c->nfds) return mal(c, E_MEMORIA, "MEMORIA sin su descriptor");
        int fd = c->fds[0];
        memmove(c->fds, c->fds + 1, sizeof(int) * --c->nfds);
        struct stat st;
        int sellos = fcntl(fd, F_GET_SEALS);
        int bien = id && !memoria_de(c, id) && c->nmem < MAX_MEMORIAS && tam > 0 && tam <= MAX_MEMORIA &&
                   !fstat(fd, &st) && (uint64_t)st.st_size >= tam && sellos >= 0 && (sellos & F_SEAL_SHRINK);
        void *p = bien ? mmap(NULL, tam, PROT_READ, MAP_SHARED, fd, 0) : MAP_FAILED;
        close(fd);
        if (p == MAP_FAILED)
            return mal(c, E_MEMORIA, "memoria mala (id repetido, tamaño, o sin sellar contra encoger)");
        c->mem[c->nmem++] = (struct memoria){id, p, tam};
        return 1;
    }
    case P_OLVIDAR_MEMORIA: {
        uint32_t id = u32(&l);
        if (l.malo || l.i != l.n) return mal(c, E_MENSAJE, "OLVIDAR_MEMORIA mala");
        struct memoria *m = memoria_de(c, id);
        if (!m) return mal(c, E_MEMORIA, "olvidar una memoria que no existe");
        munmap((void *)m->base, m->tam);
        *m = c->mem[--c->nmem];
        return 1;
    }
    case P_OLVIDAR: {
        uint32_t id = u32(&l);
        if (l.malo || l.i != l.n) return mal(c, E_MENSAJE, "OLVIDAR malo");
        struct textura *t = textura_de(c, id);
        if (!t) return mal(c, E_SUPERFICIE, "olvidar una superficie que no existe");
        glDeleteTextures(1, &t->tex);
        c->bytes_tex -= (uint64_t)t->ancho * t->alto * 4;
        *t = c->tex[--c->ntex];
        return 1;
    }
    case P_CUADRO:
        return cuadro(c, &l);
    case P_LEER: {
        int32_t x = i32(&l), y = i32(&l), w = i32(&l), h = i32(&l);
        if (l.malo || l.i != l.n) return mal(c, E_MENSAJE, "LEER malo");
        if (!permitir_leer) return mal(c, E_LEER, "leer el cuadro no está permitido");
        if (!c->marco || x < 0 || y < 0 || w < 1 || h < 1 || (int64_t)x + w > c->ancho || (int64_t)y + h > c->alto)
            return mal(c, E_LIMITE, "LEER fuera del cuadro");
        size_t n = (size_t)w * h * 4;
        uint8_t *px = malloc(n);
        if (!px) return mal(c, E_LIMITE, "sin memoria");
        glBindFramebuffer(GL_FRAMEBUFFER, c->fbo);
        glPixelStorei(GL_PACK_ALIGNMENT, 4);
        glReadPixels(x, y, w, h, GL_RGBA, GL_UNSIGNED_BYTE, px);
        uint32_t r[4] = {(uint32_t)x, (uint32_t)y, (uint32_t)w, (uint32_t)h};
        int bien = responder(c, P_PIXELES, r, 4, px, n);
        free(px);
        return bien ? 1 : mal(c, E_LENTO, "no lee sus respuestas");
    }
    default:
        return mal(c, E_ORDEN, "orden desconocida");
    }
}

/* Lee lo que haya y atiende los mensajes enteros. 0: el cliente se cerró. */
static int leer_cliente(struct cliente *c) {
    if (c->cap - c->tengo < 65536) {
        size_t nueva = c->cap ? c->cap * 2 : 1 << 20;
        while (nueva - c->tengo < 65536) nueva *= 2;
        if (nueva > MAX_MENSAJE + (1 << 20)) nueva = MAX_MENSAJE + (1 << 20);
        uint8_t *b = realloc(c->buf, nueva);
        if (!b) return mal(c, E_LIMITE, "sin memoria");
        c->buf = b, c->cap = nueva;
    }
    if (c->cap == c->tengo) return mal(c, E_LIMITE, "mensaje demasiado largo");
    struct iovec iov = {c->buf + c->tengo, c->cap - c->tengo};
    union {
        char b[CMSG_SPACE(sizeof(int) * MAX_FDS)];
        struct cmsghdr al;
    } control;
    struct msghdr h = {0};
    h.msg_iov = &iov, h.msg_iovlen = 1;
    if (c->es_unix) h.msg_control = control.b, h.msg_controllen = sizeof control.b;
    ssize_t n = recvmsg(c->fd, &h, MSG_DONTWAIT | MSG_CMSG_CLOEXEC);
    if (n < 0 && (errno == EAGAIN || errno == EINTR)) return 1;
    if (c->es_unix) {
        for (struct cmsghdr *cm = CMSG_FIRSTHDR(&h); cm; cm = CMSG_NXTHDR(&h, cm)) {
            if (cm->cmsg_level != SOL_SOCKET || cm->cmsg_type != SCM_RIGHTS) continue;
            int k = (cm->cmsg_len - CMSG_LEN(0)) / sizeof(int);
            for (int i = 0; i < k; i++) {
                int fd;
                memcpy(&fd, CMSG_DATA(cm) + i * sizeof(int), sizeof fd);
                if (c->nfds < MAX_FDS) c->fds[c->nfds++] = fd;
                else close(fd);
            }
        }
        if (h.msg_flags & MSG_CTRUNC) return mal(c, E_LIMITE, "demasiados descriptores");
    }
    if (n <= 0) {
        fprintf(stderr, "componer_gl: cliente %d: se fue tras %lu cuadros\n", c->fd, c->cuadros);
        cerrar_cliente(c);
        return 0;
    }
    c->tengo += n;
    size_t i = 0;
    while (c->tengo - i >= 8) {
        uint32_t largo;
        memcpy(&largo, c->buf + i + 4, 4);
        if (largo < 8 || largo % 4 || largo > MAX_MENSAJE) return mal(c, E_MENSAJE, "cabecera de mensaje mala");
        if (c->tengo - i < largo) break;
        /* Si se cierra al atender, `c` ya no existe. */
        if (!atender(c, c->buf + i, largo)) return 0;
        i += largo;
    }
    memmove(c->buf, c->buf + i, c->tengo - i);
    c->tengo -= i;
    c->desde = c->tengo ? (c->desde ? c->desde : ahora(CLOCK_MONOTONIC)) : 0;
    return 1;
}

static int escuchar(const char *dir, int *es_unix) {
    int s;
    if (!strncmp(dir, "unix:", 5)) {
        struct sockaddr_un a = {.sun_family = AF_UNIX};
        if (strlen(dir + 5) >= sizeof a.sun_path) fallo(2, "ruta del socket demasiado larga");
        strcpy(a.sun_path, dir + 5);
        unlink(a.sun_path);
        s = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
        if (s < 0 || bind(s, (struct sockaddr *)&a, sizeof a)) fallo(3, "no se puede escuchar en el socket de Unix");
        *es_unix = 1;
    } else if (!strncmp(dir, "tcp:", 4)) {
        char ip[64];
        const char *dp = strrchr(dir + 4, ':');
        if (!dp || dp - (dir + 4) >= (long)sizeof ip) fallo(2, "tcp:IP:PUERTO");
        memcpy(ip, dir + 4, dp - (dir + 4));
        ip[dp - (dir + 4)] = 0;
        struct sockaddr_in a = {.sin_family = AF_INET, .sin_port = htons(atoi(dp + 1))};
        if (inet_pton(AF_INET, ip, &a.sin_addr) != 1) fallo(2, "IP mala");
        s = socket(AF_INET, SOCK_STREAM | SOCK_CLOEXEC, 0);
        int uno = 1;
        setsockopt(s, SOL_SOCKET, SO_REUSEADDR, &uno, sizeof uno);
        if (s < 0 || bind(s, (struct sockaddr *)&a, sizeof a)) fallo(3, "no se puede escuchar por TCP");
        *es_unix = 0;
    } else {
        fallo(2, "--servir unix:RUTA o tcp:IP:PUERTO");
    }
    if (listen(s, 8)) fallo(3, "listen");
    return s;
}

static int servir(const char *dir, const char *dispositivo, int sin_dispositivo, const char *salida,
                  const char *tarjeta) {
    signal(SIGPIPE, SIG_IGN);
    if (strcmp(salida, "nada") && strcmp(salida, "kms")) fallo(2, "--salida nada o kms");
    kms.activo = !strcmp(salida, "kms");
    PFNEGLGETPLATFORMDISPLAYEXTPROC plataforma =
        (PFNEGLGETPLATFORMDISPLAYEXTPROC)eglGetProcAddress("eglGetPlatformDisplayEXT");
    if (!plataforma) fallo(3, "EGL sin eglGetPlatformDisplayEXT");
    EGLDisplay dpy;
    if (kms.activo) {
        kms.fd = open(tarjeta, O_RDWR | O_CLOEXEC);
        if (kms.fd < 0) fallo(3, "no se abre la tarjeta para KMS");
        kms_buscar();
        kms.gbm = gbm_create_device(kms.fd);
        if (!kms.gbm) fallo(3, "GBM no acepta la tarjeta");
        dpy = plataforma(EGL_PLATFORM_GBM_KHR, kms.gbm, NULL);
    } else if (sin_dispositivo) {
        dpy = plataforma(EGL_PLATFORM_SURFACELESS_MESA, EGL_DEFAULT_DISPLAY, NULL);
    } else {
        int fd = open(dispositivo, O_RDWR | O_CLOEXEC);
        if (fd < 0) fallo(3, "no se abre el dispositivo de la GPU");
        struct stat st;
        if (fstat(fd, &st) || !S_ISCHR(st.st_mode) || major(st.st_rdev) != 226) fallo(3, "eso no es una GPU (DRM)");
        struct gbm_device *gbm = gbm_create_device(fd);
        if (!gbm) fallo(3, "GBM no acepta el dispositivo");
        dpy = plataforma(EGL_PLATFORM_GBM_KHR, gbm, NULL);
    }
    EGLint mayor, menor;
    if (dpy == EGL_NO_DISPLAY || !eglInitialize(dpy, &mayor, &menor)) fallo(3, "EGL no arranca");
    eglBindAPI(EGL_OPENGL_ES_API);
    const EGLint atributos[] = {EGL_CONTEXT_CLIENT_VERSION, 3, EGL_NONE};
    EGLConfig config = EGL_NO_CONFIG_KHR;
    if (kms.activo) {
        const EGLint pide[] = {EGL_SURFACE_TYPE, EGL_WINDOW_BIT, EGL_RED_SIZE, 8, EGL_GREEN_SIZE, 8, EGL_BLUE_SIZE, 8,
                               EGL_RENDERABLE_TYPE, EGL_OPENGL_ES3_BIT, EGL_NONE};
        EGLConfig cs[64];
        EGLint n = 0;
        eglChooseConfig(dpy, pide, cs, 64, &n);
        for (int i = 0; i < n && config == EGL_NO_CONFIG_KHR; i++) {
            EGLint vis;
            if (eglGetConfigAttrib(dpy, cs[i], EGL_NATIVE_VISUAL_ID, &vis) && vis == GBM_FORMAT_XRGB8888) config = cs[i];
        }
        if (config == EGL_NO_CONFIG_KHR) fallo(3, "EGL sin configuración XRGB8888 para la pantalla");
    }
    EGLContext ctx = eglCreateContext(dpy, config, EGL_NO_CONTEXT, atributos);
    if (ctx == EGL_NO_CONTEXT) fallo(3, "sin contexto de GLES 3");
    if (kms.activo) {
        kms.sup = gbm_surface_create(kms.gbm, kms.modo.hdisplay, kms.modo.vdisplay, GBM_FORMAT_XRGB8888,
                                     GBM_BO_USE_SCANOUT | GBM_BO_USE_RENDERING);
        if (!kms.sup) fallo(3, "GBM no da la superficie de la pantalla");
        kms.es = eglCreateWindowSurface(dpy, config, (EGLNativeWindowType)kms.sup, NULL);
        if (kms.es == EGL_NO_SURFACE || !eglMakeCurrent(dpy, kms.es, kms.es, ctx)) fallo(3, "EGL no pinta en la pantalla");
    } else if (!eglMakeCurrent(dpy, EGL_NO_SURFACE, EGL_NO_SURFACE, ctx)) {
        fallo(3, "sin contexto de GLES 3 sin superficie");
    }
    const char *quien = (const char *)glGetString(GL_RENDERER);
    printf("componer_gl: servidor; GL_RENDERER %s; %s\n", quien, (const char *)glGetString(GL_VERSION));
    if (!sin_dispositivo && quien && (strstr(quien, "llvmpipe") || strstr(quien, "softpipe")))
        fallo(3, "se pidió una GPU y Mesa pinta con la CPU");
    glGetIntegerv(GL_MAX_TEXTURE_SIZE, &max_textura);
    GLint rb = 0;
    glGetIntegerv(GL_MAX_RENDERBUFFER_SIZE, &rb);
    if (rb && rb < max_textura) max_textura = rb;
    if (max_textura > MAX_PROTO_LADO) max_textura = MAX_PROTO_LADO;
    static const float esquinas_q[] = {0, 0, 1, 0, 0, 1, 1, 1};
    glGenBuffers(1, &s_vbo);
    glBindBuffer(GL_ARRAY_BUFFER, s_vbo);
    glBufferData(GL_ARRAY_BUFFER, sizeof esquinas_q, esquinas_q, GL_STATIC_DRAW);
    glVertexAttribPointer(0, 2, GL_FLOAT, GL_FALSE, 0, 0);
    glEnableVertexAttribArray(0);
    s_capa = programa3(fs_capa);
    s_sombra = programa3(fs_sombra3);
    s_presentar = programa3(fs_presentar);
    glPixelStorei(GL_UNPACK_ALIGNMENT, 4);

    int es_unix = 0;
    int s = escuchar(dir, &es_unix);
    printf("componer_gl: escuchando en %s\n", dir);
    fflush(stdout);
    for (;;) {
        struct pollfd pf[65];
        struct cliente *de[65];
        int n = 0;
        pf[n] = (struct pollfd){s, POLLIN, 0};
        de[n++] = NULL;
        for (int i = 0; i < max_clientes; i++)
            if (clientes[i]) {
                pf[n] = (struct pollfd){clientes[i]->fd, POLLIN, 0};
                de[n++] = clientes[i];
            }
        if (poll(pf, n, 1000) < 0 && errno != EINTR) fallo(3, "poll");
        double t = ahora(CLOCK_MONOTONIC);
        for (int i = 1; i < n; i++) {
            if (pf[i].revents) {
                if (!leer_cliente(de[i])) continue;
            }
            if (de[i]->desde && t - de[i]->desde > 5000) mal(de[i], E_LENTO, "un mensaje a medias más de 5 s");
        }
        if (pf[0].revents & POLLIN) {
            int fd = accept4(s, NULL, NULL, SOCK_CLOEXEC);
            if (fd < 0) continue;
            struct timeval plazo = {2, 0};
            setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &plazo, sizeof plazo);
            if (!es_unix) {
                int uno = 1;
                setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &uno, sizeof uno);
            }
            int hueco = -1;
            for (int i = 0; i < max_clientes && hueco < 0; i++)
                if (!clientes[i]) hueco = i;
            struct cliente *c = calloc(1, sizeof *c);
            if (!c) {
                close(fd);
                continue;
            }
            c->fd = fd, c->es_unix = es_unix;
            if (hueco < 0) {
                mal(c, E_OCUPADO, "ocupado: ya hay demasiados clientes");
                continue;
            }
            clientes[hueco] = c;
            fprintf(stderr, "componer_gl: cliente %d: llega\n", fd);
        }
    }    return 0;
}

static int medir(int argc, char **argv) {
    const char *dispositivo = "/dev/dri/renderD128", *modo = "escritorio";
    int cuadros = 300, sin_dispositivo = 0;
    for (int i = 1; i < argc; i++) {
        const char *a = argv[i], *v = i + 1 < argc ? argv[i + 1] : NULL;
        char *fin = NULL;
        if (!strcmp(a, "--sin-dispositivo")) {
            sin_dispositivo = 1;
            continue;
        }
        if (!v) fallo(2, "falta el valor de un argumento");
        i++;
        if (!strcmp(a, "--dispositivo")) dispositivo = v;
        else if (!strcmp(a, "--modo")) modo = v;
        else if (!strcmp(a, "--ancho") || !strcmp(a, "--alto") || !strcmp(a, "--cuadros")) {
            long n = strtol(v, &fin, 10);
            if (!*v || *fin) fallo(2, "un número que no es un número");
            if (!strcmp(a, "--cuadros")) {
                if (n < 1 || n > MAX_CUADROS) fallo(2, "--cuadros va de 1 a 100000");
                cuadros = n;
            } else {
                if (n < 1 || n > MAX_LADO) fallo(2, "las medidas van de 1 a 8192");
                *(!strcmp(a, "--ancho") ? &ancho : &alto) = n;
            }
        } else fallo(2, "argumento desconocido");
    }
    int m_fondo = !strcmp(modo, "fondo"), m_subida = !strcmp(modo, "subida"), m_lectura = !strcmp(modo, "lectura");
    if (!m_fondo && !m_subida && !m_lectura && strcmp(modo, "escritorio")) fallo(2, "modo desconocido");
    if (ancho < 1920 || alto < 1080) fallo(2, "la escena mide 1920 x 1080 como poco");

    PFNEGLGETPLATFORMDISPLAYEXTPROC plataforma =
        (PFNEGLGETPLATFORMDISPLAYEXTPROC)eglGetProcAddress("eglGetPlatformDisplayEXT");
    if (!plataforma) fallo(3, "EGL sin eglGetPlatformDisplayEXT");
    EGLDisplay dpy;
    if (sin_dispositivo) {
        dpy = plataforma(EGL_PLATFORM_SURFACELESS_MESA, EGL_DEFAULT_DISPLAY, NULL);
    } else {
        int fd = open(dispositivo, O_RDWR | O_CLOEXEC);
        if (fd < 0) fallo(3, "no se abre el dispositivo de la GPU");
        /* Que sea un nodo de DRM (número mayor 226): con otra cosa, Mesa caería en la CPU sin decir nada. */
        struct stat st;
        if (fstat(fd, &st) || !S_ISCHR(st.st_mode) || major(st.st_rdev) != 226) fallo(3, "eso no es una GPU (DRM)");
        struct gbm_device *gbm = gbm_create_device(fd);
        if (!gbm) fallo(3, "GBM no acepta el dispositivo");
        dpy = plataforma(EGL_PLATFORM_GBM_KHR, gbm, NULL);
    }
    EGLint mayor, menor;
    if (dpy == EGL_NO_DISPLAY || !eglInitialize(dpy, &mayor, &menor)) fallo(3, "EGL no arranca");
    eglBindAPI(EGL_OPENGL_ES_API);
    const EGLint atributos[] = {EGL_CONTEXT_CLIENT_VERSION, 2, EGL_NONE};
    EGLContext ctx = eglCreateContext(dpy, EGL_NO_CONFIG_KHR, EGL_NO_CONTEXT, atributos);
    if (ctx == EGL_NO_CONTEXT || !eglMakeCurrent(dpy, EGL_NO_SURFACE, EGL_NO_SURFACE, ctx))
        fallo(3, "sin contexto de GLES2 sin superficie");
    const char *quien = (const char *)glGetString(GL_RENDERER);
    printf("componer_gl: GL_RENDERER %s; %s\n", quien, (const char *)glGetString(GL_VERSION));
    if (!sin_dispositivo && quien && (strstr(quien, "llvmpipe") || strstr(quien, "softpipe")))
        fallo(3, "se pidió una GPU y Mesa pinta con la CPU");

    /* El cuadro: una textura de la pantalla entera, de destino. */
    GLuint destino, fbo;
    glGenTextures(1, &destino);
    glBindTexture(GL_TEXTURE_2D, destino);
    glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA, ancho, alto, 0, GL_RGBA, GL_UNSIGNED_BYTE, NULL);
    glGenFramebuffers(1, &fbo);
    glBindFramebuffer(GL_FRAMEBUFFER, fbo);
    glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, destino, 0);
    if (glCheckFramebufferStatus(GL_FRAMEBUFFER) != GL_FRAMEBUFFER_COMPLETE) fallo(3, "el cuadro no se puede pintar");

    static const float esquinas[] = {0, 0, 1, 0, 0, 1, 1, 1};
    GLuint vbo;
    glGenBuffers(1, &vbo);
    glBindBuffer(GL_ARRAY_BUFFER, vbo);
    glBufferData(GL_ARRAY_BUFFER, sizeof esquinas, esquinas, GL_STATIC_DRAW);
    glVertexAttribPointer(0, 2, GL_FLOAT, GL_FALSE, 0, 0);
    glEnableVertexAttribArray(0);
    p_fondo = programa(fs_fondo);
    p_ventana = programa(fs_ventana);
    p_sombra = programa(fs_sombra);

    for (int i = 0; i < 4; i++) {
        struct ventana *v = &ventanas[i];
        v->px = malloc((size_t)v->w * v->h * 4);
        if (!v->px) fallo(3, "sin memoria");
        pintar_ventana_cpu(v, 0);
        glGenTextures(1, &v->tex);
        glBindTexture(GL_TEXTURE_2D, v->tex);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
        glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA, v->w, v->h, 0, GL_RGBA, GL_UNSIGNED_BYTE, v->px);
    }
    if (glGetError() != GL_NO_ERROR) fallo(3, "GL dio un error al preparar");

    int bien = comprobar();

    uint8_t *vuelta = m_lectura ? malloc((size_t)ancho * alto * 4) : NULL;
    double *t = malloc(sizeof(double) * cuadros);
    if (!t || (m_lectura && !vuelta)) fallo(3, "sin memoria");
    /* Un cuadro de calentamiento, y a medir. */
    componer(0.0, !m_fondo);
    glFinish();
    double cpu0 = ahora(CLOCK_PROCESS_CPUTIME_ID), pared0 = ahora(CLOCK_MONOTONIC);
    for (int i = 0; i < cuadros; i++) {
        double a = ahora(CLOCK_MONOTONIC);
        if (m_subida) {
            struct ventana *v = &ventanas[0];
            pintar_ventana_cpu(v, i + 1);
            glBindTexture(GL_TEXTURE_2D, v->tex);
            glTexSubImage2D(GL_TEXTURE_2D, 0, 0, 0, v->w, v->h, GL_RGBA, GL_UNSIGNED_BYTE, v->px);
        }
        componer(i / 60.0, !m_fondo);
        if (m_lectura) glReadPixels(0, 0, ancho, alto, GL_RGBA, GL_UNSIGNED_BYTE, vuelta);
        glFinish();
        t[i] = ahora(CLOCK_MONOTONIC) - a;
    }
    double cpu = ahora(CLOCK_PROCESS_CPUTIME_ID) - cpu0, pared = ahora(CLOCK_MONOTONIC) - pared0;
    /* Lo que gasta en la CPU pintar la ventana que sube (en un cliente de verdad lo pinta el cliente, no el
     * compositor): se mide aparte y se descuenta. */
    double pintar = 0;
    if (m_subida) {
        double c = ahora(CLOCK_PROCESS_CPUTIME_ID);
        for (int i = 0; i < 20; i++) pintar_ventana_cpu(&ventanas[0], i + 1);
        pintar = (ahora(CLOCK_PROCESS_CPUTIME_ID) - c) / 20;
    }
    if (glGetError() != GL_NO_ERROR) fallo(3, "GL dio un error al componer");
    qsort(t, cuadros, sizeof(double), cmp);
    printf("componer_gl: %s %dx%d, %d cuadros: mediana %.2f ms, p95 %.2f ms por cuadro (%.0f por segundo); CPU del "
           "proceso %.2f ms por cuadro%s\n",
           modo, ancho, alto, cuadros, t[cuadros / 2], t[cuadros * 95 / 100], cuadros * 1000.0 / pared,
           cpu / cuadros - pintar, m_subida ? " (sin lo que cuesta pintar la ventana en la CPU)" : "");
    return bien ? 0 : 1;
}

int main(int argc, char **argv) {
    const char *dir = NULL, *dispositivo = "/dev/dri/renderD128", *salida = "nada", *tarjeta = "/dev/dri/card0";
    int sin_dispositivo = 0;
    for (int i = 1; i < argc; i++)
        if (!strcmp(argv[i], "--servir")) dir = "";
    if (!dir) return medir(argc, argv);
    for (int i = 1; i < argc; i++) {
        const char *a = argv[i], *v = i + 1 < argc ? argv[i + 1] : NULL;
        if (!strcmp(a, "--sin-dispositivo")) sin_dispositivo = 1;
        else if (!strcmp(a, "--permitir-leer")) permitir_leer = 1;
        else if (!v) fallo(2, "falta el valor de un argumento");
        else if (!strcmp(a, "--servir")) dir = v, i++;
        else if (!strcmp(a, "--dispositivo")) dispositivo = v, i++;
        else if (!strcmp(a, "--salida")) salida = v, i++;
        else if (!strcmp(a, "--mezcla")) {
            if (strcmp(v, "exacta") && strcmp(v, "gpu")) fallo(2, "--mezcla exacta o gpu");
            exacta = !strcmp(v, "exacta"), i++;
        }
        else if (!strcmp(a, "--tarjeta")) tarjeta = v, i++;
        else if (!strcmp(a, "--max-clientes")) {
            char *fin;
            long n = strtol(v, &fin, 10);
            if (!*v || *fin || n < 1 || n > 64) fallo(2, "--max-clientes va de 1 a 64");
            max_clientes = n, i++;
        } else fallo(2, "argumento desconocido");
    }
    return servir(dir, dispositivo, sin_dispositivo, salida, tarjeta);
}
