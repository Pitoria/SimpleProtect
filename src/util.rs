use std::time::{SystemTime, UNIX_EPOCH};

use pumpkin_plugin_api::command::{Arg, CommandSender, ConsumedArgs};
use pumpkin_plugin_api::host::common::BlockPos;
use pumpkin_plugin_api::player::Player;
use pumpkin_plugin_api::server::Server;
use pumpkin_plugin_api::TextComponent;

use crate::model::{Claim, PlayerRef, FLAGS};
use crate::state;

pub const PREFIX: &str = "&8[&b&lPS&8] &r";
pub const PERM_COMMAND: &str = "protectstones.command";
pub const PERM_CLAIM: &str = "protectstones.claim";
pub const PERM_ADMIN: &str = "protectstones.admin";

pub fn colored(text: &str) -> TextComponent {
    TextComponent::from_legacy_string(&text.replace('&', "§"))
}

pub fn send(player: &Player, text: &str) {
    player.send_system_message(colored(&format!("{PREFIX}{text}")), false);
}

pub fn sender_ok(sender: &CommandSender, text: &str) {
    sender.send_message(colored(&format!("{PREFIX}{text}")));
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn block_pos_from(pos: (f64, f64, f64)) -> BlockPos {
    BlockPos {
        x: pos.0.floor() as i32,
        y: pos.1.floor() as i32,
        z: pos.2.floor() as i32,
    }
}

pub struct PlayerCtx {
    pub uuid: String,
    pub name: String,
}

pub fn ctx_of(player: &Player) -> PlayerCtx {
    PlayerCtx {
        uuid: player.get_id().to_string(),
        name: player.get_name(),
    }
}

pub fn config_deny_message() -> String {
    state::state().config.deny_message.clone()
}

/// Admin = bypass activado con /ps bypass, nivel de permiso >= 3 (admin/owner) o permiso protectstones.admin.
pub async fn is_admin_player(player: &Player) -> bool {
    let uuid = player.get_id().to_string();
    let bypassed = {
        let st = state::state();
        st.bypass.iter().any(|u| u.eq_ignore_ascii_case(&uuid))
    };
    if bypassed {
        return true;
    }
    if (player.get_permission_level() as u8) >= 3 {
        return true;
    }
    player.has_permission(PERM_ADMIN.to_string()).await
}

pub async fn sender_is_admin(sender: &CommandSender) -> bool {
    if (sender.permission_level() as u8) >= 3 {
        return true;
    }
    sender.has_permission(PERM_ADMIN.to_string()).await
}

pub fn arg_string(args: &ConsumedArgs, key: &str) -> Option<String> {
    match args.get_value(key) {
        Arg::Simple(s) => Some(s),
        Arg::Msg(s) => Some(s),
        Arg::Item(s) => Some(s),
        Arg::ResourceLocation(s) => Some(s),
        Arg::Block(s) => Some(s),
        _ => None,
    }
}

pub fn resolve_player_ref(server: &Server, name: &str) -> PlayerRef {
    if let Some(p) = server.get_player_by_name(name) {
        PlayerRef::new(p.get_id().to_string(), p.get_name())
    } else {
        PlayerRef::new(String::new(), name.to_string())
    }
}

pub fn names_list(list: &[PlayerRef]) -> String {
    if list.is_empty() {
        "-".to_string()
    } else {
        list.iter()
            .map(|p| p.name.clone())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

pub fn expand(claim: &Claim, text: &str) -> String {
    text.replace("{owner}", &claim.owner.name)
        .replace("{coowners}", &names_list(&claim.owners))
        .replace("{members}", &names_list(&claim.members))
        .replace("{id}", &claim.id.to_string())
        .replace("{x}", &claim.x.to_string())
        .replace("{y}", &claim.y.to_string())
        .replace("{z}", &claim.z.to_string())
        .replace("{radius}", &claim.radius.to_string())
        .replace("{size}", &claim.side().to_string())
        .replace("{world}", &claim.world)
        .replace("{block}", &claim.block)
}

pub fn deny_message_for(claim: &Claim) -> String {
    match claim.message_flag("deny-message") {
        Some(raw) => expand(claim, &raw),
        None => expand(claim, &config_deny_message()),
    }
}

pub fn deny_player(player: &Player, claim: &Claim) {
    send(player, &deny_message_for(claim));
}

pub fn claim_info_lines(claim: &Claim) -> Vec<String> {
    let mut lines = Vec::new();
    lines.push("&8&m--------------------------------".to_string());
    lines.push(format!(
        "&b&lClaim #{} &7- &f{}",
        claim.id, claim.block
    ));
    lines.push(format!("&7Dueño: &f{}", claim.owner.name));
    lines.push(format!("&7Co-dueños: &f{}", names_list(&claim.owners)));
    lines.push(format!("&7Miembros: &f{}", names_list(&claim.members)));
    lines.push(format!(
        "&7Bloque de protección: &f{}, {}, {} &7({}) &7- radio &f{} &7({}x{})",
        claim.x,
        claim.y,
        claim.z,
        claim.world,
        claim.radius,
        claim.side(),
        claim.side()
    ));
    if claim.flags.is_empty() {
        lines.push("&7Flags: &f(todas por defecto)".to_string());
    } else {
        let mut parts = Vec::new();
        for def in FLAGS {
            if claim.flags.contains_key(def.name) {
                parts.push(format!("{}={}", def.name, claim.flag_display(def.name)));
            }
        }
        lines.push(format!("&7Flags: &f{}", parts.join("&7, &f")));
    }
    lines.push("&8&m--------------------------------".to_string());
    lines
}

pub fn send_claim_info_player(player: &Player, claim: &Claim) {
    for line in claim_info_lines(claim) {
        send(player, &line);
    }
}

pub fn is_container_block(block_name: &str) -> bool {
    let name = block_name.strip_prefix("minecraft:").unwrap_or(block_name);
    name.contains("chest")
        || name.contains("shulker_box")
        || matches!(
            name,
            "barrel"
                | "hopper"
                | "furnace"
                | "blast_furnace"
                | "smoker"
                | "dispenser"
                | "dropper"
                | "crafter"
                | "brewing_stand"
                | "chiseled_bookshelf"
                | "decorated_pot"
        )
}
