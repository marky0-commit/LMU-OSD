pub const SCALES: [f32; 3] = [0.85, 1.0, 1.2];
pub const BASE_SIZE: [f32; 2] = [430.0, 100.0];

#[derive(Clone, Copy, PartialEq)]
pub struct Config {
    pub pos: Option<[f32; 2]>,
    pub locked: bool,
    pub scale_idx: usize,
    pub autohide: bool,
    pub opacity: u32,
    pub bg_dim: u32,
    pub outline: bool,
    pub show_pct: bool,
    pub borders: bool,
    pub steer_deg: u32,
    pub mph: bool,
    pub filtered: bool,
    pub ffb_clip: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            pos: None,
            locked: true,
            scale_idx: 1,
            autohide: true,
            opacity: 100,
            bg_dim: 60,
            outline: true,
            show_pct: false,
            borders: true,
            steer_deg: 540,
            mph: false,
            filtered: false,
            ffb_clip: true,
        }
    }
}

/// Files beside the exe (portable, like the config).
pub fn exe_adjacent(name: &str) -> std::path::PathBuf {
    if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
        return dir.join(name);
    }
    std::path::PathBuf::from(name)
}

/// Portable: config lives next to the exe.
pub fn config_path() -> std::path::PathBuf {
    exe_adjacent("lmu-osd-config.txt")
}

pub fn load_config() -> Config {
    let mut cfg = Config::default();
    let path = config_path();
    // legacy fallback: pre-rename config beside the exe still loads (migrates on next save)
    let legacy = path.parent().map(|p| p.join("lmu-overlay-config.txt"));
    let text = std::fs::read_to_string(&path)
        .ok()
        .or_else(|| legacy.and_then(|l| std::fs::read_to_string(l).ok()));
    let Some(text) = text else { return cfg };
    for line in text.lines() {
        if let Some((k, v)) = line.split_once('=') {
            match k {
                "x" => if let Ok(x) = v.parse() { cfg.pos.get_or_insert([0.0, 0.0])[0] = x; },
                "y" => if let Ok(y) = v.parse() { cfg.pos.get_or_insert([0.0, 0.0])[1] = y; },
                "locked" => cfg.locked = v == "1",
                "scale" => if let Ok(s) = v.parse::<usize>() { cfg.scale_idx = s.min(2); },
                "autohide" => cfg.autohide = v == "1",
                "opacity" => if let Ok(o) = v.parse::<u32>() { cfg.opacity = o.clamp(30, 100); },
                "bg_dim" => if let Ok(o) = v.parse::<u32>() { cfg.bg_dim = o.clamp(0, 90); },
                "outline" => cfg.outline = v == "1",
                "show_pct" => cfg.show_pct = v == "1",
                "borders" => cfg.borders = v == "1",
                "steer_deg" => if let Ok(d) = v.parse::<u32>() { cfg.steer_deg = d.clamp(180, 900); },
                "mph" => cfg.mph = v == "1",
                "filtered" => cfg.filtered = v == "1",
                "ffb_clip" => cfg.ffb_clip = v == "1",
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
    let p = cfg.pos.unwrap_or([0.0, 0.0]);
    let _ = std::fs::write(
        path,
        format!(
            "x={}\ny={}\nlocked={}\nscale={}\nautohide={}\nopacity={}\nbg_dim={}\noutline={}\nshow_pct={}\nborders={}\nsteer_deg={}\nmph={}\nfiltered={}\nffb_clip={}\n",
            p[0], p[1], cfg.locked as u8, cfg.scale_idx, cfg.autohide as u8, cfg.opacity, cfg.bg_dim, cfg.outline as u8, cfg.show_pct as u8, cfg.borders as u8, cfg.steer_deg, cfg.mph as u8, cfg.filtered as u8, cfg.ffb_clip as u8
        ),
    );
}
