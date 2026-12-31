use pumpkin_plugin_api::events::*;
use pumpkin_plugin_api::host::common::{BlockPos, Hand};
use pumpkin_plugin_api::host::event::InteractAction;
use pumpkin_plugin_api::player::Player;
use pumpkin_plugin_api::{Context, EventHandler, EventPriority, EventRef, Server};

use crate::model::{Claim, Role};
use crate::state;
use crate::util::{self, ctx_of};

// ---------------------------------------------------------------------------
// Helpers compartidos
// ---------------------------------------------------------------------------

pub struct Access {
    pub admin: bool,
    pub role: Role,
}

impl Access {
    pub fn member(&self) -> bool {
        self.admin || self.role.is_member()
    }

    pub fn manager(&self) -> bool {
        self.admin || self.role.is_manager()
    }
}

pub fn claim_at(world_id: &str, pos: BlockPos) -> Option<Claim> {
    let st = state::state();
    st.storage.find_at_pos(world_id, pos).cloned()
}

pub async fn access_of(player: &Player, claim: &Claim) -> Access {
    let c = ctx_of(player);
    let role = claim.role_of(&c.uuid, &c.name);
    if role.is_member() {
        return Access { admin: false, role };
    }
    let admin = util::is_admin_player(player).await;
    Access { admin, role }
}

pub fn deny_raw(claim: &Claim, specific_flag: &str) -> String {
    let raw = claim
        .message_flag(specific_flag)
        .or_else(|| claim.message_flag("deny-message"))
        .unwrap_or_else(util::config_deny_message);
    util::expand(claim, &raw)
}

pub enum Transition {
    Allow(Vec<String>),
    Deny(String),
}

pub async fn evaluate_enter(player: &Player, claim: &Claim) -> Transition {
    let a = access_of(player, claim).await;
    if a.member() {
        return Transition::Allow(Vec::new());
    }
    if !claim.flag_bool("entry") {
        return Transition::Deny(deny_raw(claim, "entry-deny-message"));
    }
    let mut msgs = Vec::new();
    if claim.flag_bool("notify-enter") {
        if let Some(g) = claim.message_flag("greeting") {
            msgs.push(util::expand(claim, &g));
        }
    }
    Transition::Allow(msgs)
}

pub async fn evaluate_leave(player: &Player, claim: &Claim) -> Transition {
    let a = access_of(player, claim).await;
    if a.member() {
        return Transition::Allow(Vec::new());
    }
    if !claim.flag_bool("exit") {
        return Transition::Deny(deny_raw(claim, "exit-deny-message"));
    }
    let mut msgs = Vec::new();
    if claim.flag_bool("notify-leave") {
        if let Some(f) = claim.message_flag("farewell") {
            msgs.push(util::expand(claim, &f));
        }
    }
    Transition::Allow(msgs)
}

// ---------------------------------------------------------------------------
// Bloques: romper / colocar / interactuar
// ---------------------------------------------------------------------------

pub struct BlockBreakHandler;

impl EventHandler<BlockBreakEvent> for BlockBreakHandler {
    async fn handle(&self, _server: Server, event: EventRef<'_, BlockBreakEvent>) {
        let Ok(mut ev) = event.get() else {
            return;
        };
        if ev.cancelled {
            return;
        }
        let world_id = ev.target_world.get_id();
        let pos = ev.block_pos;
        let Some(claim) = claim_at(&world_id, pos) else {
            return;
        };
        let is_prot = claim.is_protection_block_pos(pos);
        let Some(player) = ev.player.as_ref() else {
            // Rotura sin jugador (comandos/plugins): protegemos el claim.
            ev.cancelled = true;
            let _ = event.set(ev);
            return;
        };
        let acc = access_of(player, &claim).await;
        if is_prot {
            if acc.manager() {
                // Dueño/co-dueño/admin rompe el bloque de protección: se elimina el claim.
                let removed = {
                    let mut st = state::state();
                    let had = st.storage.remove(claim.id).is_some();
                    if had {
                        let _ = state::save_storage(&st);
                    }
                    had
                };
                if removed {
                    util::send(
                        player,
                        &format!(
                            "&aClaim #{} eliminado. El bloque de protección quedó liberado.",
                            claim.id
                        ),
                    );
                }
                return;
            }
            util::deny_player(player, &claim);
            ev.cancelled = true;
            let _ = event.set(ev);
            return;
        }
        let allowed =
            acc.member() || claim.flag_bool("build") || claim.flag_bool("block-break");
        if !allowed {
            util::deny_player(player, &claim);
            ev.cancelled = true;
            let _ = event.set(ev);
        }
    }
}

pub struct BlockPlaceHandler;

impl EventHandler<BlockPlaceEvent> for BlockPlaceHandler {
    async fn handle(&self, _server: Server, event: EventRef<'_, BlockPlaceEvent>) {
        let Ok(mut ev) = event.get() else {
            return;
        };
        if ev.cancelled {
            return;
        }
        let world_id = ev.player.get_world().get_id();
        let pos = ev.block_pos;
        let Some(claim) = claim_at(&world_id, pos) else {
            return;
        };
        let acc = access_of(&ev.player, &claim).await;
        let allowed =
            acc.member() || claim.flag_bool("build") || claim.flag_bool("block-place");
        if !allowed {
            util::deny_player(&ev.player, &claim);
            ev.cancelled = true;
            let _ = event.set(ev);
        }
    }
}

pub struct PlayerInteractHandler;

impl EventHandler<PlayerInteractEvent> for PlayerInteractHandler {
    async fn handle(&self, _server: Server, event: EventRef<'_, PlayerInteractEvent>) {
        let Ok(mut ev) = event.get() else {
            return;
        };
        if ev.cancelled {
            return;
        }
        // Solo mano principal para no duplicar mensajes.
        if !matches!(ev.hand, Hand::Right) {
            return;
        }
        let Some(pos) = ev.clicked_pos else {
            return;
        };
        let world_id = ev.player.get_world().get_id();
        let Some(claim) = claim_at(&world_id, pos) else {
            return;
        };
        let is_prot = claim.is_protection_block_pos(pos);
        let acc = access_of(&ev.player, &claim).await;

        match ev.action {
            InteractAction::RightClickBlock => {
                if is_prot {
                    util::send_claim_info_player(&ev.player, &claim);
                    if !acc.member() && !claim.flag_bool("use") {
                        ev.cancelled = true;
                        let _ = event.set(ev);
                    }
                    return;
                }
                if !acc.member() {
                    let block_name = if ev.block.is_empty() {
                        ev.player.get_world().get_block_state(pos).block_name
                    } else {
                        ev.block.clone()
                    };
                    let needed_flag = if util::is_container_block(&block_name) {
                        "chest-access"
                    } else {
                        "use"
                    };
                    if !claim.flag_bool(needed_flag) {
                        util::deny_player(&ev.player, &claim);
                        ev.cancelled = true;
                        let _ = event.set(ev);
                    }
                }
            }
            InteractAction::LeftClickBlock => {
                if is_prot && !acc.member() {
                    util::deny_player(&ev.player, &claim);
                    ev.cancelled = true;
                    let _ = event.set(ev);
                } else if !is_prot
                    && !acc.member()
                    && !(claim.flag_bool("build") || claim.flag_bool("block-break"))
                {
                    // Evita la animación de minado de no-miembros (el BlockBreakEvent igual cancela).
                    ev.cancelled = true;
                    let _ = event.set(ev);
                }
            }
            _ => {}
        }
    }
}

pub struct InventoryOpenHandler;

impl EventHandler<InventoryOpenEvent> for InventoryOpenHandler {
    async fn handle(&self, _server: Server, event: EventRef<'_, InventoryOpenEvent>) {
        let Ok(mut ev) = event.get() else {
            return;
        };
        if ev.cancelled {
            return;
        }
        let Some(pos) = ev.block_pos else {
            return;
        };
        let world_id = ev.target_world.get_id();
        let Some(claim) = claim_at(&world_id, pos) else {
            return;
        };
        let acc = access_of(&ev.player, &claim).await;
        if !(acc.member() || claim.flag_bool("chest-access")) {
            util::deny_player(&ev.player, &claim);
            ev.cancelled = true;
            let _ = event.set(ev);
        }
    }
}

// ---------------------------------------------------------------------------
// Movimiento: entry / exit / greeting / farewell
// ---------------------------------------------------------------------------

pub struct PlayerMoveHandler;

impl EventHandler<PlayerMoveEvent> for PlayerMoveHandler {
    async fn handle(&self, _server: Server, event: EventRef<'_, PlayerMoveEvent>) {
        let Ok(mut ev) = event.get() else {
            return;
        };
        if ev.cancelled {
            return;
        }
        let world_id = ev.player.get_world().get_id();
        let from = util::block_pos_from(ev.from_position);
        let to = util::block_pos_from(ev.to_position);
        let (from_claim, to_claim) = {
            let st = state::state();
            (
                st.storage.find_at_pos(&world_id, from).cloned(),
                st.storage.find_at_pos(&world_id, to).cloned(),
            )
        };
        let from_id = from_claim.as_ref().map(|c| c.id);
        let to_id = to_claim.as_ref().map(|c| c.id);
        if from_id == to_id {
            return;
        }
        let mut messages: Vec<String> = Vec::new();
        let mut cancel = false;
        if let Some(fc) = from_claim.as_ref() {
            match evaluate_leave(&ev.player, fc).await {
                Transition::Deny(m) => {
                    cancel = true;
                    messages.push(m);
                }
                Transition::Allow(ms) => messages.extend(ms),
            }
        }
        if !cancel {
            if let Some(tc) = to_claim.as_ref() {
                match evaluate_enter(&ev.player, tc).await {
                    Transition::Deny(m) => {
                        cancel = true;
                        messages.push(m);
                    }
                    Transition::Allow(ms) => messages.extend(ms),
                }
            }
        }
        for m in &messages {
            util::send(&ev.player, m);
        }
        if cancel {
            ev.cancelled = true;
            let _ = event.set(ev);
        }
    }
}

pub struct PlayerTeleportHandler;

impl EventHandler<PlayerTeleportEvent> for PlayerTeleportHandler {
    async fn handle(&self, _server: Server, event: EventRef<'_, PlayerTeleportEvent>) {
        let Ok(mut ev) = event.get() else {
            return;
        };
        if ev.cancelled {
            return;
        }
        let world_id = ev.player.get_world().get_id();
        let from = util::block_pos_from(ev.from_position);
        let to = util::block_pos_from(ev.to_position);
        let (from_claim, to_claim) = {
            let st = state::state();
            (
                st.storage.find_at_pos(&world_id, from).cloned(),
                st.storage.find_at_pos(&world_id, to).cloned(),
            )
        };
        let from_id = from_claim.as_ref().map(|c| c.id);
        let to_id = to_claim.as_ref().map(|c| c.id);
        if from_id == to_id {
            return;
        }
        let mut messages: Vec<String> = Vec::new();
        let mut cancel = false;
        if let Some(fc) = from_claim.as_ref() {
            if let Transition::Deny(m) = evaluate_leave(&ev.player, fc).await {
                cancel = true;
                messages.push(m);
            }
        }
        if !cancel {
            if let Some(tc) = to_claim.as_ref() {
                match evaluate_enter(&ev.player, tc).await {
                    Transition::Deny(m) => {
                        cancel = true;
                        messages.push(m);
                    }
                    Transition::Allow(ms) => messages.extend(ms),
                }
            }
        }
        for m in &messages {
            util::send(&ev.player, m);
        }
        if cancel {
            ev.cancelled = true;
            let _ = event.set(ev);
        }
    }
}

pub struct PlayerChangeWorldHandler;

impl EventHandler<PlayerChangeWorldEvent> for PlayerChangeWorldHandler {
    async fn handle(&self, _server: Server, event: EventRef<'_, PlayerChangeWorldEvent>) {
        let Ok(mut ev) = event.get() else {
            return;
        };
        if ev.cancelled {
            return;
        }
        let new_world_id = ev.new_world.get_id();
        let to = util::block_pos_from(ev.position);
        let Some(claim) = claim_at(&new_world_id, to) else {
            return;
        };
        match evaluate_enter(&ev.player, &claim).await {
            Transition::Deny(m) => {
                util::send(&ev.player, &m);
                ev.cancelled = true;
                let _ = event.set(ev);
            }
            Transition::Allow(ms) => {
                for m in &ms {
                    util::send(&ev.player, m);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Registro
// ---------------------------------------------------------------------------

pub fn register(context: &Context) {
    macro_rules! reg {
        ($ty:ty, $handler:expr) => {
            context.register_event_handler::<$ty, _>($handler, EventPriority::High, true);
        };
    }
    reg!(BlockBreakEvent, BlockBreakHandler);
    reg!(BlockPlaceEvent, BlockPlaceHandler);
    reg!(PlayerInteractEvent, PlayerInteractHandler);
    reg!(InventoryOpenEvent, InventoryOpenHandler);
    reg!(PlayerMoveEvent, PlayerMoveHandler);
    reg!(PlayerTeleportEvent, PlayerTeleportHandler);
    reg!(PlayerChangeWorldEvent, PlayerChangeWorldHandler);

    crate::events_protect::register(context);
}
