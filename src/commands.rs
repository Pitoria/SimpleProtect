use std::collections::BTreeMap;

use pumpkin_plugin_api::command::{
    ArgumentType, Command, CommandError, CommandNode, CommandSender, ConsumedArgs, StringType,
};
use pumpkin_plugin_api::commands::CommandHandler;
use pumpkin_plugin_api::permission::{Permission, PermissionDefault, PermissionLevel};
use pumpkin_plugin_api::player::Player;
use pumpkin_plugin_api::{Context, Server};

use crate::cost::{self, CostError};
use crate::model::*;
use crate::state;
use crate::util;

fn fail(msg: &str) -> CommandError {
    CommandError::CommandFailed(util::colored(msg))
}

pub struct RootHandler;

impl CommandHandler for RootHandler {
    async fn handle(
        &self,
        sender: CommandSender,
        _server: Server,
        _args: ConsumedArgs,
    ) -> Result<i32, CommandError> {
        send_help(&sender);
        Ok(1)
    }
}

pub struct SubHandler(pub &'static str);

impl CommandHandler for SubHandler {
    async fn handle(
        &self,
        sender: CommandSender,
        server: Server,
        args: ConsumedArgs,
    ) -> Result<i32, CommandError> {
        match self.0 {
            "help" => {
                send_help(&sender);
                Ok(1)
            }
            "claim" => cmd_claim(&sender).await,
            "info" => cmd_info(&sender, None),
            "info_id" => cmd_info(&sender, util::arg_string(&args, "id")),
            "list" => cmd_list(&sender, None).await,
            "list_player" => cmd_list(&sender, util::arg_string(&args, "player")).await,
            "add" => cmd_add_member(&sender, &server, &args).await,
            "remove" => cmd_remove_member(&sender, &server, &args).await,
            "addowner" => cmd_add_owner(&sender, &server, &args).await,
            "removeowner" => cmd_remove_owner(&sender, &server, &args).await,
            "flags" => cmd_flags(&sender).await,
            "flag_show" => cmd_flag(&sender, &args, None).await,
            "flag_set" => cmd_flag(&sender, &args, util::arg_string(&args, "value")).await,
            "unclaim" => cmd_unclaim(&sender).await,
            "reload" => cmd_reload(&sender).await,
            "bypass" => cmd_bypass(&sender).await,
            _ => Err(fail("Subcomando desconocido. Usá /ps help.")),
        }
    }
}

fn send_help(sender: &CommandSender) {
    let lines = [
        "&b&lSimpleProtect &7- Comandos",
        "&f/ps claim &7- Reclamá como bloque de protección el bloque sólido que estás mirando",
        "&f/ps info [id] &7- Ver info del claim donde estás o mirando",
        "&f/ps list [jugador] &7- Listar tus claims",
        "&f/ps add <jugador> &7- Agregar miembro (construir/interactuar)",
        "&f/ps remove <jugador> &7- Quitar miembro",
        "&f/ps addowner <jugador> &7- Agregar co-dueño (gestiona claim/miembros/flags)",
        "&f/ps removeowner <jugador> &7- Quitar co-dueño",
        "&f/ps flags &7- Ver todas las flags del claim con su valor",
        "&f/ps flag <flag> [valor|reset] &7- Consultar o cambiar una flag",
        "&f/ps unclaim &7- Eliminar el claim (el bloque de protección queda como bloque normal)",
        "&f/ps reload &7- (admin) Recargar config.json",
        "&f/ps bypass &7- (admin) Activar/desactivar bypass de protecciones",
    ];
    for line in lines {
        util::sender_ok(sender, line);
    }
}

/// Busca el claim que el jugador quiere gestionar: primero el bloque de protección que está mirando,
/// después el claim donde está parado. Requiere ser dueño, co-dueño o admin.
async fn manager_claim(sender: &CommandSender, player: &Player) -> Result<Claim, CommandError> {
    let world_id = player.get_world().get_id();
    let pos = player.get_position();
    let bpos = util::block_pos_from(pos);
    let mut candidates: Vec<Claim> = Vec::new();
    {
        let st = state::state();
        if let Some(target) = player.get_target_block(st.config.claim_distance) {
            let tpos = util::block_pos_from(target);
            if let Some(c) = st.storage.find_by_block(&world_id, tpos) {
                candidates.push(c.clone());
            }
        }
        if let Some(c) = st.storage.find_at(&world_id, bpos.x, bpos.z) {
            if !candidates.iter().any(|x| x.id == c.id) {
                candidates.push(c.clone());
            }
        }
    }
    let admin = util::sender_is_admin(sender).await;
    let ctx = util::ctx_of(player);
    for c in &candidates {
        if admin || c.role_of(&ctx.uuid, &ctx.name).is_manager() {
            return Ok(c.clone());
        }
    }
    Err(fail(
        "Mirá el bloque de protección o pará dentro de un claim tuyo (dueño/co-dueño).",
    ))
}

async fn cmd_claim(sender: &CommandSender) -> Result<i32, CommandError> {
    let Some(player) = sender.as_player() else {
        return Err(fail("Este comando solo lo pueden usar jugadores."));
    };
    if !sender.has_permission(util::PERM_CLAIM.to_string()).await {
        return Err(fail("No tenés permiso para crear claims."));
    }
    let world = player.get_world();
    let world_id = world.get_id();
    let (radius, max_claims, require_full_cube, distance, claim_cost) = {
        let st = state::state();
        (
            st.config.radius,
            st.config.max_claims_per_player,
            st.config.require_full_cube,
            st.config.claim_distance,
            st.config.claim_cost.clone(),
        )
    };
    let Some(target) = player.get_target_block(distance) else {
        return Err(fail(&format!(
            "Mirá un bloque sólido a menos de {distance} bloques para usarlo como bloque de protección."
        )));
    };
    let bpos = util::block_pos_from(target);
    let block_state = world.get_block_state(bpos);
    if block_state.is_air || block_state.is_liquid || !block_state.is_solid {
        return Err(fail(
            "El bloque que mirás no es un bloque sólido. Mirá un bloque sólido (piedra, madera, etc.).",
        ));
    }
    if require_full_cube && !block_state.is_full_cube {
        return Err(fail(
            "El bloque que mirás no es un cubo completo. Mirá un bloque sólido completo o desactivá require_full_cube en config.json.",
        ));
    }
    let ctx = util::ctx_of(&player);
    let block_name = block_state.block_name.clone();

    // Validar solapamiento y límite antes de cobrar (así no se cobra si el lugar no sirve).
    {
        let st = state::state();
        if let Some(existing) = st
            .storage
            .claims
            .iter()
            .find(|c| c.overlaps(&world_id, bpos.x, bpos.z, radius))
        {
            return Err(fail(&format!(
                "Ese lugar está dentro o se solapa con el claim #{} de {}.",
                existing.id, existing.owner.name
            )));
        }
        if max_claims > 0 && st.storage.owned_count(&ctx.uuid, &ctx.name) >= max_claims {
            return Err(fail(&format!(
                "Llegaste al máximo de {max_claims} claims por jugador."
            )));
        }
    }

    let paid = match cost::charge(&player, &claim_cost, "Crear claim SimpleProtect").await {
        Ok(paid) => paid,
        Err(e) => {
            if let CostError::Internal(msg) = &e {
                tracing::warn!("Error al cobrar /ps claim: {msg}");
            }
            return Err(fail(e.message()));
        }
    };

    let mut st = state::state();
    // Revalidar por si otro claim se creó mientras se hacía el cobro.
    if let Some(existing) = st
        .storage
        .claims
        .iter()
        .find(|c| c.overlaps(&world_id, bpos.x, bpos.z, radius))
    {
        let msg = format!(
            "Ese lugar está dentro o se solapa con el claim #{} de {}.",
            existing.id, existing.owner.name
        );
        drop(st);
        cost::refund(&player, &paid, "Devolución claim SimpleProtect fallido").await;
        return Err(fail(&msg));
    }
    if max_claims > 0 && st.storage.owned_count(&ctx.uuid, &ctx.name) >= max_claims {
        let msg = format!("Llegaste al máximo de {max_claims} claims por jugador.");
        drop(st);
        cost::refund(&player, &paid, "Devolución claim SimpleProtect fallido").await;
        return Err(fail(&msg));
    }
    let prev_next_id = st.storage.next_id;
    let id = if st.storage.next_id == 0 {
        1
    } else {
        st.storage.next_id
    };
    st.storage.next_id = id + 1;
    let claim = Claim {
        id,
        world: world_id.clone(),
        x: bpos.x,
        y: bpos.y,
        z: bpos.z,
        block: block_name,
        owner: PlayerRef::new(ctx.uuid, ctx.name),
        owners: Vec::new(),
        members: Vec::new(),
        radius,
        flags: BTreeMap::new(),
        created_at: util::now_secs(),
    };
    let side = claim.side();
    let coords = (claim.x, claim.y, claim.z);
    st.storage.claims.push(claim);
    if let Err(e) = state::save_storage(&st) {
        st.storage.claims.pop();
        st.storage.next_id = prev_next_id;
        drop(st);
        cost::refund(&player, &paid, "Devolución claim SimpleProtect fallido").await;
        return Err(fail(&format!("No se pudo guardar el claim: {e}")));
    }
    drop(st);
    util::sender_ok(
        sender,
        &format!(
            "&aClaim #{id} creado. Bloque de protección en &f{}, {}, {} &7({}) &a- área {}x{} (radio {radius}).",
            coords.0, coords.1, coords.2, world_id, side, side
        ),
    );
    if let Some(desc) = paid.description() {
        util::sender_ok(sender, &format!("&7Costo pagado: &f{desc}"));
    }
    util::sender_ok(
        sender,
        "&7Usá &f/ps help &7para ver cómo agregar miembros, co-dueños y flags.",
    );
    Ok(1)
}

fn cmd_info(sender: &CommandSender, id_arg: Option<String>) -> Result<i32, CommandError> {
    if let Some(raw_id) = id_arg {
        let Ok(id) = raw_id.trim().parse::<u64>() else {
            return Err(fail("ID de claim inválido."));
        };
        let st = state::state();
        let Some(claim) = st.storage.find_by_id(id).cloned() else {
            return Err(fail(&format!("No existe el claim #{id}.")));
        };
        drop(st);
        for line in util::claim_info_lines(&claim) {
            util::sender_ok(sender, &line);
        }
        return Ok(1);
    }
    let Some(player) = sender.as_player() else {
        return Err(fail("Desde consola usá /ps info <id>."));
    };
    let world_id = player.get_world().get_id();
    let pos = util::block_pos_from(player.get_position());
    let claim = {
        let st = state::state();
        let mut found = None;
        if let Some(target) = player.get_target_block(st.config.claim_distance) {
            let tpos = util::block_pos_from(target);
            found = st.storage.find_by_block(&world_id, tpos).cloned();
        }
        if found.is_none() {
            found = st.storage.find_at(&world_id, pos.x, pos.z).cloned();
        }
        found
    };
    let Some(claim) = claim else {
        return Err(fail(
            "No estás dentro de un claim ni mirando un bloque de protección.",
        ));
    };
    util::send_claim_info_player(&player, &claim);
    Ok(1)
}

async fn cmd_list(sender: &CommandSender, target_arg: Option<String>) -> Result<i32, CommandError> {
    let sender_player = sender.as_player();
    // Permisos antes de tomar el lock (puede haber await).
    if let Some(name) = target_arg.as_ref() {
        let admin = if let Some(p) = sender_player.as_ref() {
            let own = p.get_name().eq_ignore_ascii_case(name);
            own || util::is_admin_player(p).await
        } else {
            true
        };
        if !admin {
            return Err(fail("Solo un admin puede listar los claims de otro jugador."));
        }
    }
    let claims: Vec<Claim> = {
        let st = state::state();
        match target_arg {
            None => {
                let Some(p) = sender_player.as_ref() else {
                    return Err(fail("Desde consola usá /ps list <jugador>."));
                };
                let c = util::ctx_of(p);
                st.storage
                    .claims
                    .iter()
                    .filter(|cl| {
                        cl.owner.matches(&c.uuid, &c.name)
                            || cl.owners.iter().any(|o| o.matches(&c.uuid, &c.name))
                    })
                    .cloned()
                    .collect()
            }
            Some(name) => st
                .storage
                .claims
                .iter()
                .filter(|cl| {
                    cl.owner.name.eq_ignore_ascii_case(&name)
                        || cl.owners.iter().any(|o| o.name.eq_ignore_ascii_case(&name))
                        || cl.members.iter().any(|m| m.name.eq_ignore_ascii_case(&name))
                })
                .cloned()
                .collect(),
        }
    };
    if claims.is_empty() {
        util::sender_ok(sender, "&7No hay claims para mostrar.");
        return Ok(1);
    }
    util::sender_ok(
        sender,
        &format!("&bClaims ({}):", claims.len()),
    );
    for cl in claims {
        util::sender_ok(
            sender,
            &format!(
                "&b#{} &7- &f{} &7en &f{}, {}, {} &7({}) &7radio {} &7- dueño &f{} &7- co-dueños {} &7- miembros {}",
                cl.id,
                cl.block,
                cl.x,
                cl.y,
                cl.z,
                cl.world,
                cl.radius,
                cl.owner.name,
                cl.owners.len(),
                cl.members.len()
            ),
        );
    }
    Ok(1)
}

fn require_player(sender: &CommandSender) -> Result<Player, CommandError> {
    sender
        .as_player()
        .ok_or_else(|| fail("Este comando solo lo pueden usar jugadores."))
}

async fn cmd_add_member(
    sender: &CommandSender,
    server: &Server,
    args: &ConsumedArgs,
) -> Result<i32, CommandError> {
    let player = require_player(sender)?;
    let Some(name) = util::arg_string(args, "player") else {
        return Err(fail("Falta el nombre del jugador."));
    };
    let claim = manager_claim(sender, &player).await?;
    let ctx = util::ctx_of(&player);
    let target = util::resolve_player_ref(server, &name);
    if target.matches(&ctx.uuid, &ctx.name) {
        return Err(fail("No podés agregarte a vos mismo."));
    }
    let mut st = state::state();
    let msg = {
        let Some(c) = st.storage.claims.iter_mut().find(|c| c.id == claim.id) else {
            return Err(fail("El claim ya no existe."));
        };
        match c.role_of(&target.uuid, &target.name) {
            Role::Owner | Role::CoOwner => {
                return Err(fail(&format!(
                    "{} ya es dueño/co-dueño del claim #{}.",
                    target.name, c.id
                )));
            }
            Role::Member => {
                return Err(fail(&format!(
                    "{} ya es miembro del claim #{}.",
                    target.name, c.id
                )));
            }
            Role::Visitor => {
                c.members.push(target.clone());
                format!(
                    "&a{} agregado como miembro del claim #{} (puede construir e interactuar).",
                    target.name, c.id
                )
            }
        }
    };
    if let Err(e) = state::save_storage(&st) {
        return Err(fail(&format!("No se pudo guardar: {e}")));
    }
    drop(st);
    util::sender_ok(sender, &msg);
    Ok(1)
}

async fn cmd_remove_member(
    sender: &CommandSender,
    server: &Server,
    args: &ConsumedArgs,
) -> Result<i32, CommandError> {
    let player = require_player(sender)?;
    let Some(name) = util::arg_string(args, "player") else {
        return Err(fail("Falta el nombre del jugador."));
    };
    let claim = manager_claim(sender, &player).await?;
    let target = util::resolve_player_ref(server, &name);
    let mut st = state::state();
    let Some(c) = st.storage.claims.iter_mut().find(|c| c.id == claim.id) else {
        return Err(fail("El claim ya no existe."));
    };
    let before = c.members.len();
    c.members
        .retain(|m| !m.matches(&target.uuid, &target.name));
    if c.members.len() == before {
        let role = c.role_of(&target.uuid, &target.name);
        return Err(fail(&match role {
            Role::Owner | Role::CoOwner => format!(
                "{} es dueño/co-dueño del claim #{}; usá /ps removeowner.",
                target.name, c.id
            ),
            _ => format!("{} no es miembro del claim #{}.", target.name, c.id),
        }));
    }
    let cid = c.id;
    if let Err(e) = state::save_storage(&st) {
        return Err(fail(&format!("No se pudo guardar: {e}")));
    }
    drop(st);
    util::sender_ok(
        sender,
        &format!("&a{} quitado de los miembros del claim #{cid}.", target.name),
    );
    Ok(1)
}

async fn cmd_add_owner(
    sender: &CommandSender,
    server: &Server,
    args: &ConsumedArgs,
) -> Result<i32, CommandError> {
    let player = require_player(sender)?;
    let Some(name) = util::arg_string(args, "player") else {
        return Err(fail("Falta el nombre del jugador."));
    };
    let claim = manager_claim(sender, &player).await?;
    let admin = util::sender_is_admin(sender).await;
    let ctx = util::ctx_of(&player);
    let role = claim.role_of(&ctx.uuid, &ctx.name);
    if role != Role::Owner && !admin {
        return Err(fail("Solo el dueño original (o un admin) puede agregar co-dueños."));
    }
    let target = util::resolve_player_ref(server, &name);
    if target.matches(&ctx.uuid, &ctx.name) {
        return Err(fail("No podés agregarte a vos mismo."));
    }
    let mut st = state::state();
    let Some(c) = st.storage.claims.iter_mut().find(|c| c.id == claim.id) else {
        return Err(fail("El claim ya no existe."));
    };
    match c.role_of(&target.uuid, &target.name) {
        Role::Owner | Role::CoOwner => {
            return Err(fail(&format!(
                "{} ya es dueño/co-dueño del claim #{}.",
                target.name, c.id
            )));
        }
        Role::Member => {
            c.members
                .retain(|m| !m.matches(&target.uuid, &target.name));
        }
        Role::Visitor => {}
    }
    let cid = c.id;
    c.owners.push(target.clone());
    let msg = format!(
        "&a{} agregado como co-dueño del claim #{cid} (puede gestionar claim, miembros y flags).",
        target.name
    );
    if let Err(e) = state::save_storage(&st) {
        return Err(fail(&format!("No se pudo guardar: {e}")));
    }
    drop(st);
    util::sender_ok(sender, &msg);
    Ok(1)
}

async fn cmd_remove_owner(
    sender: &CommandSender,
    server: &Server,
    args: &ConsumedArgs,
) -> Result<i32, CommandError> {
    let player = require_player(sender)?;
    let Some(name) = util::arg_string(args, "player") else {
        return Err(fail("Falta el nombre del jugador."));
    };
    let claim = manager_claim(sender, &player).await?;
    let admin = util::sender_is_admin(sender).await;
    let ctx = util::ctx_of(&player);
    let role = claim.role_of(&ctx.uuid, &ctx.name);
    if role != Role::Owner && !admin {
        return Err(fail("Solo el dueño original (o un admin) puede quitar co-dueños."));
    }
    let target = util::resolve_player_ref(server, &name);
    let mut st = state::state();
    let Some(c) = st.storage.claims.iter_mut().find(|c| c.id == claim.id) else {
        return Err(fail("El claim ya no existe."));
    };
    let before = c.owners.len();
    c.owners
        .retain(|o| !o.matches(&target.uuid, &target.name));
    if c.owners.len() == before {
        return Err(fail(&format!(
            "{} no es co-dueño del claim #{}.",
            target.name, c.id
        )));
    }
    let cid = c.id;
    if let Err(e) = state::save_storage(&st) {
        return Err(fail(&format!("No se pudo guardar: {e}")));
    }
    drop(st);
    util::sender_ok(
        sender,
        &format!("&a{} ya no es co-dueño del claim #{cid}.", target.name),
    );
    Ok(1)
}

async fn cmd_flags(sender: &CommandSender) -> Result<i32, CommandError> {
    let player = require_player(sender)?;
    let claim = manager_claim(sender, &player).await?;
    util::sender_ok(
        sender,
        &format!(
            "&bFlags del claim #{} &7(&fnegrita&7 = valor actual, entre paréntesis el default)",
            claim.id
        ),
    );
    for def in FLAGS {
        util::sender_ok(
            sender,
            &format!(
                "&f{} &7= &b{} &8(default: {}) &7- {}",
                def.name,
                claim.flag_display(def.name),
                def.default_display(),
                def.description
            ),
        );
    }
    Ok(1)
}

async fn cmd_flag(
    sender: &CommandSender,
    args: &ConsumedArgs,
    value: Option<String>,
) -> Result<i32, CommandError> {
    let player = require_player(sender)?;
    let Some(flag_name) = util::arg_string(args, "flag") else {
        return Err(fail("Falta el nombre de la flag. Usá /ps flags."));
    };
    let Some(def) = flag_def(&flag_name) else {
        return Err(fail(&format!(
            "Flag desconocida: {flag_name}. Usá /ps flags para ver la lista."
        )));
    };
    let claim = manager_claim(sender, &player).await?;
    let Some(value) = value else {
        util::sender_ok(
            sender,
            &format!(
                "&f{} &7= &b{} &8(default: {}) &7- {}",
                def.name,
                claim.flag_display(def.name),
                def.default_display(),
                def.description
            ),
        );
        return Ok(1);
    };
    let value_trim = value.trim();
    let mut st = state::state();
    let Some(c) = st.storage.claims.iter_mut().find(|c| c.id == claim.id) else {
        return Err(fail("El claim ya no existe."));
    };
    let cid = c.id;
    let reset = value_trim.is_empty()
        || value_trim.eq_ignore_ascii_case("reset")
        || value_trim.eq_ignore_ascii_case("default")
        || value_trim.eq_ignore_ascii_case("none");
    let new_value: FlagValue = if reset {
        c.flags.remove(def.name);
        def.default_value()
    } else {
        match def.kind {
            FlagKind::Bool => match parse_bool(value_trim) {
                Some(b) => {
                    c.flags.insert(def.name.to_string(), FlagValue::Bool(b));
                    FlagValue::Bool(b)
                }
                None => {
                    return Err(fail(
                        "Valor inválido para una flag booleana. Usá allow/deny (o true/false), o reset.",
                    ));
                }
            },
            FlagKind::Str => {
                c.flags
                    .insert(def.name.to_string(), FlagValue::Str(value_trim.to_string()));
                FlagValue::Str(value_trim.to_string())
            }
        }
    };
    if let Err(e) = state::save_storage(&st) {
        return Err(fail(&format!("No se pudo guardar: {e}")));
    }
    drop(st);
    if reset {
        util::sender_ok(
            sender,
            &format!(
                "&aFlag &f{}&a del claim #{cid} restablecida al valor por defecto (&f{}&a).",
                def.name,
                def.default_display()
            ),
        );
    } else {
        util::sender_ok(
            sender,
            &format!(
                "&aFlag &f{}&a del claim #{cid} => &f{}",
                def.name,
                new_value.display()
            ),
        );
    }
    Ok(1)
}

async fn cmd_unclaim(sender: &CommandSender) -> Result<i32, CommandError> {
    let player = require_player(sender)?;
    let claim = manager_claim(sender, &player).await?;
    let mut st = state::state();
    let Some(removed) = st.storage.remove(claim.id) else {
        return Err(fail("El claim ya no existe."));
    };
    if let Err(e) = state::save_storage(&st) {
        return Err(fail(&format!("No se pudo guardar: {e}")));
    }
    drop(st);
    util::sender_ok(
        sender,
        &format!(
            "&aClaim #{} eliminado. El bloque de protección en {}, {}, {} quedó como bloque normal.",
            removed.id, removed.x, removed.y, removed.z
        ),
    );
    Ok(1)
}

async fn cmd_reload(sender: &CommandSender) -> Result<i32, CommandError> {
    if !util::sender_is_admin(sender).await {
        return Err(fail("Solo un admin puede recargar la configuración."));
    }
    let mut st = state::state();
    match state::reload_config(&mut st) {
        Ok(()) => {
            let radius = st.config.radius;
            let maxc = st.config.max_claims_per_player;
            drop(st);
            util::sender_ok(
                sender,
                &format!(
                    "&aConfig recargada. radio={radius}, max_claims_per_player={maxc} (los claims existentes mantienen su radio)."
                ),
            );
            Ok(1)
        }
        Err(e) => Err(fail(&format!("Error al recargar config: {e}"))),
    }
}

async fn cmd_bypass(sender: &CommandSender) -> Result<i32, CommandError> {
    if !util::sender_is_admin(sender).await {
        return Err(fail("Solo un admin puede usar el bypass."));
    }
    let player = require_player(sender)?;
    let uuid = player.get_id().to_string();
    let mut st = state::state();
    let enabled = if let Some(pos) = st.bypass.iter().position(|u| u.eq_ignore_ascii_case(&uuid)) {
        st.bypass.remove(pos);
        false
    } else {
        st.bypass.push(uuid);
        true
    };
    drop(st);
    if enabled {
        util::sender_ok(sender, "&aBypass de protecciones &fACTIVADO&a.");
    } else {
        util::sender_ok(sender, "&cBypass de protecciones &fDESACTIVADO&c.");
    }
    Ok(1)
}

pub async fn register(context: &Context) {
    let permissions = [
        Permission {
            node: util::PERM_COMMAND.to_string(),
            description: "Usar el comando /ps".to_string(),
            default: PermissionDefault::Allow,
            children: Vec::new(),
        },
        Permission {
            node: util::PERM_CLAIM.to_string(),
            description: "Crear claims con /ps claim".to_string(),
            default: PermissionDefault::Allow,
            children: Vec::new(),
        },
        Permission {
            node: util::PERM_ADMIN.to_string(),
            description: "Administrar SimpleProtect (bypass, reload, gestión total)".to_string(),
            default: PermissionDefault::Op(PermissionLevel::Four),
            children: Vec::new(),
        },
    ];
    for perm in &permissions {
        let _ = context.register_permission(perm);
    }

    let word = ArgumentType::String(StringType::SingleWord);
    let greedy = ArgumentType::String(StringType::Greedy);

    let info_node = CommandNode::literal("info")
        .execute(SubHandler("info"))
        .then(
            CommandNode::argument("id", &word).execute(SubHandler("info_id")),
        );

    let list_node = CommandNode::literal("list")
        .execute(SubHandler("list"))
        .then(
            CommandNode::argument("player", &word).execute(SubHandler("list_player")),
        );

    let add_node = CommandNode::literal("add").then(
        CommandNode::argument("player", &word).execute(SubHandler("add")),
    );
    let remove_node = CommandNode::literal("remove").then(
        CommandNode::argument("player", &word).execute(SubHandler("remove")),
    );
    let addowner_node = CommandNode::literal("addowner").then(
        CommandNode::argument("player", &word).execute(SubHandler("addowner")),
    );
    let removeowner_node = CommandNode::literal("removeowner").then(
        CommandNode::argument("player", &word).execute(SubHandler("removeowner")),
    );

    let flag_node = CommandNode::literal("flag").then(
        CommandNode::argument("flag", &word)
            .execute(SubHandler("flag_show"))
            .then(
                CommandNode::argument("value", &greedy).execute(SubHandler("flag_set")),
            ),
    );

    let command = Command::new(
        &[
            "ps".to_string(),
            "simpleprotect".to_string(),
            "pstones".to_string(),
        ],
        "Protección de terrenos con SimpleProtect",
    )
    .execute(RootHandler)
    .then(CommandNode::literal("help").execute(SubHandler("help")))
    .then(CommandNode::literal("claim").execute(SubHandler("claim")))
    .then(info_node)
    .then(list_node)
    .then(add_node)
    .then(remove_node)
    .then(addowner_node)
    .then(removeowner_node)
    .then(CommandNode::literal("flags").execute(SubHandler("flags")))
    .then(flag_node)
    .then(CommandNode::literal("unclaim").execute(SubHandler("unclaim")))
    .then(CommandNode::literal("delete").execute(SubHandler("unclaim")))
    .then(CommandNode::literal("reload").execute(SubHandler("reload")))
    .then(CommandNode::literal("bypass").execute(SubHandler("bypass")));

    context
        .register_command(command, util::PERM_COMMAND.to_string())
        .await;
}
