# Los programas que DashOS debería traer de serie (borrador)

Lo pidió el usuario el 2026-12-11: una lista de los programas básicos que necesita un sistema operativo y que deberían
venir de serie. Es un borrador para decidir: qué hay hoy, qué se cubre con las cajas (Linux o Amiga) y qué falta
nativo. Nada de esto está decidido.

Leyenda: **hay** (nativo de DashOS), **caja** (hoy solo con un programa de la caja Linux o Amiga), **falta**.

## Sistema

| Programa | Hoy | Nota |
|---|---|---|
| Ajustes (centro de control) | hay | |
| Monitor del sistema (procesos, CPU, memoria) | hay | dentro de Ajustes y en el panel del escritorio |
| Terminal / Shell | hay | el Shell (AmigaDOS y órdenes GNU) |
| Gestor de ficheros | hay | el explorador y el Workbench |
| Tienda / instalar programas | hay | Hangar (Paq) |
| Actualizar el sistema | hay en parte | Paq (`SYS:` entero); falta la imagen publicada en Hangar |
| Copias de seguridad y restaurar | falta | DashFS tiene instantáneas; falta el programa |
| Registro del sistema (ver los logs) | falta | están en `State:Logs`; no hay visor |
| Información del sistema / del equipo | hay en parte | Ajustes > Acerca de |
| Gestor de usuarios | hay | Ajustes > Cuentas |
| Commodities | hay | Exchange |

## Discos (la suite de discos que pidió el usuario)

| Programa | Hoy | Nota |
|---|---|---|
| Discos: ver, particionar, redimensionar, formatear | falta | Ajustes > Discos solo enseña |
| Salud del disco (SMART) | falta | |
| Comprobar y reparar el sistema de archivos | falta | DashFS, FAT, exFAT, NTFS, ext4, APFS/HFS+, FFS/OFS/PFS/SFS |
| Montar sistemas de archivos de otros (Windows, Linux, Mac, Amiga) | falta | lectura y escritura donde se pueda |
| Qué ocupa el disco (por carpetas, como Baobab o WinDirStat) | falta | |
| Grabar imágenes en un pendrive | falta | hoy, `pendrive-x86` desde el PC |

## Uso diario

| Programa | Hoy | Nota |
|---|---|---|
| Navegador web | caja | Firefox (Linux); Tachyon (Amiga) |
| Editor de texto | falta | hay Forja (de Dash, para programar) |
| Visor de imágenes | hay en parte | el servicio `imagen` y los fondos; falta un visor |
| Reproductor de música | caja | HippoPlayer (Amiga); el mezclador es el volumen |
| Reproductor de vídeo | falta | |
| Visor de PDF y documentos | falta | |
| Ofimática | caja | LibreOffice (Linux) |
| Calculadora | falta | |
| Calendario y reloj (alarmas, temporizador) | hay en parte | el calendario de la barra |
| Capturas de pantalla y de vídeo | falta | amisnip en Amiga (hoy no se instala) |
| Comprimir y descomprimir (zip, tar, lha, 7z) | falta | Paq lee tar.gz; `.lha` está pendiente |
| Correo | falta | |
| Notas | falta | |
| Mapa de caracteres y fuentes | falta | |

## Programar

| Programa | Hoy | Nota |
|---|---|---|
| Entorno de Dash | hay | Forja |
| Editor de código | caja | VS Code (Linux) |
| Compiladores (C, Rust) | caja | en la caja Linux; nativo, el POSIX (relibc) |

## Red

| Programa | Hoy | Nota |
|---|---|---|
| Ajustes de red y Wi-Fi | hay en parte | el panel rápido; Wi-Fi depende de la zona GPL |
| Compartir ficheros en la red (SMB, SFTP) | falta | |
| Escritorio remoto | falta | |

## Lo que se propone decidir

1. Qué de lo que hoy es "caja" tiene que ser nativo en la 0.2 y qué puede seguir en las cajas.
2. El orden: la suite de discos primero (lo pidió el usuario), luego editor de texto, visor de imágenes y de PDF,
   comprimir, capturas y copias de seguridad.
