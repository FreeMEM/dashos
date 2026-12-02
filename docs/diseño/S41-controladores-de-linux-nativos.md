# S41. Controladores de Linux en DashOS, nativos, poco a poco

Encargo del usuario del 2026-12-02: dar soporte de controladores nativos en DashOS, portados de Linux, poco a poco, en
vez del puente de ahora (los dominios: una máquina virtual con un Linux mínimo y sus controladores, S35 y S38). Estado:
plan, sin empezar.

## Lo que hay hoy

- **Propios (MPL)**, por sala limpia: NVMe, AHCI, xHCI, HDA, virtio, la RTL8125 y la Intel de red. Un analista lee
  Linux y escribe la especificación en prosa; otro escribe el controlador sin leer Linux.
- **Dominios**: la red, el USB raro y la gráfica (S35, S38), con controladores de Linux tal cual dentro de una máquina
  virtual. Funciona con cualquier aparato que Linux sepa llevar, pero cuesta memoria, un hipervisor (no en la Pi 3) y
  latencia.
- **Decidido y sin hacer** (PLAN.md, AGENTS.md regla 7): controladores de Linux como **procesos** de DashOS, con una
  capa que les imita el kernel de Linux (como DDE de Genode), en una zona GPL-2.0 aparte que solo habla por canales.

## La licencia manda

DashOS es MPL-2.0 y Linux GPL-2.0. **El código de Linux no puede entrar en el kernel ni en los servicios MPL**: ni
copiado ni traducido (AGENTS.md, reglas 1 y 7). Hay dos caminos para tener un controlador nativo:

| Camino | Qué es | Licencia | Para qué |
|---|---|---|---|
| A. Sala limpia | Especificación desde Linux y controlador nuevo, en Rust | MPL, nuestro | Lo básico y lo de cada placa: discos, USB, red de las placas, sonido |
| B. Proceso GPL con capa (DDE) | El fuente de Linux del controlador, compilado tal cual en un proceso de DashOS con la capa | GPL-2.0, en su zona | Lo grande o raro: Wi-Fi, gráficas, USB de toda clase |

El camino B es el que pide el usuario ("portados de Linux"): el mismo código de Linux, pero corriendo como un programa
de DashOS, sin máquina virtual. Quien reparta DashOS con ellos ofrece su fuente.

## Plan por fases (camino B)

1. **La capa** (`gpl/linux-capa/`, GPL-2.0): lo que un controlador espera del kernel de Linux, sobre las llamadas de
   DashOS: memoria (`kmalloc`, páginas, DMA con la IOMMU), interrupciones, temporizadores y `jiffies`, colas de trabajo
   e hilos, cerrojos, el modelo de dispositivos (`struct device`, `pci_driver`, `usb_driver`) y el registro de
   firmware. Se escribe con el fuente de Linux delante (está en la zona GPL).
2. **El primero**: uno que DashOS ya lleva con dominio, para comparar. Propuesta: el **Wi-Fi** de los PC del banco
   (iwlwifi o el Realtek que tengan) o el **USB-Ethernet/CDC-NCM** del móvil (X5c lo tiene pendiente). Se mide contra el
   dominio: memoria, latencia, velocidad.
3. **Canales**: cada controlador habla con su servicio de DashOS (red, disco, sonido, compositor) por el mismo
   protocolo que los propios. El servicio no sabe si el controlador es propio, del dominio o de la capa.
4. **Uno a uno**, por lo que pidan las máquinas de verdad (shiva, pegaso, la Pi 5, y las de PPC de S40): Wi-Fi, USB,
   sonido de cada placa, y al final las gráficas (amdgpu, i915, nouveau: lo más grande; siguen en el dominio mientras).
5. **Los que sí se hagan propios** (camino A): los de las placas donde DashOS es el sistema principal (la Pi, los PC del
   banco), cuando el de la capa funcione y haya tiempo.

## Lo que se gana y lo que no

- Gana: sin máquina virtual (menos memoria y latencia, también en la Pi 3 y en PPC sin hipervisor), y cada
  controlador en su proceso: si cae, el servicio lo relanza y lo demás sigue (como ya pasa con los propios).
- No gana: la licencia (siguen siendo GPL, aparte) ni el trabajo de seguir a Linux (cada controlador portado hay que
  ponerlo al día con su versión; la capa también).

## Preguntas para el usuario

1. ¿El primero, Wi-Fi o el internet del móvil por USB?
2. ¿La capa y los controladores GPL en este repositorio (en `gpl/`, con su licencia) o en uno aparte?
