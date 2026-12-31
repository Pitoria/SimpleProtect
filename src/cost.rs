use pumpkin_plugin_api::host::ipc;
use pumpkin_plugin_api::player::Player;
use pumpkin_plugin_api::{ItemStack, ItemStackExt};

use crate::model::ClaimCost;

pub enum CostError {
    User(String),
    Internal(String),
}

impl CostError {
    pub fn message(&self) -> &str {
        match self {
            CostError::User(s) | CostError::Internal(s) => s,
        }
    }
}

/// Resultado de cobrar un claim. Permite devolver exactamente lo cobrado si falla el guardado.
pub enum PaidCost {
    Free,
    Money {
        minor: i64,
        fraction_digits: u32,
        prefix: String,
    },
    Item {
        item: String,
        amount: u32,
    },
}

impl PaidCost {
    pub fn description(&self) -> Option<String> {
        match self {
            PaidCost::Free => None,
            PaidCost::Money {
                minor,
                fraction_digits,
                prefix,
            } => Some(format_minor(*minor, *fraction_digits, prefix)),
            PaidCost::Item { item, amount } => Some(format!("{amount}x {}", display_item(item))),
        }
    }
}

pub async fn charge(player: &Player, cost: &ClaimCost, reason: &str) -> Result<PaidCost, CostError> {
    match cost {
        ClaimCost::Free => Ok(PaidCost::Free),
        ClaimCost::Money(amount) => charge_money(player, *amount, reason).await,
        ClaimCost::Item { item, amount } => charge_item(player, item, *amount).await,
    }
}

pub async fn refund(player: &Player, paid: &PaidCost, reason: &str) {
    match paid {
        PaidCost::Free => {}
        PaidCost::Money { minor, .. } => {
            let uuid = uuid_bytes(player);
            let req = request_deposit(&uuid, *minor, reason);
            if let Err(e) = pvault_call(req).await {
                tracing::warn!("No se pudo devolver el dinero del claim: {e}");
            }
        }
        PaidCost::Item { item, amount } => {
            give_item(player, item, *amount).await;
        }
    }
}

async fn charge_money(player: &Player, amount: i64, reason: &str) -> Result<PaidCost, CostError> {
    if amount <= 0 {
        return Ok(PaidCost::Free);
    }
    let currency = get_currency().await?;
    let factor = 10i64
        .checked_pow(currency.fraction_digits.min(18))
        .ok_or_else(|| CostError::Internal("La moneda de PVault tiene demasiados decimales.".into()))?;
    let minor = amount
        .checked_mul(factor)
        .ok_or_else(|| CostError::User("El costo del claim es demasiado grande.".into()))?;
    let uuid = uuid_bytes(player);
    let req = request_withdraw(&uuid, minor, reason);
    let resp = pvault_call(req).await.map_err(CostError::Internal)?;
    match parse_response(&resp).map_err(CostError::Internal)? {
        ResponseBody::Balance => Ok(PaidCost::Money {
            minor,
            fraction_digits: currency.fraction_digits,
            prefix: currency.prefix,
        }),
        ResponseBody::Error {
            code,
            message,
            balance,
        } => {
            if code == 7 {
                let have = format_minor(balance, currency.fraction_digits, &currency.prefix);
                let need = format_minor(minor, currency.fraction_digits, &currency.prefix);
                Err(CostError::User(format!(
                    "No te alcanza la plata para crear el claim: cuesta {need} y tenés {have}."
                )))
            } else {
                Err(CostError::Internal(pvault_error_text(code, &message)))
            }
        }
        _ => Err(CostError::Internal(
            "PVault devolvió una respuesta inesperada al cobrar.".into(),
        )),
    }
}

async fn charge_item(player: &Player, item: &str, amount: u32) -> Result<PaidCost, CostError> {
    let pinv = player.get_inventory();
    let inv = pinv.as_inventory();
    let have = inv.count_item(item);
    if have < amount {
        return Err(CostError::User(format!(
            "Necesitás {}x {} para crear el claim (tenés {}).",
            amount,
            display_item(item),
            have
        )));
    }
    let leftover = inv.remove_by_id(item.to_string(), amount).await;
    if leftover > 0 {
        let removed = amount.saturating_sub(leftover);
        if removed > 0 {
            give_item(player, item, removed).await;
        }
        return Err(CostError::Internal(format!(
            "No se pudieron descontar los {}x {} (faltaron {}).",
            amount,
            display_item(item),
            leftover
        )));
    }
    pinv.sync();
    Ok(PaidCost::Item {
        item: item.to_string(),
        amount,
    })
}

async fn give_item(player: &Player, item: &str, mut amount: u32) {
    let pinv = player.get_inventory();
    while amount > 0 {
        let n = amount.min(64) as u8;
        let stack = ItemStack::of(item, n);
        let leftover = pinv.give_item(stack, true).await;
        if leftover.is_some() {
            tracing::warn!("No se pudo devolver todo el ítem {item} al jugador");
        }
        amount -= n as u32;
    }
}

fn display_item(item: &str) -> &str {
    item.strip_prefix("minecraft:").unwrap_or(item)
}

fn format_minor(minor: i64, digits: u32, prefix: &str) -> String {
    let negative = minor < 0;
    let abs = minor.unsigned_abs() as u128;
    let digits = digits.min(18);
    let factor = 10u128.pow(digits);
    let whole = abs / factor;
    let frac = abs % factor;
    let mut out = String::new();
    if negative {
        out.push('-');
    }
    if !prefix.is_empty() {
        out.push_str(prefix);
    }
    out.push_str(&whole.to_string());
    if digits > 0 {
        out.push('.');
        out.push_str(&format!("{frac:0width$}", width = digits as usize));
    }
    out
}

// ---------------------------------------------------------------------------
// PVault IPC (protobuf mínimo, contrato pvault.economy.v1)
// ---------------------------------------------------------------------------

struct Currency {
    prefix: String,
    fraction_digits: u32,
}

enum ResponseBody {
    Currency(Currency),
    Balance,
    Error {
        code: i32,
        message: String,
        balance: i64,
    },
    Other,
}

async fn pvault_call(request: Vec<u8>) -> Result<Vec<u8>, String> {
    match ipc::send_ipc_message("PVault".to_string(), request).await {
        Ok(Ok(bytes)) => Ok(bytes),
        Ok(Err(e)) => Err(format!("PVault no pudo procesar el pedido: {e}")),
        Err(()) => Err("La economía (PVault) no está disponible.".to_string()),
    }
}

async fn get_currency() -> Result<Currency, CostError> {
    let resp = pvault_call(request_get_currency())
        .await
        .map_err(CostError::Internal)?;
    match parse_response(&resp).map_err(CostError::Internal)? {
        ResponseBody::Currency(c) => Ok(c),
        ResponseBody::Error { code, message, .. } => {
            Err(CostError::Internal(pvault_error_text(code, &message)))
        }
        _ => Err(CostError::Internal(
            "PVault devolvió una respuesta inesperada al consultar la moneda.".into(),
        )),
    }
}

fn pvault_error_text(code: i32, message: &str) -> String {
    let desc = match code {
        1 => "pedido malformado",
        2 => "versión de la API de economía incompatible",
        3 => "pedido desconocido",
        4 => "cuenta inválida",
        5 => "cuenta no encontrada",
        6 => "la cuenta ya existe",
        7 => "fondos insuficientes",
        8 => "monto inválido",
        9 => "permiso denegado",
        10 => "desbordamiento de saldo",
        11 => "no se pudo guardar la transacción",
        _ => "error desconocido",
    };
    if message.trim().is_empty() {
        format!("PVault: {desc}.")
    } else {
        format!("PVault: {desc} ({message}).")
    }
}

fn uuid_bytes(player: &Player) -> [u8; 16] {
    let id = player.get_id();
    let mut out = [0u8; 16];
    out[..8].copy_from_slice(&id.high.to_be_bytes());
    out[8..].copy_from_slice(&id.low.to_be_bytes());
    out
}

fn encode_varint(mut value: u64, out: &mut Vec<u8>) {
    loop {
        let mut b = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            b |= 0x80;
        }
        out.push(b);
        if value == 0 {
            break;
        }
    }
}

fn encode_key(field: u32, wire: u8, out: &mut Vec<u8>) {
    encode_varint(((field as u64) << 3) | wire as u64, out);
}

fn encode_varint_field(field: u32, value: u64, out: &mut Vec<u8>) {
    encode_key(field, 0, out);
    encode_varint(value, out);
}

fn encode_bytes_field(field: u32, bytes: &[u8], out: &mut Vec<u8>) {
    encode_key(field, 2, out);
    encode_varint(bytes.len() as u64, out);
    out.extend_from_slice(bytes);
}

fn request_version() -> Vec<u8> {
    let mut v = Vec::new();
    encode_varint_field(1, 1, &mut v); // major
    encode_varint_field(2, 1, &mut v); // minor
    v
}

fn request_wrap(body_field: u32, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    encode_bytes_field(1, &request_version(), &mut out);
    encode_bytes_field(body_field, body, &mut out);
    out
}

fn request_get_currency() -> Vec<u8> {
    request_wrap(16, &[])
}

fn account_player_body(uuid: &[u8; 16]) -> Vec<u8> {
    let mut account = Vec::new();
    encode_bytes_field(1, uuid, &mut account);
    account
}

fn request_withdraw(uuid: &[u8; 16], amount: i64, reason: &str) -> Vec<u8> {
    let mut body = Vec::new();
    encode_bytes_field(1, &account_player_body(uuid), &mut body);
    encode_varint_field(2, amount as u64, &mut body);
    encode_bytes_field(3, reason.as_bytes(), &mut body);
    request_wrap(20, &body)
}

fn request_deposit(uuid: &[u8; 16], amount: i64, reason: &str) -> Vec<u8> {
    let mut body = Vec::new();
    encode_bytes_field(1, &account_player_body(uuid), &mut body);
    encode_varint_field(2, amount as u64, &mut body);
    encode_bytes_field(3, reason.as_bytes(), &mut body);
    request_wrap(19, &body)
}

enum Wire {
    Varint(u64),
    Bytes(Vec<u8>),
    Fixed32,
    Fixed64,
}

fn read_varint(data: &[u8], pos: &mut usize) -> Result<u64, String> {
    let mut result = 0u64;
    let mut shift = 0u32;
    loop {
        if *pos >= data.len() {
            return Err("varint truncado".into());
        }
        let b = data[*pos];
        *pos += 1;
        if shift < 64 {
            result |= ((b & 0x7f) as u64) << shift;
        }
        if b & 0x80 == 0 {
            return Ok(result);
        }
        shift += 7;
        if shift > 70 {
            return Err("varint demasiado largo".into());
        }
    }
}

fn parse_fields(data: &[u8]) -> Result<Vec<(u32, Wire)>, String> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < data.len() {
        let key = read_varint(data, &mut pos)?;
        let field = (key >> 3) as u32;
        let wire = (key & 7) as u8;
        let value = match wire {
            0 => Wire::Varint(read_varint(data, &mut pos)?),
            1 => {
                if pos + 8 > data.len() {
                    return Err("fixed64 truncado".into());
                }
                let mut arr = [0u8; 8];
                arr.copy_from_slice(&data[pos..pos + 8]);
                pos += 8;
                Wire::Fixed64
            }
            2 => {
                let len = read_varint(data, &mut pos)? as usize;
                if len > data.len().saturating_sub(pos) {
                    return Err("bytes truncados".into());
                }
                let bytes = data[pos..pos + len].to_vec();
                pos += len;
                Wire::Bytes(bytes)
            }
            5 => {
                if pos + 4 > data.len() {
                    return Err("fixed32 truncado".into());
                }
                let mut arr = [0u8; 4];
                arr.copy_from_slice(&data[pos..pos + 4]);
                pos += 4;
                Wire::Fixed32
            }
            other => return Err(format!("wire type no soportado: {other}")),
        };
        out.push((field, value));
    }
    Ok(out)
}

fn parse_response(data: &[u8]) -> Result<ResponseBody, String> {
    let mut body = ResponseBody::Other;
    for (field, value) in parse_fields(data)? {
        match (field, value) {
            (2, Wire::Bytes(b)) => body = parse_error(&b)?,
            (16, Wire::Bytes(b)) => body = parse_currency(&b)?,
            (17, Wire::Bytes(b)) => body = parse_balance(&b)?,
            _ => {}
        }
    }
    Ok(body)
}

fn parse_error(data: &[u8]) -> Result<ResponseBody, String> {
    let mut code = 0i32;
    let mut message = String::new();
    let mut balance = 0i64;
    for (field, value) in parse_fields(data)? {
        match (field, value) {
            (1, Wire::Varint(v)) => code = v as i32,
            (2, Wire::Bytes(b)) => message = String::from_utf8_lossy(&b).into_owned(),
            (3, Wire::Varint(v)) => balance = v as i64,
            _ => {}
        }
    }
    Ok(ResponseBody::Error {
        code,
        message,
        balance,
    })
}

fn parse_currency(data: &[u8]) -> Result<ResponseBody, String> {
    let mut name = String::new();
    let mut symbol = String::new();
    let mut fraction_digits = 0u32;
    for (field, value) in parse_fields(data)? {
        match (field, value) {
            (1, Wire::Bytes(b)) => name = String::from_utf8_lossy(&b).into_owned(),
            (3, Wire::Bytes(b)) => symbol = String::from_utf8_lossy(&b).into_owned(),
            (4, Wire::Varint(v)) => fraction_digits = v as u32,
            _ => {}
        }
    }
    let prefix = if symbol.trim().is_empty() {
        name
    } else {
        symbol
    };
    Ok(ResponseBody::Currency(Currency {
        prefix,
        fraction_digits: fraction_digits.min(18),
    }))
}

fn parse_balance(data: &[u8]) -> Result<ResponseBody, String> {
    // Validamos que el cuerpo sea un Balance bien formado; el monto no hace falta acá.
    for _ in parse_fields(data)? {}
    Ok(ResponseBody::Balance)
}
