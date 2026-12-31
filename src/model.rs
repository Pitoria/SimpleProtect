use std::collections::BTreeMap;
use std::fmt;

use pumpkin_plugin_api::host::common::BlockPos;
use serde::de::Visitor;
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Jugadores / roles
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlayerRef {
    /// UUID de Minecraft (vacío si el jugador se agregó offline por nombre).
    #[serde(default)]
    pub uuid: String,
    pub name: String,
}

impl PlayerRef {
    pub fn new(uuid: String, name: String) -> Self {
        Self { uuid, name }
    }

    /// Si tenemos UUID, comparamos por UUID; si no, por nombre (sin distinguir mayúsculas).
    pub fn matches(&self, uuid: &str, name: &str) -> bool {
        if !self.uuid.is_empty() && !uuid.is_empty() {
            self.uuid.eq_ignore_ascii_case(uuid)
        } else {
            !name.is_empty() && self.name.eq_ignore_ascii_case(name)
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    Owner,
    CoOwner,
    Member,
    Visitor,
}

impl Role {
    pub fn is_member(self) -> bool {
        !matches!(self, Role::Visitor)
    }

    pub fn is_manager(self) -> bool {
        matches!(self, Role::Owner | Role::CoOwner)
    }
}

// ---------------------------------------------------------------------------
// Flags compatibles con WorldGuard (subconjunto implementado)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum FlagValue {
    Bool(bool),
    Str(String),
}

impl FlagValue {
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            FlagValue::Bool(b) => Some(*b),
            FlagValue::Str(s) => parse_bool(s),
        }
    }

    pub fn display(&self) -> String {
        match self {
            FlagValue::Bool(b) => b.to_string(),
            FlagValue::Str(s) => {
                if s.is_empty() {
                    "(vacío)".to_string()
                } else {
                    s.clone()
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FlagKind {
    Bool,
    Str,
}

pub struct FlagDef {
    pub name: &'static str,
    pub kind: FlagKind,
    pub default_bool: bool,
    pub default_str: &'static str,
    pub description: &'static str,
}

impl FlagDef {
    pub fn default_value(&self) -> FlagValue {
        match self.kind {
            FlagKind::Bool => FlagValue::Bool(self.default_bool),
            FlagKind::Str => FlagValue::Str(self.default_str.to_string()),
        }
    }

    pub fn default_display(&self) -> String {
        match self.kind {
            FlagKind::Bool => self.default_bool.to_string(),
            FlagKind::Str => {
                if self.default_str.is_empty() {
                    "(vacío)".to_string()
                } else {
                    self.default_str.to_string()
                }
            }
        }
    }
}

pub const FLAGS: &[FlagDef] = &[
    FlagDef {
        name: "build",
        kind: FlagKind::Bool,
        default_bool: false,
        default_str: "",
        description: "Permite a no-miembros construir (romper y colocar) en el claim.",
    },
    FlagDef {
        name: "block-break",
        kind: FlagKind::Bool,
        default_bool: false,
        default_str: "",
        description: "Permite a no-miembros romper bloques.",
    },
    FlagDef {
        name: "block-place",
        kind: FlagKind::Bool,
        default_bool: false,
        default_str: "",
        description: "Permite a no-miembros colocar bloques.",
    },
    FlagDef {
        name: "use",
        kind: FlagKind::Bool,
        default_bool: false,
        default_str: "",
        description: "Permite a no-miembros usar bloques (puertas, botones, palancas, etc.).",
    },
    FlagDef {
        name: "interact",
        kind: FlagKind::Bool,
        default_bool: false,
        default_str: "",
        description: "Permite a no-miembros interactuar con entidades (marcos, armaduras, etc.).",
    },
    FlagDef {
        name: "chest-access",
        kind: FlagKind::Bool,
        default_bool: false,
        default_str: "",
        description: "Permite a no-miembros abrir cofres y contenedores.",
    },
    FlagDef {
        name: "pvp",
        kind: FlagKind::Bool,
        default_bool: true,
        default_str: "",
        description: "Permite PvP dentro del claim.",
    },
    FlagDef {
        name: "mob-spawning",
        kind: FlagKind::Bool,
        default_bool: true,
        default_str: "",
        description: "Permite el spawn de mobs dentro del claim.",
    },
    FlagDef {
        name: "tnt",
        kind: FlagKind::Bool,
        default_bool: true,
        default_str: "",
        description: "Permite que la TNT rompa bloques dentro del claim.",
    },
    FlagDef {
        name: "creeper-explosion",
        kind: FlagKind::Bool,
        default_bool: true,
        default_str: "",
        description: "Permite que los creepers rompan bloques dentro del claim.",
    },
    FlagDef {
        name: "other-explosion",
        kind: FlagKind::Bool,
        default_bool: true,
        default_str: "",
        description: "Permite otras explosiones (camas, anclas, etc.) dentro del claim.",
    },
    FlagDef {
        name: "fire-spread",
        kind: FlagKind::Bool,
        default_bool: true,
        default_str: "",
        description: "Permite la propagación del fuego dentro del claim.",
    },
    FlagDef {
        name: "item-drop",
        kind: FlagKind::Bool,
        default_bool: true,
        default_str: "",
        description: "Permite a no-miembros tirar ítems dentro del claim.",
    },
    FlagDef {
        name: "item-pickup",
        kind: FlagKind::Bool,
        default_bool: true,
        default_str: "",
        description: "Permite a no-miembros levantar ítems dentro del claim.",
    },
    FlagDef {
        name: "sleep",
        kind: FlagKind::Bool,
        default_bool: true,
        default_str: "",
        description: "Permite a no-miembros usar camas dentro del claim.",
    },
    FlagDef {
        name: "entry",
        kind: FlagKind::Bool,
        default_bool: true,
        default_str: "",
        description: "Permite el ingreso de no-miembros al claim.",
    },
    FlagDef {
        name: "exit",
        kind: FlagKind::Bool,
        default_bool: true,
        default_str: "",
        description: "Permite la salida de no-miembros del claim.",
    },
    FlagDef {
        name: "invincible",
        kind: FlagKind::Bool,
        default_bool: false,
        default_str: "",
        description: "Los jugadores dentro del claim no reciben daño.",
    },
    FlagDef {
        name: "natural-health-regen",
        kind: FlagKind::Bool,
        default_bool: true,
        default_str: "",
        description: "Permite la regeneración natural de vida de no-miembros.",
    },
    FlagDef {
        name: "pistons",
        kind: FlagKind::Bool,
        default_bool: false,
        default_str: "",
        description: "Permite que los pistones muevan bloques dentro del claim.",
    },
    FlagDef {
        name: "damage-animals",
        kind: FlagKind::Bool,
        default_bool: true,
        default_str: "",
        description: "Permite a no-miembros dañar animales/entidades dentro del claim.",
    },
    FlagDef {
        name: "notify-enter",
        kind: FlagKind::Bool,
        default_bool: true,
        default_str: "",
        description: "Mostrar el mensaje de 'greeting' al entrar al claim.",
    },
    FlagDef {
        name: "notify-leave",
        kind: FlagKind::Bool,
        default_bool: true,
        default_str: "",
        description: "Mostrar el mensaje de 'farewell' al salir del claim.",
    },
    FlagDef {
        name: "greeting",
        kind: FlagKind::Str,
        default_bool: true,
        default_str: "",
        description: "Mensaje para no-miembros al entrar. Variables: {owner}, {members}, {id}, {x}, {y}, {z}.",
    },
    FlagDef {
        name: "farewell",
        kind: FlagKind::Str,
        default_bool: true,
        default_str: "",
        description: "Mensaje para no-miembros al salir. Variables: {owner}, {members}, {id}, {x}, {y}, {z}.",
    },
    FlagDef {
        name: "entry-deny-message",
        kind: FlagKind::Str,
        default_bool: true,
        default_str: "",
        description: "Mensaje cuando se deniega la entrada (si está vacío usa deny-message).",
    },
    FlagDef {
        name: "exit-deny-message",
        kind: FlagKind::Str,
        default_bool: true,
        default_str: "",
        description: "Mensaje cuando se deniega la salida (si está vacío usa deny-message).",
    },
    FlagDef {
        name: "deny-message",
        kind: FlagKind::Str,
        default_bool: true,
        default_str: "",
        description: "Mensaje genérico cuando se deniega una acción en el claim.",
    },
];

pub fn flag_def(name: &str) -> Option<&'static FlagDef> {
    FLAGS.iter().find(|f| f.name.eq_ignore_ascii_case(name))
}

pub fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "allow" | "yes" | "on" | "1" | "permit" => Some(true),
        "false" | "deny" | "no" | "off" | "0" => Some(false),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Claim
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Claim {
    pub id: u64,
    pub world: String,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub block: String,
    pub owner: PlayerRef,
    #[serde(default)]
    pub owners: Vec<PlayerRef>,
    #[serde(default)]
    pub members: Vec<PlayerRef>,
    pub radius: i32,
    #[serde(default)]
    pub flags: BTreeMap<String, FlagValue>,
    #[serde(default)]
    pub created_at: u64,
}

impl Claim {
    pub fn is_protection_block_pos(&self, pos: BlockPos) -> bool {
        self.x == pos.x && self.y == pos.y && self.z == pos.z
    }

    pub fn contains_xz(&self, world: &str, x: i32, z: i32) -> bool {
        self.world == world
            && (x - self.x).abs() <= self.radius
            && (z - self.z).abs() <= self.radius
    }

    pub fn overlaps(&self, world: &str, x: i32, z: i32, radius: i32) -> bool {
        self.world == world
            && (x - self.x).abs() <= radius + self.radius
            && (z - self.z).abs() <= radius + self.radius
    }

    pub fn side(&self) -> i32 {
        self.radius * 2 + 1
    }

    pub fn role_of(&self, uuid: &str, name: &str) -> Role {
        if self.owner.matches(uuid, name) {
            Role::Owner
        } else if self.owners.iter().any(|p| p.matches(uuid, name)) {
            Role::CoOwner
        } else if self.members.iter().any(|p| p.matches(uuid, name)) {
            Role::Member
        } else {
            Role::Visitor
        }
    }

    pub fn flag_bool(&self, name: &str) -> bool {
        if let Some(value) = self.flags.get(name) {
            if let Some(b) = value.as_bool() {
                return b;
            }
        }
        flag_def(name).map(|d| d.default_bool).unwrap_or(true)
    }

    /// Valor visible/efectivo de un flag (bool como "true"/"false", texto tal cual).
    pub fn flag_display(&self, name: &str) -> String {
        if let Some(value) = self.flags.get(name) {
            return value.display();
        }
        flag_def(name).map(|d| d.default_display()).unwrap_or_else(|| "true".to_string())
    }

    /// Mensaje de texto configurado en el claim (None si está vacío o no está seteado).
    pub fn message_flag(&self, name: &str) -> Option<String> {
        match self.flags.get(name) {
            Some(FlagValue::Str(s)) if !s.trim().is_empty() => Some(s.clone()),
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------
// Storage / Config
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Storage {
    #[serde(default)]
    pub next_id: u64,
    #[serde(default)]
    pub claims: Vec<Claim>,
}

impl Default for Storage {
    fn default() -> Self {
        Self {
            next_id: 1,
            claims: Vec::new(),
        }
    }
}

impl Storage {
    pub fn find_at(&self, world: &str, x: i32, z: i32) -> Option<&Claim> {
        self.claims.iter().find(|c| c.contains_xz(world, x, z))
    }

    pub fn find_at_pos(&self, world: &str, pos: BlockPos) -> Option<&Claim> {
        self.find_at(world, pos.x, pos.z)
    }

    pub fn find_by_block(&self, world: &str, pos: BlockPos) -> Option<&Claim> {
        self.claims
            .iter()
            .find(|c| c.world == world && c.is_protection_block_pos(pos))
    }

    pub fn find_by_id(&self, id: u64) -> Option<&Claim> {
        self.claims.iter().find(|c| c.id == id)
    }

    pub fn remove(&mut self, id: u64) -> Option<Claim> {
        let idx = self.claims.iter().position(|c| c.id == id)?;
        Some(self.claims.remove(idx))
    }

    pub fn owned_count(&self, uuid: &str, name: &str) -> u32 {
        self.claims
            .iter()
            .filter(|c| c.owner.matches(uuid, name))
            .count() as u32
    }
}

fn default_radius() -> i32 {
    16
}

fn default_true() -> bool {
    true
}

fn default_deny_message() -> String {
    "&cNo tenés permiso para hacer eso acá.".to_string()
}

fn default_claim_distance() -> u32 {
    6
}

fn normalize_item_id(raw: &str) -> String {
    let s = raw.trim().to_ascii_lowercase();
    if s.is_empty() {
        return String::new();
    }
    if s.contains(':') {
        s
    } else {
        format!("minecraft:{s}")
    }
}

fn parse_cost_text(raw: &str) -> ClaimCost {
    let s = raw.trim();
    if s.is_empty()
        || matches!(
            s.to_ascii_lowercase().as_str(),
            "free" | "none" | "gratis" | "0"
        )
    {
        return ClaimCost::Free;
    }
    let mut parts = s.split_whitespace();
    let first = parts.next().unwrap_or("");
    let second = parts.next();
    if second.is_none() {
        if let Ok(n) = first.parse::<i64>() {
            return if n > 0 {
                ClaimCost::Money(n)
            } else {
                ClaimCost::Free
            };
        }
    }
    let amount = match second {
        Some(v) => match v.parse::<u32>() {
            Ok(n) if n > 0 => n,
            _ => return ClaimCost::Free,
        },
        None => 1,
    };
    let item = normalize_item_id(first);
    if item.is_empty() {
        ClaimCost::Free
    } else {
        ClaimCost::Item {
            item,
            amount: amount.min(64),
        }
    }
}

/// Costo de `/ps claim` configurado en `claim-cost`.
/// Acepta: `0`/`"free"` (gratis), un número (dinero en PVault) o `"item cantidad"`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClaimCost {
    Free,
    Money(i64),
    Item { item: String, amount: u32 },
}

impl Default for ClaimCost {
    fn default() -> Self {
        Self::Free
    }
}

impl ClaimCost {
    pub fn normalized(self) -> Self {
        match self {
            ClaimCost::Money(n) if n > 0 => ClaimCost::Money(n),
            ClaimCost::Money(_) => ClaimCost::Free,
            ClaimCost::Item { item, amount } => {
                let item = normalize_item_id(&item);
                if item.is_empty() {
                    ClaimCost::Free
                } else {
                    ClaimCost::Item {
                        item,
                        amount: amount.clamp(1, 64),
                    }
                }
            }
            ClaimCost::Free => ClaimCost::Free,
        }
    }

}

impl Serialize for ClaimCost {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        match self {
            ClaimCost::Free => serializer.serialize_i64(0),
            ClaimCost::Money(n) => serializer.serialize_i64(*n),
            ClaimCost::Item { item, amount } => {
                serializer.serialize_str(&format!("{item} {amount}"))
            }
        }
    }
}

impl<'de> Deserialize<'de> for ClaimCost {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct ClaimCostVisitor;

        impl<'de> Visitor<'de> for ClaimCostVisitor {
            type Value = ClaimCost;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("un número (dinero), un texto como \"diamond 16\", o 0/free")
            }

            fn visit_i64<E>(self, v: i64) -> Result<ClaimCost, E> {
                Ok(if v > 0 {
                    ClaimCost::Money(v)
                } else {
                    ClaimCost::Free
                })
            }

            fn visit_u64<E>(self, v: u64) -> Result<ClaimCost, E> {
                Ok(if v == 0 {
                    ClaimCost::Free
                } else if v <= i64::MAX as u64 {
                    ClaimCost::Money(v as i64)
                } else {
                    ClaimCost::Money(i64::MAX)
                })
            }

            fn visit_f64<E>(self, v: f64) -> Result<ClaimCost, E> {
                Ok(if v.is_finite() && v > 0.0 {
                    ClaimCost::Money(v.round() as i64)
                } else {
                    ClaimCost::Free
                })
            }

            fn visit_str<E>(self, v: &str) -> Result<ClaimCost, E> {
                Ok(parse_cost_text(v))
            }

            fn visit_string<E>(self, v: String) -> Result<ClaimCost, E> {
                Ok(parse_cost_text(&v))
            }

            fn visit_unit<E>(self) -> Result<ClaimCost, E> {
                Ok(ClaimCost::Free)
            }

            fn visit_none<E>(self) -> Result<ClaimCost, E> {
                Ok(ClaimCost::Free)
            }
        }

        deserializer.deserialize_any(ClaimCostVisitor)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    /// Radio del claim en bloques alrededor del bloque de protección (claim de (2*radio+1) x (2*radio+1)).
    #[serde(default = "default_radius")]
    pub radius: i32,
    /// Máximo de claims por jugador (0 = sin límite).
    #[serde(default)]
    pub max_claims_per_player: u32,
    /// Mensaje por defecto cuando se deniega una acción.
    #[serde(default = "default_deny_message")]
    pub deny_message: String,
    /// Exigir que el bloque de protección sea un cubo completo (full cube).
    #[serde(default = "default_true")]
    pub require_full_cube: bool,
    /// Distancia máxima (en bloques) para seleccionar el bloque con la mirada en /ps claim.
    #[serde(default = "default_claim_distance")]
    pub claim_distance: u32,
    /// Costo para crear un claim: 0/free = gratis, número = dinero (PVault), "item cantidad" = ítems.
    #[serde(default, rename = "claim-cost", alias = "claim_cost")]
    pub claim_cost: ClaimCost,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            radius: default_radius(),
            max_claims_per_player: 0,
            deny_message: default_deny_message(),
            require_full_cube: true,
            claim_distance: default_claim_distance(),
            claim_cost: ClaimCost::Free,
        }
    }
}

impl Config {
    pub fn sanitized(mut self) -> Self {
        if self.radius < 1 {
            self.radius = 1;
        }
        if self.radius > 64 {
            self.radius = 64;
        }
        if self.claim_distance < 1 {
            self.claim_distance = 1;
        }
        if self.claim_distance > 16 {
            self.claim_distance = 16;
        }
        if self.deny_message.trim().is_empty() {
            self.deny_message = default_deny_message();
        }
        self.claim_cost = self.claim_cost.normalized();
        self
    }
}
