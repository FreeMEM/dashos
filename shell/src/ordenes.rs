//! Las órdenes que el Shell conoce de serie y cómo toma cada una sus argumentos: una sola tabla, para repartir los
//! argumentos (cada orden usa lo suyo) y para completar con Tab y resaltar (el Shell las mira aquí). Las de AmigaDOS, con
//! su plantilla de `ReadArgs`; las propias de DashOS, con opciones al estilo GNU (S54, `opciones`).

use crate::opciones::{self as op, Opcion, Suborden, Tabla, Texto};
use alloc::string::String;
use alloc::vec::Vec;

// Las de base (`SYS:C`).

/// Cómo se le dan los argumentos a una orden: con su plantilla de `ReadArgs` (las de AmigaDOS) o con opciones al estilo
/// GNU (las propias de DashOS, S54).
#[derive(Clone, Copy, Debug)]
pub enum Forma {
    Plantilla(&'static str),
    Opciones(&'static Tabla),
}

pub const ASK: &str = "PROMPT/A";
pub const ASSIGN: &str = "NAME,TARGET/M,LIST/S,ADD/S,PREPEND/S,REMOVE/S";
pub const CD: &str = "DIR";
pub const COPY: &str = "FROM/M,TO/A,ALL/S,QUIET/S";
pub const DATE: &str = "";
pub const DELETE: &str = "FILE/M/A,ALL/S,QUIET/S,FORCE/S";
pub const DIR: &str = "DIR,ALL/S,DIRS/S,FILES/S,COLOR/S,NOCOLOR/S";
pub const ECHO: &str = "/M,NOLINE/S";
pub const FILENOTE: &str = "FILE/A,COMMENT";
pub const INFO: &str = "";
pub const LIST: &str = "DIR/M,FILES/S,DIRS/S,QUICK/S,NOHEAD/S,COLOR/S,NOCOLOR/S";
pub const MAKEDIR: &str = "NAME/M/A";
pub const PROTECT: &str = "FILE/A,FLAGS,ADD/S,SUB/S";
pub const RENAME: &str = "FROM/A,TO=AS/A";
pub const TYPE: &str = "FROM/M,NUMBER/S,HEX/S";
pub const VERSION: &str = "";
pub const WAIT: &str = "TIME/N,SEC=SECS/S,MIN=MINS/S";

// Las propias de DashOS (S54): sus opciones al estilo GNU, de las que salen el reparto, la ayuda (`--help`) y lo que
// ofrecen Tab y el resaltado. Los nombres, en inglés; los textos, por el catálogo del Shell.

/// Una opción sin corta.
const fn larga(larga: &'static str, valor: &'static str, ayuda: Texto) -> Opcion {
    Opcion { corta: None, larga, valor, ayuda }
}

/// Una opción con su corta.
const fn con(corta: char, larga: &'static str, valor: &'static str, ayuda: Texto) -> Opcion {
    Opcion { corta: Some(corta), larga, valor, ayuda }
}

/// Una suborden sin atajos.
const fn sub(nombre: &'static str, args: Texto, ayuda: Texto) -> Suborden {
    Suborden { nombre, alias: &[], args, ayuda }
}

const NADA: Texto = op::sin_traducir("");

/// S6, S6b, S36: una tanda de acciones de administrador.
pub const ADMINISTRAR: Tabla = Tabla {
    orden: "admin",
    uso: op::tr(339, "[options] [ACTIONS...]"),
    resumen: op::tr(340, "Asks an administrator to confirm a batch of actions (check, repair-plan, \"repair <plan>\", \"kill <process>\", log), in the system window."),
    subordenes: &[],
    opciones: &[con('f', "file", "FILE", op::tr(341, "also the actions of FILE, one per line"))],
};

/// S6b, S36: abrir encerrado un programa instalado, como con doble clic.
pub const ABRIR: Tabla = Tabla {
    orden: "open",
    uso: op::tr(342, "[options] PROGRAM"),
    resumen: op::tr(343, "Opens an installed program sandboxed, as with a double click (only SYS:, its PROGDIR: and Home:Apps/<program>)."),
    subordenes: &[],
    opciones: &[con('w', "wait", "", op::tr(344, "do not finish until the program finishes"))],
};

/// Ajustes en texto (`docs/bitacoras/ajustes-texto.md`): leer y poner un ajuste suelto.
pub const AJUSTE: Tabla = Tabla {
    orden: "setting",
    uso: op::tr(328, "[options] [NAME [VALUE]]"),
    resumen: op::tr(329, "Shows or changes one setting (Setting zone needs an administrator)."),
    subordenes: &[],
    opciones: &[
        con('s', "save", "", op::tr(330, "also save it in ENVARC:, for good")),
        con('l', "list", "", op::tr(331, "list the known settings with their values")),
        larga("dms", "FILE", op::tr(332, "import the bars of a DankMaterialShell settings.json")),
    ],
};

/// Rama `fondos`: el fondo de escritorio (`ordenes/src/base/fondo.rs`).
pub const FONDO: Tabla = Tabla {
    orden: "wallpaper",
    uso: op::tr(345, "[COMMAND | IMAGE] [options]"),
    resumen: op::tr(346, "The desktop wallpaper: the wallpaper tool, the list, or an image (Home:Wallpapers/x.png, SYS:Wallpapers/x.png, animated:aurora) and its settings."),
    subordenes: &[
        sub("open", NADA, op::tr(347, "open the wallpaper tool (also with nothing)")),
        sub("close", NADA, op::tr(348, "close the wallpaper tool")),
        sub("list", NADA, op::tr(349, "the wallpapers there are and the settings in use")),
        sub("next", NADA, op::tr(350, "the next one of the slideshow")),
        sub("random", NADA, op::tr(351, "a random one of the slideshow")),
        sub("selector", NADA, op::tr(352, "the wallpaper selector (the one of Amiga+W)")),
    ],
    opciones: &[
        con('d', "dark", "", op::tr(353, "the image only for dark mode")),
        con('l', "light", "", op::tr(354, "the image only for light mode")),
        larga("screen", "NAME", op::tr(355, "the image only for that screen (DASHOS-2)")),
        larga("fit", "MODE", op::tr(356, "fill, fit, center, tile or stretch")),
        larga("transition", "KIND", op::tr(357, "none, fade, wipe, circle, dissolve, random, blinds, diamonds, spiral, pixels, slide or curtain")),
        larga("duration", "MS", op::tr(358, "how long the transition lasts, in ms (100 to 5000)")),
        larga("interval", "MIN", op::tr(359, "minutes between wallpapers of the slideshow (0, no slideshow)")),
        larga("effect", "NAME", op::tr(360, "over an image: none, fireflies, snow or aurora")),
        larga("cpu", "N", op::tr(361, "the CPU cap of an animated wallpaper, % of a core (1 to 50)")),
        con('s', "save", "", op::tr(330, "also save it in ENVARC:, for good")),
    ],
};

/// S32: el instalador (solo en vivo): ver los discos, el plan de uno, o aplicar un plan.
pub const INSTALAR: Tabla = Tabla {
    orden: "install",
    uso: op::tr(362, "[options] [DISK MODE [PARTITION]]"),
    resumen: op::tr(363, "The DashOS installer (live only): the disks, the plan for one (MODE: free-space, whole-disk, reinstall or shrink <partition>), or installing with a saved plan."),
    subordenes: &[],
    opciones: &[
        con('p', "plan", "FILE", op::tr(364, "install with the plan saved in FILE (asks an administrator)")),
        larga("dashos-first", "", op::tr(365, "on the Pi 5 next to Linux: DashOS starts by default, not Linux")),
    ],
};

/// S6b, S36: lo concedido a tus programas; dar y quitar, con la confirmación del sistema.
pub const PERMISO: Tabla = Tabla {
    orden: "permission",
    uso: op::tr(366, "[COMMAND] [PROGRAM PERMISSION]"),
    resumen: op::tr(367, "What your programs may do. Granting and revoking is confirmed in the system window."),
    subordenes: &[
        sub("list", NADA, op::tr(368, "what your programs have been granted (also with nothing)")),
        sub("grant", op::tr(369, "<program> <permission>"), op::tr(370, "grant a permission to a program")),
        sub("revoke", op::tr(369, "<program> <permission>"), op::tr(371, "revoke a permission from a program")),
    ],
    opciones: &[],
};

/// S6, S36: el registro común: leer (filtrar y seguir en vivo) y apuntar.
pub const REGISTRO: Tabla = Tabla {
    orden: "log",
    uso: op::tr(372, "[note TEXT...] [options]"),
    resumen: op::tr(373, "The system log: yours and the system's (everyone's, with an administrator), by time; or write down a line."),
    subordenes: &[sub("note", op::tr(374, "<text...>"), op::tr(375, "write down a line in the programs log"))],
    opciones: &[
        con('p', "program", "NAME", op::tr(376, "only the lines of that program")),
        con('c', "class", "CLASS", op::tr(377, "only that class (with note: the class of the line, for system programs)")),
        larga("since", "DATE", op::tr(378, "from that date on (2026-11-16, \"2026-11-16 09\")")),
        larga("until", "DATE", op::tr(379, "up to that date")),
        con('n', "lines", "N", op::tr(380, "the last N lines (40; 10 with --follow)")),
        larga("file", "LOG", op::tr(381, "only one log: seguridad, sistema, programas, dominio-red or consola")),
        con('a', "all", "", op::tr(382, "everyone's log (asks an administrator)")),
        con('f', "follow", "", op::tr(383, "keep showing the lines that arrive (Ctrl-C to stop)")),
        con('r', "reason", "TEXT", op::tr(384, "with note: why")),
        larga("times", "N", op::tr(385, "with note: the same line N times (to test the rate limit)")),
    ],
};

/// S6b, rama `cuentas`: las cuentas de usuario: verlas, y crear, borrar, devolver y cambiar grupos (en una tanda de
/// acciones de administrador).
pub const USUARIO: Tabla = Tabla {
    orden: "user",
    uso: op::tr(386, "[COMMAND] [options] [NAME...]"),
    resumen: op::tr(387, "The user accounts. Seeing them is free; changing them asks an administrator in the system window."),
    subordenes: &[
        sub("list", op::tr(388, "[name]"), op::tr(389, "the accounts, their groups and whether they are deleted (also with nothing)")),
        sub("create", op::tr(390, "<name> [\"full name\"]"), op::tr(391, "a new account with its encrypted Home: (the password, in the system window)")),
        sub("delete", op::tr(392, "<name>"), op::tr(393, "delete an account (it can be restored for some days)")),
        sub("restore", op::tr(392, "<name>"), op::tr(394, "bring a deleted account back")),
        sub("groups", op::tr(392, "<name>"), op::tr(395, "the groups of an account")),
        sub("join", op::tr(396, "<name> <groups...>"), op::tr(397, "put an account in groups")),
        sub("leave", op::tr(396, "<name> <groups...>"), op::tr(398, "take an account out of groups")),
        sub("password", NADA, op::tr(399, "change your own password (in the system window)")),
    ],
    opciones: &[
        con('u', "uid", "N", op::tr(400, "with create: the account number (if not, the next free one)")),
        con('G', "groups", "LIST", op::tr(401, "with create: also in these groups (separated by commas)")),
    ],
};

/// S8: Paq, el gestor de paquetes (`SYS:C/Paq`, suelta: no va en `C/Commands`). Al estilo de apt (`paq install --home
/// x`).
pub const PAQ: Tabla = Tabla {
    orden: "paq",
    uso: op::tr(52, "<command> [options] [names...]"),
    resumen: op::tr(53, "Paq, the DashOS package manager."),
    subordenes: &[
        Suborden { nombre: "install", alias: &["in"], args: op::tr(54, "<names...>"), ayuda: op::tr(55, "install packages") },
        Suborden { nombre: "remove", alias: &["rm"], args: op::tr(54, "<names...>"), ayuda: op::tr(56, "remove packages and anything no longer needed") },
        Suborden { nombre: "search", alias: &["se"], args: op::tr(57, "[text]"), ayuda: op::tr(58, "search the repositories") },
        sub("info", op::tr(54, "<names...>"), op::tr(59, "show a package's version, permissions and files")),
        Suborden { nombre: "list", alias: &["ls"], args: NADA, ayuda: op::tr(60, "list what you installed, in DashOS and in the Linux box") },
        sub("update", NADA, op::tr(61, "read the indexes and count the available upgrades")),
        Suborden { nombre: "upgrade", alias: &["up"], args: op::tr(2087, "[names...]"), ayuda: op::tr(2088, "upgrade everything installed: everyone's and yours (with --home, only yours); with names, only those") },
        Suborden { nombre: "generations", alias: &["gen"], args: NADA, ayuda: op::tr(63, "list the generations") },
        Suborden { nombre: "rollback", alias: &["back"], args: op::sin_traducir("[N]"), ayuda: op::tr(64, "go back to the previous generation, or to generation N") },
        sub("clean", NADA, op::tr(65, "delete old versions (keeps the current and the previous one)")),
        sub("repos", NADA, op::tr(66, "list the repositories")),
        sub("keys", NADA, op::tr(67, "list the trusted keys")),
        sub("help", NADA, op::tr(68, "show this help")),
    ],
    opciones: &[
        larga("home", "", op::tr(69, "just for you (Home:Packages), no administrator needed")),
        larga("linux", "", op::tr(70, "in the Linux box, with Arch (pacman): install and remove; with upgrade and rollback, only the box")),
        larga("flathub", "", op::tr(2131, "with install and remove: a Flathub program in the Linux box (its ID)")),
        larga("choose", "", op::tr(2132, "with install: if it is in several places (DashOS, Flathub, Arch), ask which one")),
        con('a', "all", "", op::tr(71, "with clean: keep only the current generation")),
        con('n', "dry-run", "", op::tr(72, "show the plan and change nothing")),
        con('q', "quiet", "", op::tr(73, "no plan: only the warnings and the result")),
        con('y', "yes", "", op::tr(74, "not needed: Paq never asks in the terminal (like apt -y)")),
    ],
};

/// S10: Exchange, las commodities en marcha (`SYS:Tools/Commodities/Exchange`, y la orden por su alias).
pub const EXCHANGE: Tabla = Tabla {
    orden: "exchange",
    uso: op::tr(402, "[COMMAND] [NAME | VALUE]"),
    resumen: op::tr(403, "The commodities running: list them and control them. Without a Shell, its window."),
    subordenes: &[
        sub("list", NADA, op::tr(404, "each commodity, its keys and the two settings (also with nothing)")),
        sub("enable", op::tr(392, "<name>"), op::tr(405, "enable a commodity")),
        sub("disable", op::tr(392, "<name>"), op::tr(406, "disable a commodity")),
        sub("show", op::tr(392, "<name>"), op::tr(407, "ask a commodity to show its window")),
        sub("remove", op::tr(392, "<name>"), op::tr(408, "ask a commodity to quit")),
        sub("clicktofront", op::sin_traducir("<click|doubleclick>"), op::tr(409, "bring a window to the front with a click or a double click (saved)")),
        sub("autopoint", op::sin_traducir("<yes|no>"), op::tr(410, "activate the window under the pointer (saved)")),
    ],
    opciones: &[],
};

/// S10: FKey, teclas que lanzan programas (`SYS:Tools/Commodities/FKey`).
pub const FKEY: Tabla = Tabla {
    orden: "fkey",
    uso: op::tr(411, "[options]"),
    resumen: op::tr(412, "Keys that start programs (Home:Prefs/FKey). Without options it stays running."),
    subordenes: &[],
    opciones: &[con('l', "list", "", op::tr(413, "show the keys it would read, without setting them"))],
};

/// Las de base, por su nombre.
pub const BASE: &[(&str, Forma)] = &[
    ("Admin", Forma::Opciones(&ADMINISTRAR)),
    ("Ask", Forma::Plantilla(ASK)),
    ("Assign", Forma::Plantilla(ASSIGN)),
    ("Cd", Forma::Plantilla(CD)),
    ("Copy", Forma::Plantilla(COPY)),
    ("Date", Forma::Plantilla(DATE)),
    ("Delete", Forma::Plantilla(DELETE)),
    ("Dir", Forma::Plantilla(DIR)),
    ("Echo", Forma::Plantilla(ECHO)),
    ("Filenote", Forma::Plantilla(FILENOTE)),
    ("Info", Forma::Plantilla(INFO)),
    ("Install", Forma::Opciones(&INSTALAR)),
    ("List", Forma::Plantilla(LIST)),
    ("Log", Forma::Opciones(&REGISTRO)),
    ("MakeDir", Forma::Plantilla(MAKEDIR)),
    ("Open", Forma::Opciones(&ABRIR)),
    ("Permission", Forma::Opciones(&PERMISO)),
    ("Protect", Forma::Plantilla(PROTECT)),
    ("Rename", Forma::Plantilla(RENAME)),
    ("Setting", Forma::Opciones(&AJUSTE)),
    ("Type", Forma::Plantilla(TYPE)),
    ("User", Forma::Opciones(&USUARIO)),
    ("Version", Forma::Plantilla(VERSION)),
    ("Wait", Forma::Plantilla(WAIT)),
    ("Wallpaper", Forma::Opciones(&FONDO)),
];

/// Las propias que son programas aparte (no van en `C/Commands`): solo para completar y resaltar.
pub const SUELTAS: &[(&str, Forma)] = &[("Exchange", Forma::Opciones(&EXCHANGE)), ("FKey", Forma::Opciones(&FKEY)), ("Paq", Forma::Opciones(&PAQ))];

// Las internas propias del Shell (S54).

pub const CLS: Tabla = Tabla { orden: "cls", uso: NADA, resumen: op::tr(414, "Clears this Shell panel."), subordenes: &[], opciones: &[] };

pub const COMPLETE: Tabla = Tabla {
    orden: "complete",
    uso: op::tr(415, "[--] LINE"),
    resumen: op::tr(416, "Says what Tab would offer at the end of LINE (to see it from a script)."),
    subordenes: &[],
    opciones: &[],
};

pub const COMPLETION: Tabla = Tabla {
    orden: "completion",
    uso: op::tr(417, "[COMMAND [TEMPLATE]]"),
    resumen: op::tr(418, "The template of a command for Tab and the highlighting, as in ReadArgs (FILE/A,QUIET/S; GNU options as --quiet/S). Without a command, the ones given."),
    subordenes: &[],
    opciones: &[],
};

pub const HIGHLIGHT: Tabla = Tabla {
    orden: "highlight",
    uso: op::tr(415, "[--] LINE"),
    resumen: op::tr(419, "The class of each letter of LINE as it is highlighted: o command, x unknown command, c string, a unclosed string, r path, + operator, v variable, k keyword, ; comment."),
    subordenes: &[],
    opciones: &[],
};

pub const HISTORY: Tabla = Tabla {
    orden: "history",
    uso: op::tr(411, "[options]"),
    resumen: op::tr(420, "The lines typed in this Shell (ENVARC:Shell/History)."),
    subordenes: &[],
    opciones: &[con('c', "clear", "", op::tr(421, "clear the history, also on the disk"))],
};

pub const PANEL: Tabla = Tabla {
    orden: "panel",
    uso: op::tr(422, "[COMMAND]"),
    resumen: op::tr(423, "The panels of this Shell window, as with the keys."),
    subordenes: &[
        sub("horizontal", NADA, op::tr(424, "split this panel, one above the other (also with nothing)")),
        sub("vertical", NADA, op::tr(425, "split this panel, side by side")),
        sub("tab", NADA, op::tr(426, "a new tab")),
        sub("close", NADA, op::tr(427, "close this panel")),
        sub("next", NADA, op::tr(428, "go to the next panel")),
    ],
    opciones: &[],
};

pub const TIMING: Tabla = Tabla {
    orden: "timing",
    uso: op::tr(411, "[options]"),
    resumen: op::tr(429, "What the console has cost since the last time it was asked."),
    subordenes: &[],
    opciones: &[
        con('q', "quiet", "", op::tr(430, "stop copying the console to the system log (for a very long output)")),
        con('v', "verbose", "", op::tr(431, "copy the console to the system log again")),
    ],
};

pub const TYPETEXT: Tabla = Tabla {
    orden: "typetext",
    uso: op::tr(432, "[--] TEXT"),
    resumen: op::tr(433, "Types TEXT in this panel as from the keyboard (<TAB>, <INTRO>, <ESC>, <ARRIBA>, <CTRL-R>...) and says how the line looks."),
    subordenes: &[],
    opciones: &[],
};

pub const WHY: Tabla = Tabla { orden: "why", uso: NADA, resumen: op::tr(434, "Says how the last command finished."), subordenes: &[], opciones: &[] };

/// Las internas del Shell (tocan su estado).
pub const INTERNAS: &[(&str, Forma)] = &[
    ("Alias", Forma::Plantilla("NAME,STRING/F")),
    ("Break", Forma::Plantilla("PROCESS/N")),
    ("Cls", Forma::Opciones(&CLS)),
    ("Complete", Forma::Opciones(&COMPLETE)),
    ("Completion", Forma::Opciones(&COMPLETION)),
    ("Get", Forma::Plantilla("NAME/A")),
    ("GetEnv", Forma::Plantilla("NAME/A")),
    ("Highlight", Forma::Opciones(&HIGHLIGHT)),
    ("History", Forma::Opciones(&HISTORY)),
    ("NewShell", Forma::Plantilla("FROM/K,LOG/S,NOSTARTUP/S,COMMAND/K/F")),
    ("Panel", Forma::Opciones(&PANEL)),
    ("Path", Forma::Plantilla("PATH/M,ADD/S,SHOW/S,RESET/S")),
    ("Prompt", Forma::Plantilla("PROMPT/F")),
    ("Run", Forma::Plantilla("COMMAND/F")),
    ("Set", Forma::Plantilla("NAME,STRING/F")),
    ("SetEnv", Forma::Plantilla("NAME,STRING/F")),
    ("Status", Forma::Plantilla("")),
    ("Timing", Forma::Opciones(&TIMING)),
    ("TypeText", Forma::Opciones(&TYPETEXT)),
    ("Unalias", Forma::Plantilla("NAME/A")),
    ("Unset", Forma::Plantilla("NAME/A")),
    ("UnsetEnv", Forma::Plantilla("NAME/A")),
    ("Which", Forma::Plantilla("FILE/A")),
    ("Why", Forma::Opciones(&WHY)),
];

/// Las de control del intérprete.
pub const CONTROL: &[(&str, Forma)] = &[
    ("Else", Forma::Plantilla("")),
    ("EndCLI", Forma::Plantilla("")),
    ("EndIf", Forma::Plantilla("")),
    ("EndShell", Forma::Plantilla("")),
    ("EndSkip", Forma::Plantilla("")),
    ("Execute", Forma::Plantilla("FILE/A,ARGS/F")),
    ("FailAt", Forma::Plantilla("RCLIM/N")),
    ("If", Forma::Plantilla("NOT/S,WARN/S,ERROR/S,FAIL/S,,EQ/K,GT/K,GE/K,VAL/S,EXISTS/K")),
    ("Lab", Forma::Plantilla("")),
    ("Quit", Forma::Plantilla("RC/N")),
    ("Skip", Forma::Plantilla("LABEL,BACK/S")),
];

fn todas() -> impl Iterator<Item = &'static (&'static str, Forma)> {
    BASE.iter().chain(INTERNAS).chain(CONTROL).chain(SUELTAS)
}

/// Cómo toma sus argumentos la orden `nombre`, si es de las de serie.
pub fn forma(nombre: &str) -> Option<Forma> {
    todas().find(|(n, _)| n.eq_ignore_ascii_case(nombre)).map(|x| x.1)
}

/// La plantilla de la orden `nombre`, si es de las de serie y de AmigaDOS.
pub fn plantilla(nombre: &str) -> Option<&'static str> {
    match forma(nombre)? {
        Forma::Plantilla(p) => Some(p),
        Forma::Opciones(_) => None,
    }
}

/// Las opciones de la orden `nombre`, si es de las de serie y propia.
pub fn tabla(nombre: &str) -> Option<&'static Tabla> {
    match forma(nombre)? {
        Forma::Opciones(t) => Some(t),
        Forma::Plantilla(_) => None,
    }
}

/// Si `nombre` es interna del Shell o de control (no hace falta buscarla en el disco).
pub fn es_interna(nombre: &str) -> bool {
    INTERNAS.iter().chain(CONTROL).any(|(n, _)| n.eq_ignore_ascii_case(nombre))
}

/// Si `nombre` es una orden interna (no de control): cómo toma sus argumentos.
pub fn interna(nombre: &str) -> Option<Forma> {
    INTERNAS.iter().find(|(n, _)| n.eq_ignore_ascii_case(nombre)).map(|x| x.1)
}

/// Las palabras que conoce la orden `nombre` (la de serie), para completar y resaltar.
pub fn palabras_de(nombre: &str) -> Option<Vec<Palabra>> {
    Some(match forma(nombre)? {
        Forma::Plantilla(p) => palabras(p),
        Forma::Opciones(t) => palabras_gnu(t),
    })
}

/// S54: reparte `linea` (con las comillas de AmigaDOS) con las opciones de `t`. El error, ya en el idioma de la persona.
pub fn leer_opciones(t: &Tabla, linea: &str) -> Result<op::Leido, String> {
    let palabras = crate::plantilla::trozos(linea.trim()).map_err(|e| alloc::format!("{}", e))?;
    let palabras: Vec<String> = palabras.into_iter().map(|x| x.texto).collect();
    op::leer(t.opciones, &palabras).map_err(|e| e.texto(&traducir))
}

/// Un texto de las tablas de ayuda (S54) en el idioma de la persona.
pub fn traducir(t: Texto) -> &'static str {
    crate::tr(t.numero, t.ingles)
}

/// S54: las palabras de las opciones de una orden propia: las largas (`--save`) se ofrecen al completar; las cortas
/// (`-s`) solo se resaltan; las subórdenes (`install`), las dos cosas (sus atajos, solo se resaltan).
pub fn palabras_gnu(t: &Tabla) -> Vec<Palabra> {
    let mut v = Vec::new();
    for s in t.subordenes {
        v.push(Palabra { nombre: String::from(s.nombre), interruptor: true, clave: false, se_ofrece: true });
        for a in s.alias {
            v.push(Palabra { nombre: String::from(*a), interruptor: true, clave: false, se_ofrece: false });
        }
    }
    let de_todas = [("help", Some('h')), ("version", None)];
    let propias = t.opciones.iter().map(|o| (o.larga, o.corta, !o.valor.is_empty()));
    for (larga, corta, con_valor) in propias.chain(de_todas.iter().map(|&(l, c)| (l, c, false))) {
        v.push(Palabra { nombre: alloc::format!("--{}", larga), interruptor: !con_valor, clave: con_valor, se_ofrece: true });
        if let Some(c) = corta {
            v.push(Palabra { nombre: alloc::format!("-{}", c), interruptor: !con_valor, clave: con_valor, se_ofrece: false });
        }
    }
    v
}

/// Una palabra de una plantilla: su nombre y si lleva un valor detrás (`/K`, o un campo con nombre) o es un interruptor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Palabra {
    pub nombre: String,
    pub interruptor: bool,
    /// Solo vale con su palabra delante (`/K`).
    pub clave: bool,
    /// Si conviene ofrecerla al completar: los interruptores, las `/K` y las obligatorias que no son el primer campo
    /// (`TO` de `Copy`). El nombre del primer campo (`DIR` de `Cd`) casi nunca se escribe.
    pub se_ofrece: bool,
}

/// Las palabras de una plantilla (todos los nombres de cada campo con nombre).
pub fn palabras(plantilla: &str) -> Vec<Palabra> {
    let mut v = Vec::new();
    for (k, campo) in plantilla.split(',').enumerate() {
        let mut partes = campo.split('/');
        let nombres = partes.next().unwrap_or("");
        let marcas: Vec<&str> = partes.collect();
        let interruptor = marcas.iter().any(|m| m.eq_ignore_ascii_case("S") || m.eq_ignore_ascii_case("T"));
        let clave = marcas.iter().any(|m| m.eq_ignore_ascii_case("K"));
        let obligatorio = marcas.iter().any(|m| m.eq_ignore_ascii_case("A"));
        let se_ofrece = interruptor || clave || (obligatorio && k > 0);
        for n in nombres.split('=').filter(|n| !n.is_empty()) {
            v.push(Palabra { nombre: String::from(n), interruptor, clave, se_ofrece });
        }
    }
    v
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn todas_las_plantillas_valen() {
        for (n, f) in todas() {
            match f {
                Forma::Plantilla(p) => assert!(!matches!(crate::plantilla::leer(p, ""), Err(crate::plantilla::Error::Plantilla)), "{n}: {p}"),
                // El nombre de la tabla es el de la orden, en minúsculas (el de la pista `Try "x --help"`).
                Forma::Opciones(t) => assert_eq!(t.orden, n.to_ascii_lowercase(), "{n}"),
            }
        }
        assert_eq!(plantilla("copy"), Some(COPY));
        assert_eq!(plantilla("nada"), None);
        assert_eq!(plantilla("setting"), None);
        assert!(tabla("SETTING").is_some() && tabla("paq").is_some() && tabla("panel").is_some() && tabla("Dir").is_none());
        assert!(es_interna("SET") && es_interna("if") && !es_interna("Dir") && es_interna("timing"));
    }

    #[test]
    fn palabras_de_una_plantilla() {
        let p = palabras(COPY);
        assert_eq!(p.iter().map(|x| x.nombre.as_str()).collect::<Vec<_>>(), ["FROM", "TO", "ALL", "QUIET"]);
        assert!(p[2].interruptor && !p[0].interruptor && !p[1].clave);
        assert!(!p[0].se_ofrece && p[1].se_ofrece && p[2].se_ofrece);
        let p = palabras("FROM/A,TO=AS/K,,X/S");
        assert_eq!(p.iter().map(|x| x.nombre.as_str()).collect::<Vec<_>>(), ["FROM", "TO", "AS", "X"]);
        assert!(p[1].clave && p[2].clave);
        assert!(palabras("").is_empty());
    }

    #[test]
    fn palabras_de_las_opciones() {
        let p = palabras_de("Setting").unwrap();
        let n: Vec<&str> = p.iter().map(|x| x.nombre.as_str()).collect();
        assert_eq!(n, ["--save", "-s", "--list", "-l", "--dms", "--help", "-h", "--version"]);
        assert!(p[0].interruptor && p[0].se_ofrece && !p[1].se_ofrece);
        // `--dms` pide valor: tras ella, lo que toca es el valor.
        assert!(p[4].clave && !p[4].interruptor);
        // Las subórdenes, con sus atajos (que no se ofrecen).
        let p = palabras_de("paq").unwrap();
        assert!(p.iter().any(|x| x.nombre == "install" && x.se_ofrece));
        assert!(p.iter().any(|x| x.nombre == "in" && !x.se_ofrece));
        assert!(palabras_de("Copy").unwrap().iter().any(|x| x.nombre == "ALL"));
        assert!(palabras_de("nada").is_none());
    }

    #[test]
    fn leer_opciones_con_comillas() {
        let l = leer_opciones(&AJUSTE, r#"language "english, español" -s"#).unwrap();
        assert_eq!(l.args, ["language", "english, español"]);
        assert!(l.si("save"));
        assert!(leer_opciones(&AJUSTE, "--nada").unwrap_err().contains("--nada"));
        assert!(leer_opciones(&AJUSTE, "\"abierta").is_err());
        // Las ayudas de todas las tablas salen sin romperse, y cada opción con la suya.
        for (_, f) in todas() {
            if let Forma::Opciones(t) = f {
                let a = op::ayuda(t, &op::en_ingles);
                assert!(a.starts_with("Usage: "), "{a}");
                for o in t.opciones {
                    assert!(a.contains(o.larga), "{}: {}", t.orden, o.larga);
                }
            }
        }
    }
}
