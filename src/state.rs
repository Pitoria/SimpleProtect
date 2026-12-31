use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, OnceLock};

use crate::model::{Config, Storage};

pub struct State {
    pub data_dir: PathBuf,
    pub config: Config,
    pub storage: Storage,
    /// UUIDs con bypass de protecciones activado con /ps bypass.
    pub bypass: Vec<String>,
}

static STATE: OnceLock<Mutex<State>> = OnceLock::new();

fn load_config(path: &PathBuf) -> Config {
    if !path.exists() {
        let cfg = Config::default();
        if let Ok(raw) = serde_json::to_string_pretty(&cfg) {
            let _ = fs::write(path, raw);
        }
        return cfg;
    }
    match fs::read_to_string(path) {
        Ok(raw) => match serde_json::from_str::<Config>(&raw) {
            Ok(cfg) => cfg.sanitized(),
            Err(e) => {
                tracing::warn!("config.json inválido ({e}); usando valores por defecto");
                Config::default()
            }
        },
        Err(e) => {
            tracing::warn!("no se pudo leer config.json ({e}); usando valores por defecto");
            Config::default()
        }
    }
}

pub fn init(data_dir: &str) -> Result<(), String> {
    let dir = PathBuf::from(data_dir);
    fs::create_dir_all(&dir).map_err(|e| format!("crear carpeta {}: {e}", dir.display()))?;

    let config_path = dir.join("config.json");
    let config = load_config(&config_path);

    let claims_path = dir.join("claims.json");
    let storage = if claims_path.exists() {
        match fs::read_to_string(&claims_path) {
            Ok(raw) if !raw.trim().is_empty() => match serde_json::from_str::<Storage>(&raw) {
                Ok(mut st) => {
                    if st.next_id == 0 {
                        st.next_id = st.claims.iter().map(|c| c.id).max().unwrap_or(0) + 1;
                    }
                    st
                }
                Err(e) => {
                    tracing::warn!("claims.json inválido ({e}); arrancando sin claims");
                    Storage::default()
                }
            },
            _ => Storage::default(),
        }
    } else {
        let st = Storage::default();
        if let Ok(raw) = serde_json::to_string_pretty(&st) {
            let _ = fs::write(&claims_path, raw);
        }
        st
    };

    let state = State {
        data_dir: dir,
        config,
        storage,
        bypass: Vec::new(),
    };
    let _ = STATE.set(Mutex::new(state));
    Ok(())
}

pub fn state() -> MutexGuard<'static, State> {
    let cell = STATE.get_or_init(|| {
        Mutex::new(State {
            data_dir: PathBuf::from("."),
            config: Config::default(),
            storage: Storage::default(),
            bypass: Vec::new(),
        })
    });
    match cell.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn write_atomic(dir: &PathBuf, name: &str, contents: &str) -> Result<(), String> {
    let path = dir.join(name);
    let tmp = dir.join(format!("{name}.tmp"));
    fs::write(&tmp, contents).map_err(|e| format!("escribir {name}: {e}"))?;
    fs::rename(&tmp, &path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("renombrar {name}: {e}")
    })?;
    Ok(())
}

pub fn save_storage(st: &State) -> Result<(), String> {
    let raw = serde_json::to_string_pretty(&st.storage).map_err(|e| e.to_string())?;
    write_atomic(&st.data_dir, "claims.json", &raw)
}

pub fn save_config(st: &State) -> Result<(), String> {
    let raw = serde_json::to_string_pretty(&st.config).map_err(|e| e.to_string())?;
    write_atomic(&st.data_dir, "config.json", &raw)
}

pub fn reload_config(st: &mut State) -> Result<(), String> {
    let path = st.data_dir.join("config.json");
    if !path.exists() {
        let cfg = Config::default();
        st.config = cfg;
        return save_config(st);
    }
    let raw = fs::read_to_string(&path).map_err(|e| format!("leer config.json: {e}"))?;
    let cfg: Config = serde_json::from_str(&raw).map_err(|e| format!("config.json inválido: {e}"))?;
    st.config = cfg.sanitized();
    save_config(st)
}
