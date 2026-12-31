# SimpleProtect

Plugin para servidores [Pumpkin](https://pumpkinmc.org) (Rust → WASM `wasm32-wasip3`): reclamás un bloque sólido cualquiera como **bloque de protección** y protege un área cuadrada a su alrededor, con **miembros**, **co-dueños** y **flags compatibles con WorldGuard**.

- API: `pumpkin-plugin-api = "0.3.0+26.4-26.70"` (WIT `pumpkin:plugin@0.2.0`)
- Probado contra Pumpkin `0.3.1+26.4.1-26.70` (Java 26.4 / Bedrock 26.70)
- Datos en `plugins/data/simpleprotect/` (`config.json` y `claims.json`)

## Compilar

Requisitos: Rust estable con el target `wasm32-wasip3`.

```bash
rustup target add wasm32-wasip3
cargo build --release
# salida: target/wasm32-wasip3/release/simpleprotect.wasm
```

El repo incluye GitHub Actions (`.github/workflows/build.yml`): en cada push compila y sube el `.wasm` como artifact, y al pushear un tag `v*` crea un Release con `simpleprotect.wasm` y su `.sha256`.

## Instalar

1. Copiá `simpleprotect.wasm` a `plugins/` del servidor Pumpkin.
2. Reiniciá el servidor (o recargá plugins).
3. Al primer arranque se crea `plugins/data/simpleprotect/config.json`.

### Configuración (`plugins/data/simpleprotect/config.json`)

```json
{
  "radius": 16,
  "max_claims_per_player": 0,
  "deny_message": "&cNo tenés permiso para hacer eso acá.",
  "require_full_cube": true,
  "claim_distance": 6,
  "claim-cost": 0
}
```

| Campo | Default | Descripción |
|---|---|---|
| `radius` | `16` | Radio en bloques alrededor del bloque de protección (el claim mide `(2*radio+1)` × `(2*radio+1)`). Se guarda por claim al crearlo. Rango 1..64. |
| `max_claims_per_player` | `0` | Máximo de claims por jugador (`0` = sin límite). |
| `deny_message` | `&cNo tenés permiso...` | Mensaje por defecto cuando se deniega una acción. |
| `require_full_cube` | `true` | Exige que el bloque de protección sea un cubo completo (`is_full_cube`). |
| `claim_distance` | `6` | Distancia máxima (bloques) para seleccionar el bloque con la mirada. |
| `claim-cost` | `0` | Costo de `/ps claim`: `0`/`"free"` = gratis; un número (`1000`) = dinero con PVault; `"diamond 16"` = 16 ítems de ese ID. |

Ejemplos de `claim-cost`:

```json
"claim-cost": 1000
```
Cobra 1000 unidades de moneda (con la config actual de PVault, `$1000.00`) al crear el claim. Requiere que PVault esté cargado; si no alcanza el saldo o PVault no está disponible, el claim no se crea.

```json
"claim-cost": "diamond 16"
```
Descuenta 16 diamantes del inventario del jugador al crear el claim. También acepta IDs con namespace (`"minecraft:diamond 16"`). Si no tiene suficientes, el claim no se crea.

Los cambios se aplican con `/ps reload` (los claims existentes mantienen su radio).

## Uso rápido

1. Parate al lado de un bloque sólido cualquiera (piedra, madera, diamante, etc.) y miralo.
2. `/ps claim` → ese bloque pasa a ser el **bloque de protección** del claim.
3. Click derecho en el bloque de protección → info del claim.
4. `/ps add <jugador>` → miembro (construye e interactúa).
5. `/ps addowner <jugador>` → co-dueño (gestiona claim, miembros y flags).
6. `/ps flag <flag> <valor>` → configura flags.
7. Para eliminar el claim: rompé el bloque de protección (dueño/co-dueño/admin) o usá `/ps unclaim`.

## Comandos (`/ps`, alias `/simpleprotect`, `/pstones`)

| Comando | Quién | Qué hace |
|---|---|---|
| `/ps help` | todos | Lista de comandos. |
| `/ps claim` | todos (`simpleprotect.claim`) | Crea un claim usando como bloque de protección el bloque sólido que estás mirando. Valida que no se solape con otro claim. |
| `/ps info [id]` | todos | Info del claim (mirando el bloque de protección o parado dentro). Con `id` muestra ese claim. |
| `/ps list [jugador]` | todos (con argumento: admin o uno mismo) | Lista tus claims (como dueño/co-dueño) o los de otro jugador. |
| `/ps add <jugador>` | dueño/co-dueño/admin | Agrega miembro. |
| `/ps remove <jugador>` | dueño/co-dueño/admin | Quita miembro. |
| `/ps addowner <jugador>` | dueño original/admin | Agrega co-dueño (si era miembro, lo pasa a co-dueño). |
| `/ps removeowner <jugador>` | dueño original/admin | Quita co-dueño. |
| `/ps flags` | dueño/co-dueño/admin | Lista todas las flags con valor actual, default y descripción. |
| `/ps flag <flag>` | dueño/co-dueño/admin | Muestra el valor actual de la flag. |
| `/ps flag <flag> <valor>` | dueño/co-dueño/admin | Cambia la flag (`allow`/`deny`/`true`/`false` o `reset`). Para flags de texto, el valor es todo lo que sigue (admite espacios). |
| `/ps unclaim` (alias `/ps delete`) | dueño/co-dueño/admin | Elimina el claim; el bloque de protección queda como bloque normal. |
| `/ps reload` | admin | Recarga `config.json`. |
| `/ps bypass` | admin | Activa/desactiva bypass total de protecciones para tu usuario. |

Para los comandos de gestión, el claim se elige así: si mirás un bloque de protección, ese claim; si no, el claim donde estás parado. Necesitás ser dueño, co-dueño o admin.

Permisos: `simpleprotect.command` (allow), `simpleprotect.claim` (allow), `simpleprotect.admin` (op nivel 4). Además, nivel de permiso ≥ 3 (admin/owner) cuenta como admin.

## Roles

| Rol | Construir/interactuar | Gestionar miembros y flags | Agregar/quitar co-dueños | Romper bloque de protección / unclaim |
|---|---|---|---|---|
| Dueño | Sí | Sí | Sí | Sí |
| Co-dueño | Sí | Sí | No | Sí |
| Miembro | Sí | No | No | No |
| Visitante | Según flags | No | No | No |
| Admin (`simpleprotect.admin`, op ≥ 3 o bypass) | Sí | Sí | Sí | Sí |

## Flags (compatibles con WorldGuard)

Las flags se evalúan para **no-miembros** (visitantes). Dueño, co-dueños, miembros y admins siempre pueden construir/interactuar. Las flags booleanas aceptan `allow`/`deny` (o `true`/`false`, `on`/`off`, `yes`/`no`, `1`/`0`); `reset` vuelve al default.

| Flag | Default | Efecto |
|---|---|---|
| `build` | `deny` | Permite a no-miembros construir (romper y colocar). |
| `block-break` | `deny` | Permite a no-miembros romper bloques. |
| `block-place` | `deny` | Permite a no-miembros colocar bloques. |
| `use` | `deny` | Permite a no-miembros usar bloques (puertas, botones, palancas, etc.). |
| `chest-access` | `deny` | Permite a no-miembros abrir cofres y contenedores. |
| `interact` | `deny` | Permite a no-miembros interactuar con entidades (marcos, armaduras, etc.). |
| `pvp` | `allow` | Si es `deny`, no se permite PvP dentro del claim (los miembros/admin sí pueden atacar). |
| `mob-spawning` | `allow` | Si es `deny`, no spawnean mobs dentro del claim (los miembros con huevos de spawn sí pueden). |
| `tnt` | `allow` | Si es `deny`, la TNT no rompe bloques dentro del claim. |
| `creeper-explosion` | `allow` | Si es `deny`, los creepers no rompen bloques dentro del claim. |
| `other-explosion` | `allow` | Si es `deny`, camas/anclas/otras explosiones no rompen bloques del claim. |
| `fire-spread` | `allow` | Si es `deny`, el fuego no se propaga ni quema bloques del claim. |
| `item-drop` | `allow` | Si es `deny`, no-miembros no pueden tirar ítems dentro del claim. |
| `item-pickup` | `allow` | Si es `deny`, no-miembros no pueden levantar ítems dentro del claim. |
| `sleep` | `allow` | Si es `deny`, no-miembros no pueden usar camas del claim. |
| `entry` | `allow` | Si es `deny`, no-miembros no pueden entrar al claim (movimiento/teletransporte). |
| `exit` | `allow` | Si es `deny`, no-miembros no pueden salir del claim. |
| `invincible` | `deny` | Si es `allow`, los jugadores dentro del claim no reciben daño. |
| `natural-health-regen` | `allow` | Si es `deny`, no-miembros no regeneran vida naturalmente dentro del claim. |
| `pistons` | `deny` | Si es `deny`, los pistones no pueden mover bloques dentro/del claim ni empujar bloques hacia adentro. |
| `damage-animals` | `allow` | Si es `deny`, no-miembros no pueden dañar animales/entidades dentro del claim. |
| `notify-enter` | `allow` | Si es `deny`, no se muestra `greeting` al entrar. |
| `notify-leave` | `allow` | Si es `deny`, no se muestra `farewell` al salir. |
| `greeting` | *(vacío)* | Mensaje de texto al entrar no-miembros. |
| `farewell` | *(vacío)* | Mensaje de texto al salir no-miembros. |
| `entry-deny-message` | *(vacío)* | Mensaje cuando se deniega la entrada (si está vacío usa `deny-message`). |
| `exit-deny-message` | *(vacío)* | Mensaje cuando se deniega la salida (si está vacío usa `deny-message`). |
| `deny-message` | *(vacío)* | Mensaje genérico al denegar una acción en el claim (si está vacío usa `deny_message` de la config). |

### Variables en mensajes

En `greeting`, `farewell`, `entry-deny-message`, `exit-deny-message`, `deny-message` y en `deny_message` de la config se reemplazan:

`{owner}`, `{coowners}`, `{members}`, `{id}`, `{x}`, `{y}`, `{z}`, `{radius}`, `{size}`, `{world}`, `{block}`.

Ejemplo:

```
/ps flag greeting &eBienvenido a la casa de {owner}
/ps flag pvp deny
/ps flag chest-access allow
/ps flag entry deny
/ps flag entry-deny-message &cNo podés entrar al claim de {owner}.
```

## Qué protege

- Romper/colocar bloques (incluye bloques de contenedores y el bloque de protección).
- Interacción con bloques y contenedores (cofres, hornos, tolvas, etc.).
- El bloque de protección no se puede romper, explotar ni mover con pistones (salvo dueño/co-dueño/admin al romperlo, que elimina el claim).
- PvP, daño a entidades, explosiones (TNT, creepers, camas/anclas), propagación de fuego, pistones.
- Ingreso/salida y mensajes de bienvenida/despedida.
- Flujos de líquidos desde afuera hacia adentro del claim.
- Spawn de mobs, camas, drops, pickup, regeneración natural, marcos/cuadros/armaduras colgantes.

## Notas

- El claim es 2D (X/Z) en todo el alto del mundo.
- El bloque de protección puede ser cualquier bloque sólido existente en el mundo; el costo opcional de `/ps claim` se configura con `claim-cost`.
- Los claims no pueden solaparse.
- `plugins/data/simpleprotect/claims.json` se guarda de forma atómica (`claims.json.tmp` → rename) en cada cambio.
- Si un jugador se agrega por nombre estando offline, se guarda solo el nombre y se compara por nombre (sin distinguir mayúsculas) hasta que se lo pueda resolver online.
