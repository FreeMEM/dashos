#!/usr/bin/env bash
# Quien pide algo a `sesiones`, a `archivos`, a `sonido` o a `avisos`, o cierra una conexión de red, lo hace con
# `canal_pedir`, que espera sitio en la cola: con `canal_escribir`, si la cola está llena, el pedido no sale y el programa se
# queda sin el servicio (docs/bitacoras/cola-llena.md).
#
#   tools/pedir_espera.sh        termina con error y dice dónde si alguno no espera
#
# Los conoce por el nombre de la llave. En los ficheros de SOLO_PIDEN, donde se llama de otra forma y no se contesta a
# nadie, ninguno puede usar `canal_escribir`. Un fichero nuevo con otro nombre no lo ve: se añade a esa lista.
cd "$(dirname "$0")/.." || exit 2
SOLO_PIDEN=(usuario/src/asignaciones.rs usuario/src/prestados.rs usuario/src/sesiones_disco.rs usuario/src/bin/caida.rs usuario/src/avisos_cliente.rs)
MAL=$( { git grep -nE 'canal_escribir\((crate::)?(SESIONES|ARCHIVOS|ARCHIVOS_ALTAS|sesiones|llave_sesiones|ses|altas|self\.archivos|sonido|sonido_llave|SONIDO)(\(\))?,' -- \
    'usuario/*.rs' 'ordenes/*.rs' 'kit-c/*.rs' 'posix/*.rs' 'caja/pegamento/*.rs'
    git grep -nE 'canal_escribir\((self\.)?canal,' -- usuario/src/sonido_cliente.rs
    # Cerrar una conexión de red: los avisos (`AVISO`) no esperan, y no hace falta.
    git grep -nE 'canal_escribir\(.*p::CERRAR' -- usuario/src/red_cliente.rs
    git grep -nE 'canal_escribir\(' -- "${SOLO_PIDEN[@]}"; } | sort -u)
[ -z "$MAL" ] && exit 0
echo "MAL: piden a un servicio sin esperar sitio en su cola (canal_pedir, no canal_escribir):"
echo "$MAL" | cut -c1-160
exit 1
