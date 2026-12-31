use pumpkin_plugin_api::events::*;
use pumpkin_plugin_api::player::Player;
use pumpkin_plugin_api::{Context, EntityType, EventHandler, EventPriority, EventRef, Server};

use crate::events::{access_of, claim_at};
use crate::util;

// ---------------------------------------------------------------------------
// Spawns de mobs
// ---------------------------------------------------------------------------

pub struct CreatureSpawnHandler;

impl EventHandler<CreatureSpawnEvent> for CreatureSpawnHandler {
    async fn handle(&self, _server: Server, event: EventRef<'_, CreatureSpawnEvent>) {
        let Ok(mut ev) = event.get() else {
            return;
        };
        if ev.cancelled {
            return;
        }
        let world_id = ev.target_world.get_id();
        let pos = util::block_pos_from(ev.position);
        let Some(claim) = claim_at(&world_id, pos) else {
            return;
        };
        if claim.flag_bool("mob-spawning") {
            return;
        }
        if let Some(player) = ev.player.as_ref() {
            let acc = access_of(player, &claim).await;
            if acc.member() {
                return;
            }
        }
        ev.cancelled = true;
        let _ = event.set(ev);
    }
}

// ---------------------------------------------------------------------------
// Camas, drops, pickup, regeneración
// ---------------------------------------------------------------------------

pub struct PlayerBedEnterHandler;

impl EventHandler<PlayerBedEnterEvent> for PlayerBedEnterHandler {
    async fn handle(&self, _server: Server, event: EventRef<'_, PlayerBedEnterEvent>) {
        let Ok(mut ev) = event.get() else {
            return;
        };
        if ev.cancelled {
            return;
        }
        let world_id = ev.player.get_world().get_id();
        let Some(claim) = claim_at(&world_id, ev.bed_pos) else {
            return;
        };
        let acc = access_of(&ev.player, &claim).await;
        if !(acc.member() || claim.flag_bool("sleep")) {
            util::deny_player(&ev.player, &claim);
            ev.cancelled = true;
            let _ = event.set(ev);
        }
    }
}

pub struct PlayerDropItemHandler;

impl EventHandler<PlayerDropItemEvent> for PlayerDropItemHandler {
    async fn handle(&self, _server: Server, event: EventRef<'_, PlayerDropItemEvent>) {
        let Ok(mut ev) = event.get() else {
            return;
        };
        if ev.cancelled {
            return;
        }
        let world_id = ev.player.get_world().get_id();
        let pos = util::block_pos_from(ev.player.get_position());
        let Some(claim) = claim_at(&world_id, pos) else {
            return;
        };
        if claim.flag_bool("item-drop") {
            return;
        }
        let acc = access_of(&ev.player, &claim).await;
        if !acc.member() {
            util::deny_player(&ev.player, &claim);
            ev.cancelled = true;
            let _ = event.set(ev);
        }
    }
}

fn find_online_player_by_entity_id(server: &Server, entity_id: i32) -> Option<Player> {
    server
        .get_all_players()
        .into_iter()
        .find(|p| p.as_entity().get_id() as i32 == entity_id)
}

pub struct EntityPickupItemHandler;

impl EventHandler<EntityPickupItemEvent> for EntityPickupItemHandler {
    async fn handle(&self, server: Server, event: EventRef<'_, EntityPickupItemEvent>) {
        let Ok(mut ev) = event.get() else {
            return;
        };
        if ev.cancelled {
            return;
        }
        let Some(player) = find_online_player_by_entity_id(&server, ev.entity_id) else {
            return;
        };
        let world_id = player.get_world().get_id();
        let pos = util::block_pos_from(player.get_position());
        let Some(claim) = claim_at(&world_id, pos) else {
            return;
        };
        if claim.flag_bool("item-pickup") {
            return;
        }
        let acc = access_of(&player, &claim).await;
        if !acc.member() {
            util::deny_player(&player, &claim);
            ev.cancelled = true;
            let _ = event.set(ev);
        }
    }
}

pub struct EntityRegainHealthHandler;

impl EventHandler<EntityRegainHealthEvent> for EntityRegainHealthHandler {
    async fn handle(&self, server: Server, event: EventRef<'_, EntityRegainHealthEvent>) {
        let Ok(mut ev) = event.get() else {
            return;
        };
        if ev.cancelled {
            return;
        }
        let Some(player) = find_online_player_by_entity_id(&server, ev.entity_id) else {
            return;
        };
        let world_id = player.get_world().get_id();
        let pos = util::block_pos_from(player.get_position());
        let Some(claim) = claim_at(&world_id, pos) else {
            return;
        };
        if claim.flag_bool("natural-health-regen") {
            return;
        }
        let acc = access_of(&player, &claim).await;
        if !acc.member() {
            ev.cancelled = true;
            let _ = event.set(ev);
        }
    }
}

// ---------------------------------------------------------------------------
// Entidades: marcos, armaduras, cuadros colgantes
// ---------------------------------------------------------------------------

pub struct PlayerInteractEntityHandler;

impl EventHandler<PlayerInteractEntityEvent> for PlayerInteractEntityHandler {
    async fn handle(&self, _server: Server, event: EventRef<'_, PlayerInteractEntityEvent>) {
        let Ok(mut ev) = event.get() else {
            return;
        };
        if ev.cancelled {
            return;
        }
        let world = ev.player.get_world();
        let world_id = world.get_id();
        let Some(entity) = world.get_entity_by_id(ev.entity_id) else {
            return;
        };
        if entity.get_type() == EntityType::Player {
            return;
        }
        let pos = util::block_pos_from(entity.get_position());
        let Some(claim) = claim_at(&world_id, pos) else {
            return;
        };
        let acc = access_of(&ev.player, &claim).await;
        if !(acc.member() || claim.flag_bool("interact")) {
            util::deny_player(&ev.player, &claim);
            ev.cancelled = true;
            let _ = event.set(ev);
        }
    }
}

pub struct HangingBreakByEntityHandler;

impl EventHandler<HangingBreakByEntityEvent> for HangingBreakByEntityHandler {
    async fn handle(&self, server: Server, event: EventRef<'_, HangingBreakByEntityEvent>) {
        let Ok(mut ev) = event.get() else {
            return;
        };
        if ev.cancelled {
            return;
        }
        let world_id = ev.target_world.get_id();
        let Some(hanging) = ev.target_world.get_entity_by_id(ev.entity_id) else {
            return;
        };
        let pos = util::block_pos_from(hanging.get_position());
        let Some(claim) = claim_at(&world_id, pos) else {
            return;
        };
        let remover_uuid = ev
            .target_world
            .get_entity_by_id(ev.remover_entity_id)
            .and_then(|e| {
                if e.get_type() == EntityType::Player {
                    Some(e.get_uuid())
                } else {
                    None
                }
            });
        let Some(uuid) = remover_uuid else {
            // Removido por algo que no es jugador (flecha, mob, etc.): protegido.
            ev.cancelled = true;
            let _ = event.set(ev);
            return;
        };
        let Some(player) = server.get_player_by_uuid(uuid) else {
            ev.cancelled = true;
            let _ = event.set(ev);
            return;
        };
        let acc = access_of(&player, &claim).await;
        if !(acc.member() || claim.flag_bool("interact")) {
            util::deny_player(&player, &claim);
            ev.cancelled = true;
            let _ = event.set(ev);
        }
    }
}

pub struct HangingBreakHandler;

impl EventHandler<HangingBreakEvent> for HangingBreakHandler {
    async fn handle(&self, _server: Server, event: EventRef<'_, HangingBreakEvent>) {
        let Ok(mut ev) = event.get() else {
            return;
        };
        if ev.cancelled {
            return;
        }
        let world_id = ev.target_world.get_id();
        let Some(hanging) = ev.target_world.get_entity_by_id(ev.entity_id) else {
            return;
        };
        let pos = util::block_pos_from(hanging.get_position());
        if claim_at(&world_id, pos).is_some() {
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
    reg!(CreatureSpawnEvent, CreatureSpawnHandler);
    reg!(PlayerBedEnterEvent, PlayerBedEnterHandler);
    reg!(PlayerDropItemEvent, PlayerDropItemHandler);
    reg!(EntityPickupItemEvent, EntityPickupItemHandler);
    reg!(EntityRegainHealthEvent, EntityRegainHealthHandler);
    reg!(PlayerInteractEntityEvent, PlayerInteractEntityHandler);
    reg!(HangingBreakByEntityEvent, HangingBreakByEntityHandler);
    reg!(HangingBreakEvent, HangingBreakHandler);
}
