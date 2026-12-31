mod commands;
mod events;
mod events_misc;
mod events_protect;
mod model;
mod state;
mod util;

use pumpkin_plugin_api::{Context, Plugin, PluginMetadata, Result, register_plugin};

struct ProtectionStones;

impl Plugin for ProtectionStones {
    fn new() -> Self {
        ProtectionStones
    }

    fn metadata(&self) -> PluginMetadata {
        PluginMetadata {
            name: "protectionstones".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            authors: vec!["Pitoria".into()],
            description: "Bloques de protección estilo ProtectionStones con flags compatibles con WorldGuard".into(),
            dependencies: Vec::new(),
            permissions: vec![
                pumpkin_plugin_api::permissions::FS_READ_DATA.into(),
                pumpkin_plugin_api::permissions::FS_WRITE_DATA.into(),
            ],
        }
    }

    async fn on_load(&self, context: Context) -> Result<()> {
        let data_dir = context.get_data_folder();
        state::init(&data_dir).map_err(|e| format!("No se pudieron inicializar los datos: {e}"))?;
        events::register(&context);
        commands::register(&context).await;
        let claim_count = { state::state().storage.claims.len() };
        tracing::info!(
            "ProtectionStones cargado. Carpeta de datos: {data_dir} (claims existentes: {claim_count})"
        );
        Ok(())
    }

    async fn on_unload(&self, _context: Context) -> Result<()> {
        let res = {
            let st = state::state();
            state::save_storage(&st)
        };
        if let Err(e) = res {
            tracing::warn!("No se pudo guardar claims.json al descargar: {e}");
        }
        tracing::info!("ProtectionStones descargado.");
        Ok(())
    }
}

register_plugin!(ProtectionStones);
