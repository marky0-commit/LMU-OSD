#![windows_subsystem = "windows"]

// LMU Overlay Settings — writes the shared config.txt; running overlay live-reloads (1s poll).
use std::os::windows::process::CommandExt;

use eframe::egui;
use lmu_telemetry_overlay::{config_path, load_config, save_config, Config};

struct SettingsApp {
    cfg: Config,
}

fn overlay_exe() -> std::path::PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("lmu-telemetry-overlay.exe")))
        .unwrap_or_else(|| std::path::PathBuf::from("lmu-telemetry-overlay.exe"))
}

impl eframe::App for SettingsApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let mut changed = false;
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("LMU Overlay Settings");
            ui.label(format!("Config: {}", config_path().display()));
            ui.separator();

            ui.label("Size");
            let labels = ["Small", "Normal", "Large"];
            ui.horizontal(|ui| {
                for (i, label) in labels.iter().enumerate() {
                    if ui.selectable_label(self.cfg.scale_idx == i, *label).clicked() {
                        self.cfg.scale_idx = i;
                        changed = true;
                    }
                }
            });

            changed |= ui.checkbox(&mut self.cfg.locked, "Locked (click-through)").changed();
            changed |= ui.checkbox(&mut self.cfg.autohide, "Auto-hide when off-track").changed();

            ui.label("Opacity");
            changed |= ui
                .add(egui::Slider::new(&mut self.cfg.opacity, 30..=100).suffix("%"))
                .changed();

            match self.cfg.pos {
                Some(p) => ui.label(format!("Saved position: {:.0}, {:.0}", p.x, p.y)),
                None => ui.label("Saved position: default"),
            };
            if ui.button("Reset position (next launch)").clicked() {
                self.cfg.pos = None;
                changed = true;
            }

            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Launch / restart overlay").clicked() {
                    // restart fresh: a stale pre-update instance would ignore live config changes
                    let _ = std::process::Command::new("taskkill")
                        .args(["/IM", "lmu-telemetry-overlay.exe", "/F"])
                        .creation_flags(0x0800_0000)
                        .status();
                    let _ = std::process::Command::new(overlay_exe()).spawn();
                }
                if ui.button("Quit overlay").clicked() {
                    let _ = std::process::Command::new("taskkill")
                        .args(["/IM", "lmu-telemetry-overlay.exe", "/F"])
                        .creation_flags(0x0800_0000)
                        .status();
                }
                if ui.button("Close").clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.label("Changes apply to a running overlay within ~1s.");
        });
        if changed {
            save_config(&self.cfg);
        }
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([340.0, 250.0])
            .with_resizable(false)
            .with_title("LMU Overlay Settings"),
        ..Default::default()
    };
    eframe::run_native(
        "LMU Overlay Settings",
        options,
        Box::new(|_| Ok(Box::new(SettingsApp { cfg: load_config() }))),
    )
}
