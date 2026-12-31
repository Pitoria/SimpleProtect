use pumpkin_plugin_api::events::*;
use pumpkin_plugin_api::host::common::BlockPos;
use pumpkin_plugin_api::uuid::Uuid;
use pumpkin_plugin_api::{Context, EntityType, EventHandler, EventPriority, EventRef, Server};

use crate::events::claim_at;
use crate::state;
use crate::util::{self, ctx_of};

async fn is_attacker_allowed(
    server: &Server,
    claim: &crate::model::Claim,
    att_uuid: Uuid,
    att_str: &str,
) -> bool {
    let role = claim.role_of(att_str, "");
    if role.is_member() {
        return true;
    }
    if let Some(p) = server.get_player_by_uuid(att_uuid) {
        let c = ctx_of(&p);
        if claim.role_of(&c.uuid, &c.name).is_member() {
            return true;
        }
        return util::is_admin_player(&p).await;
    }
    false
}

// ---------------------------------------------------------------------------
// Daño: PvP, animales, invincible
// ---------------------------------------------------------------------------

pub struct EntityDamageByEntityHandler;

impl EventHandler<EntityDamageByEntityEvent> for EntityDamageByEntityHandler {
    async fn handle(&self, server: Server, event: EventRef<'_, EntityDamageByEntityEvent>) {
        let Ok(mut ev) = event.get() else {
            return;
        };
        if ev.cancelled {
            return;
        }
        let world_id = ev.target_world.get_id();
        let Some(target) = ev.target_world.get_entity_by_id(ev.entity_id) else {
            return;
        };
        let target_type = target.get_type();
        let attacker: Option<(Uuid, String)> = {
            let mut out = None;
            if let Some(d) = ev.target_world.get_entity_by_id(ev.damager_id) {
                if d.get_type() == EntityType::Player {
                    let u = d.get_uuid();
                    out = Some((u, u.to_string()));
                }
            }
            if out.is_none() {
                if let Some(u) = ev.shooter_uuid {
                    out = Some((u, u.to_string()));
                }
            }
            out
        };
        let target_pos = util::block_pos_from(target.get_position());
        let Some(claim) = claim_at(&world_id, target_pos) else {
            return;
        };

        if target_type == EntityType::Player {
            if claim.flag_bool("pvp") {
                return;
            }
            let Some((att_uuid, att_str)) = attacker else {
                return;
            };
            if att_str == target.get_uuid().to_string() {
                return;
            }
            if !is_attacker_allowed(&server, &claim, att_uuid, &att_str).await {
                ev.cancelled = true;
                let _ = event.set(ev);
            }
            return;
        }

        // Daño a entidades no jugadoras (animales, mobs, armaduras, etc.)
        if matches!(
            target_type,
            EntityType::Item
                | EntityType::ExperienceOrb
                | EntityType::Arrow
                | EntityType::Tnt
        ) {
            return;
        }
        if claim.flag_bool("damage-animals") {
            return;
        }
        if let Some((att_uuid, att_str)) = attacker {
            if !is_attacker_allowed(&server, &claim, att_uuid, &att_str).await {
                ev.cancelled = true;
                let _ = event.set(ev);
            }
        }
    }
}

pub struct EntityDamageHandler;

impl EventHandler<EntityDamageEvent> for EntityDamageHandler {
    async fn handle(&self, _server: Server, event: EventRef<'_, EntityDamageEvent>) {
        let Ok(mut ev) = event.get() else {
            return;
        };
        if ev.cancelled {
            return;
        }
        let world_id = ev.target_world.get_id();
        let Some(entity) = ev.target_world.get_entity_by_id(ev.entity_id) else {
            return;
        };
        if entity.get_type() != EntityType::Player {
            return;
        }
        let pos = util::block_pos_from(entity.get_position());
        let Some(claim) = claim_at(&world_id, pos) else {
            return;
        };
        if claim.flag_bool("invincible") {
            ev.cancelled = true;
            let _ = event.set(ev);
        }
    }
}

// ---------------------------------------------------------------------------
// Explosiones
// ---------------------------------------------------------------------------

pub struct EntityExplodeHandler;

impl EventHandler<EntityExplodeEvent> for EntityExplodeHandler {
    async fn handle(&self, _server: Server, event: EventRef<'_, EntityExplodeEvent>) {
        let Ok(mut ev) = event.get() else {
            return;
        };
        if ev.cancelled {
            return;
        }
        let world_id = ev.target_world.get_id();
        let kind = match ev.target_world.get_entity_by_id(ev.entity_id).map(|e| e.get_type()) {
            Some(EntityType::Creeper) => "creeper-explosion",
            Some(EntityType::Tnt) | Some(EntityType::TntMinecart) => "tnt",
            _ => "other-explosion",
        };
        let mut changed = false;
        let kept: Vec<BlockPos> = {
            let st = state::state();
            let mut out = Vec::with_capacity(ev.affected_blocks.len());
            for pos in &ev.affected_blocks {
                if let Some(claim) = st.storage.find_at_pos(&world_id, *pos) {
                    if claim.is_protection_block_pos(*pos) || !claim.flag_bool(kind) {
                        changed = true;
                        continue;
                    }
                }
                out.push(*pos);
            }
            out
        };
        if changed {
            ev.affected_blocks = kept;
            if ev.affected_blocks.is_empty() {
                ev.cancelled = true;
            }
            let _ = event.set(ev);
        }
    }
}

pub struct BlockExplodeHandler;

impl EventHandler<BlockExplodeEvent> for BlockExplodeHandler {
    async fn handle(&self, _server: Server, event: EventRef<'_, BlockExplodeEvent>) {
        let Ok(mut ev) = event.get() else {
            return;
        };
        if ev.cancelled {
            return;
        }
        let world_id = ev.target_world.get_id();
        let mut changed = false;
        let kept: Vec<BlockPos> = {
            let st = state::state();
            let mut out = Vec::with_capacity(ev.affected_blocks.len());
            for pos in &ev.affected_blocks {
                if let Some(claim) = st.storage.find_at_pos(&world_id, *pos) {
                    if claim.is_protection_block_pos(*pos) || !claim.flag_bool("other-explosion") {
                        changed = true;
                        continue;
                    }
                }
                out.push(*pos);
            }
            out
        };
        if changed {
            ev.affected_blocks = kept;
            if ev.affected_blocks.is_empty() {
                ev.cancelled = true;
            }
            let _ = event.set(ev);
        }
    }
}

// ---------------------------------------------------------------------------
// Fuego y fluidos
// ---------------------------------------------------------------------------

pub struct BlockSpreadHandler;

impl EventHandler<BlockSpreadEvent> for BlockSpreadHandler {
    async fn handle(&self, _server: Server, event: EventRef<'_, BlockSpreadEvent>) {
        let Ok(mut ev) = event.get() else {
            return;
        };
        if ev.cancelled {
            return;
        }
        let world_id = ev.target_world.get_id();
        let Some(claim) = claim_at(&world_id, ev.target_pos) else {
            return;
        };
        if claim.flag_bool("fire-spread") {
            return;
        }
        let src = ev.target_world.get_block_state(ev.source_pos).block_name;
        let short = src.strip_prefix("minecraft:").unwrap_or(&src);
        if short == "fire" || short == "soul_fire" {
            ev.cancelled = true;
            let _ = event.set(ev);
        }
    }
}

pub struct BlockBurnHandler;

impl EventHandler<BlockBurnEvent> for BlockBurnHandler {
    async fn handle(&self, _server: Server, event: EventRef<'_, BlockBurnEvent>) {
        let Ok(mut ev) = event.get() else {
            return;
        };
        if ev.cancelled {
            return;
        }
        let world_id = ev.target_world.get_id();
        let Some(claim) = claim_at(&world_id, ev.block_pos) else {
            return;
        };
        if !claim.flag_bool("fire-spread") {
            ev.cancelled = true;
            let _ = event.set(ev);
        }
    }
}

pub struct BlockFromToHandler;

impl EventHandler<BlockFromToEvent> for BlockFromToHandler {
    async fn handle(&self, _server: Server, event: EventRef<'_, BlockFromToEvent>) {
        let Ok(mut ev) = event.get() else {
            return;
        };
        if ev.cancelled {
            return;
        }
        let world_id = ev.target_world.get_id();
        let (to_claim, from_claim) = {
            let st = state::state();
            (
                st.storage.find_at_pos(&world_id, ev.to_pos).map(|c| c.id),
                st.storage.find_at_pos(&world_id, ev.from_pos).map(|c| c.id),
            )
        };
        let Some(to_id) = to_claim else {
            return;
        };
        // Bloquea líquidos/fluidos que entren desde afuera del claim.
        if from_claim != Some(to_id) {
            ev.cancelled = true;
            let _ = event.set(ev);
        }
    }
}

// ---------------------------------------------------------------------------
// Pistones
// ---------------------------------------------------------------------------

fn direction_offset(dir: &str) -> Option<(i32, i32, i32)> {
    let d = dir.to_ascii_lowercase();
    if d.contains("north") {
        Some((0, 0, -1))
    } else if d.contains("south") {
        Some((0, 0, 1))
    } else if d.contains("east") {
        Some((1, 0, 0))
    } else if d.contains("west") {
        Some((-1, 0, 0))
    } else if d.contains("up") {
        Some((0, 1, 0))
    } else if d.contains("down") {
        Some((0, -1, 0))
    } else {
        None
    }
}

fn piston_blocked(
    world_id: &str,
    piston_pos: BlockPos,
    blocks: &[BlockPos],
    dir: &str,
    extend: bool,
) -> bool {
    let st = state::state();
    let blocked_at = |pos: BlockPos| -> bool {
        if let Some(claim) = st.storage.find_at_pos(world_id, pos) {
            claim.is_protection_block_pos(pos) || !claim.flag_bool("pistons")
        } else {
            false
        }
    };
    if blocked_at(piston_pos) {
        return true;
    }
    let offset = direction_offset(dir);
    for pos in blocks {
        if blocked_at(*pos) {
            return true;
        }
        // También revisamos el destino del bloque movido (evita empujar bloques de afuera hacia adentro).
        if let Some((dx, dy, dz)) = offset {
            let sign = if extend { 1 } else { -1 };
            let dest = BlockPos {
                x: pos.x + dx * sign,
                y: pos.y + dy * sign,
                z: pos.z + dz * sign,
            };
            if blocked_at(dest) {
                return true;
            }
        }
    }
    false
}

pub struct BlockPistonExtendHandler;

impl EventHandler<BlockPistonExtendEvent> for BlockPistonExtendHandler {
    async fn handle(&self, _server: Server, event: EventRef<'_, BlockPistonExtendEvent>) {
        let Ok(mut ev) = event.get() else {
            return;
        };
        if ev.cancelled {
            return;
        }
        let world_id = ev.target_world.get_id();
        if piston_blocked(&world_id, ev.block_pos, &ev.blocks, &ev.direction, true) {
            ev.cancelled = true;
            let _ = event.set(ev);
        }
    }
}

pub struct BlockPistonRetractHandler;

impl EventHandler<BlockPistonRetractEvent> for BlockPistonRetractHandler {
    async fn handle(&self, _server: Server, event: EventRef<'_, BlockPistonRetractEvent>) {
        let Ok(mut ev) = event.get() else {
            return;
        };
        if ev.cancelled {
            return;
        }
        let world_id = ev.target_world.get_id();
        if piston_blocked(&world_id, ev.block_pos, &ev.blocks, &ev.direction, false) {
            ev.cancelled = true;
            let _ = event.set(ev);
        }
    }
}

pub fn register(context: &Context) {
    macro_rules! reg {
        ($ty:ty, $handler:expr) => {
            context.register_event_handler::<$ty, _>($handler, EventPriority::High, true);
        };
    }
    reg!(EntityDamageByEntityEvent, EntityDamageByEntityHandler);
    reg!(EntityDamageEvent, EntityDamageHandler);
    reg!(EntityExplodeEvent, EntityExplodeHandler);
    reg!(BlockExplodeEvent, BlockExplodeHandler);
    reg!(BlockSpreadEvent, BlockSpreadHandler);
    reg!(BlockBurnEvent, BlockBurnHandler);
    reg!(BlockFromToEvent, BlockFromToHandler);
    reg!(BlockPistonExtendEvent, BlockPistonExtendHandler);
    reg!(BlockPistonRetractEvent, BlockPistonRetractHandler);

    crate::events_misc::register(context);
}
