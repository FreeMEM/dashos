#!/bin/sh
# DashOS (R5 de docs/RUST_STD_LOOP.md): la tabla de libxkbcommon para el dlopen de rust/compat.c. Cada función de
# xkbcommon.map ($1), con su nombre y su dirección.
echo 'struct s { const char *n; void *d; };'
sed -n 's/^[[:space:]]*\(xkb_[a-z0-9_]*\);.*/extern void \1(void);/p' "$1"
echo 'const struct s __dashos_xkb_tabla[] = {'
sed -n 's/^[[:space:]]*\(xkb_[a-z0-9_]*\);.*/    { "\1", (void *)\1 },/p' "$1"
echo '    { 0, 0 }'
echo '};'
