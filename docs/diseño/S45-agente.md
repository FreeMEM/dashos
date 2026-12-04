# S45. El agente: DashOS manejado por la IA de la suscripción del usuario

Lo pidió el usuario el 2026-12-05, tras mirar Veda, AIOS y los "LLM OS". Le gustan, pero sin pagar por cada llamada a
una API: con las suscripciones que ya tiene (Claude, ChatGPT, Gemini). Es una tarea de diseño apuntada: aún no hay
diseño ni código.

## La idea: DashOS no llama al modelo

Se le da la vuelta a lo de Veda, que paga por uso a Deepgram y a OpenAI. Aquí DashOS no habla con ningún modelo: el
agente de la suscripción del usuario maneja DashOS. Tres piezas:

1. **DashOS como servidor MCP.** MCP es el protocolo con el que los agentes usan herramientas de fuera. DashOS ofrece
   ahí sus acciones:
   - las de sus programas, declaradas por cada uno (como en Veda: la acción ejecuta el mismo código que el teclado y
     el ratón, sin mirar la pantalla);
   - las de los programas Amiga, por sus puertos ARexx;
   - las del sistema: archivos, ventanas, el lanzador.

   Lo puede usar cualquier cliente con suscripción que entienda MCP: Claude Code o Claude Desktop (Pro o Max), Codex
   (ChatGPT Plus o Pro), Gemini CLI (cuenta de Google). El coste es la cuota fija del usuario.
2. **Esos agentes, dentro de DashOS.** Claude Code, Codex y Gemini CLI son programas de Linux: corren en la caja Linux
   con la sesión del usuario iniciada. Un servicio de DashOS los lanza sin ventana (Claude Code tiene `claude -p`) y
   les pasa lo que pide el usuario, por voz o por texto, como el modo agente de Veda.
3. **Un modelo local para lo pequeño y frecuente** (Ollama o llama.cpp): órdenes de voz, buscar archivos, resumir.
   No cuesta por uso. En pegaso, la RTX 3050 mueve modelos de unos 7-8B. Lo difícil pasa al agente de suscripción.

## Reglas que no se negocian

- **El permiso, fuera del modelo.** Lo difícil de deshacer o que sale fuera lo retiene `sesiones` hasta que el usuario
  lo acepta, y solo puede contestar el escritorio, nunca el agente. Es lo que ya hace la guardia que pregunta.
- **Cada acción con las llaves justas**, como cualquier programa (S6): el agente no tiene más permisos que el usuario,
  y menos si el usuario lo decide.
- **Nada de sacar el token de la suscripción** para usarlo desde un programa propio como si fuera la API: las
  condiciones de esos servicios lo prohíben y lo cortan. Se lanza su programa oficial, no se imita.
- **Cada usuario, su suscripción.** Si se reparte DashOS, cada uno inicia su propia sesión; no se comparte una.

## Más adelante

- **Programas generados al momento** (la idea de los "LLM OS": Pneuma, Forge OS, Cloudflare OS). El usuario describe lo
  que quiere y el agente escribe un programa pequeño en Dash, que `sesiones` lanza solo con las llaves que necesita y
  con sitio propio para guardar lo suyo.
- **Varios agentes a la vez** (AIOS): repartir el turno entre ellos y guardarles el contexto, como un servicio.

## Qué hay que mirar al diseñarlo

- Veda (GPL-3.0): leer solo sus documentos (`documentation/AGENTIC.md` y lo de las acciones), no su código.
- Qué transporte de MCP sirve entre la caja Linux y DashOS (stdio por un canal, o HTTP local).
- Cómo declara un programa de DashOS sus acciones y cómo se describen (nombre, argumentos, si es reversible).
- Releer las condiciones de Anthropic, OpenAI y Google antes de escribir nada que lance sus programas.

## Cómo encaja

S6 (capacidades y llaves), S43 (el menú, que podría aceptar órdenes en lenguaje natural), la caja Linux (S7 y S25),
ARexx en la caja Amiga, y la guardia que pregunta de `sesiones`.
