use eframe::egui::Pos2;

pub const SCALES: [f32; 3] = [0.85, 1.0, 1.2];
pub const BASE_SIZE: [f32; 2] = [430.0, 100.0];

#[derive(Clone, Copy)]
pub struct Config {
    pub pos: Option<Pos2>,
    pub locked: bool,
    pub scale_idx: usize,
    pub autohide: bool,
    pub opacity: u32,
}

impl Default for Config {
    fn default() -> Self {
        Self { pos: None, locked: true, scale_idx: 1, autohide: true, opacity: 100 }
    }
}

/// Portable: config lives next to the exes. Falls back to legacy %APPDATA% path on load only.
pub fn config_path() -> std::path::PathBuf {
    if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
        return dir.join("lmu-overlay-config.txt");
    }
    legacy_config_path()
}

pub fn legacy_config_path() -> std::path::PathBuf {
    let dir = std::env::var_os("APPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    dir.join("lmu-telemetry-overlay").join("config.txt")
}

pub fn load_config() -> Config {
    let mut cfg = Config::default();
    let text = std::fs::read_to_string(config_path())
        .or_else(|_| std::fs::read_to_string(legacy_config_path()));
    let Ok(text) = text else { return cfg };
    for line in text.lines() {
        if let Some((k, v)) = line.split_once('=') {
            match k {
                "x" => if let Ok(x) = v.parse() { cfg.pos.get_or_insert(Pos2::ZERO).x = x; },
                "y" => if let Ok(y) = v.parse() { cfg.pos.get_or_insert(Pos2::ZERO).y = y; },
                "locked" => cfg.locked = v == "1",
                "scale" => if let Ok(s) = v.parse::<usize>() { cfg.scale_idx = s.min(2); },
                "autohide" => cfg.autohide = v == "1",
                "opacity" => if let Ok(o) = v.parse::<u32>() { cfg.opacity = o.clamp(30, 100); },
                _ => {}
            }
        }
    }
    cfg
}

pub fn save_config(cfg: &Config) {
    let path = config_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let p = cfg.pos.unwrap_or(Pos2::ZERO);
    let _ = std::fs::write(
        path,
        format!(
            "x={}\ny={}\nlocked={}\nscale={}\nautohide={}\nopacity={}\n",
            p.x, p.y, cfg.locked as u8, cfg.scale_idx, cfg.autohide as u8, cfg.opacity
        ),
    );
}
