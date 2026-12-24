#![windows_subsystem = "windows"]

use eframe::egui;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(PartialEq, Clone, Copy)]
enum Screen {
    MainMenu,
    GameCubeWiiMenu,
}

#[derive(Clone, Copy)]
enum GameConversion {
    WbfsToIso,
    WbfsToRvz,
    IsoToRvz,
    RvzToIso,
    GcmToIso,
    GcmToRvz,
}

impl GameConversion {
    fn title(&self) -> &'static str {
        match self {
            Self::WbfsToIso => "WBFS -> ISO",
            Self::WbfsToRvz => "WBFS -> RVZ (Direkt)",
            Self::IsoToRvz => "ISO -> RVZ",
            Self::RvzToIso => "RVZ -> ISO",
            Self::GcmToIso => "GCM -> ISO",
            Self::GcmToRvz => "GCM -> RVZ",
        }
    }

    fn filter_extensions(&self) -> &'static [&'static str] {
        match self {
            Self::WbfsToIso | Self::WbfsToRvz => &["wbfs"],
            Self::IsoToRvz => &["iso"],
            Self::RvzToIso => &["rvz"],
            Self::GcmToIso | Self::GcmToRvz => &["gcm"],
        }
    }
}

struct UniversalApp {
    screen: Screen,
    bg_texture: Option<egui::TextureHandle>,
    status: Arc<Mutex<String>>,
    is_running: Arc<Mutex<bool>>,
    bg_loaded_once: bool,
}

impl Default for UniversalApp {
    fn default() -> Self {
        Self {
            screen: Screen::MainMenu,
            bg_texture: None,
            status: Arc::new(Mutex::new("Bereit.".to_string())),
            is_running: Arc::new(Mutex::new(false)),
            bg_loaded_once: false,
        }
    }
}

impl UniversalApp {
    fn load_background(&mut self, ctx: &egui::Context, path: &Path) {
        if let Ok(img) = image::open(path) {
            let rgba = img.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let color_image = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
            self.bg_texture = Some(ctx.load_texture(
                "custom_bg",
                color_image,
                egui::TextureOptions::LINEAR,
            ));
            // Pfad merken, damit das Bild beim nächsten Programmstart noch da ist
            let _ = fs::write("bg_config.txt", path.to_string_lossy().as_bytes());
        }
    }

    fn trigger_conversion(&self, ctx: &egui::Context, mode: GameConversion) {
        if *self.is_running.lock().unwrap() {
            return;
        }

        let file = rfd::FileDialog::new()
            .add_filter("Spieldatei", mode.filter_extensions())
            .pick_file();

        if let Some(input_path) = file {
            let status_clone = Arc::clone(&self.status);
            let running_clone = Arc::clone(&self.is_running);
            let ctx_clone = ctx.clone();

            *running_clone.lock().unwrap() = true;
            *status_clone.lock().unwrap() = format!("Konvertiere {}...", mode.title());

            thread::spawn(move || {
                let res = perform_game_conversion(mode, &input_path);
                *status_clone.lock().unwrap() = match res {
                    Ok(out) => format!("Fertig! Gespeichert unter:\n{}", out.display()),
                    Err(e) => format!("Fehler: {}", e),
                };
                *running_clone.lock().unwrap() = false;
                ctx_clone.request_repaint();
            });
        }
    }
}

impl eframe::App for UniversalApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Gespeichertes Hintergrundbild beim ersten Start laden
        if !self.bg_loaded_once {
            self.bg_loaded_once = true;
            if let Ok(saved_path) = fs::read_to_string("bg_config.txt") {
                let p = PathBuf::from(saved_path.trim());
                if p.exists() {
                    self.load_background(ctx, &p);
                }
            }
        }

        let panel_frame = egui::Frame::NONE.fill(egui::Color32::from_rgb(20, 22, 28));

        egui::CentralPanel::default().frame(panel_frame).show(ctx, |ui| {
            let rect = ui.max_rect();

            // Hintergrundbild zeichnen + leicht abdunkeln für gute Lesbarkeit
            if let Some(ref tex) = self.bg_texture {
                ui.painter().image(
                    tex.id(),
                    rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
                ui.painter().rect_filled(
                    rect,
                    0.0,
                    egui::Color32::from_black_alpha(150),
                );
            }

            ui.add_space(16.0);

            // Obere Leiste mit Hintergrundbild-Button
            ui.horizontal(|ui| {
                ui.add_space(16.0);
                if self.screen == Screen::GameCubeWiiMenu {
                    if ui.button("<- Zurück zum Hauptmenü").clicked() {
                        self.screen = Screen::MainMenu;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(16.0);
                    if ui.button("Hintergrundbild wählen...").clicked() {
                        if let Some(img_path) = rfd::FileDialog::new()
                            .add_filter("Bilder", &["png", "jpg", "jpeg", "webp"])
                            .pick_file()
                        {
                            self.load_background(ctx, &img_path);
                        }
                    }
                });
            });

            ui.add_space(20.0);

            let running = *self.is_running.lock().unwrap();

            match self.screen {
                Screen::MainMenu => {
                    ui.vertical_centered(|ui| {
                        ui.heading(
                            egui::RichText::new("Universal Konverter")
                                .size(28.0)
                                .color(egui::Color32::WHITE),
                        );
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new("Wähle eine Kategorie aus:")
                                .color(egui::Color32::LIGHT_GRAY),
                        );
                        ui.add_space(35.0);

                        let main_btn = egui::Button::new(
                            egui::RichText::new("Convert GameCube / Wii Files")
                                .size(18.0)
                                .color(egui::Color32::WHITE),
                        )
                        .fill(egui::Color32::from_rgba_unmultiplied(45, 95, 190, 225))
                        .min_size(egui::vec2(320.0, 56.0));

                        if ui.add(main_btn).clicked() {
                            self.screen = Screen::GameCubeWiiMenu;
                        }
                    });
                }

                Screen::GameCubeWiiMenu => {
                    ui.vertical_centered(|ui| {
                        ui.heading(
                            egui::RichText::new("GameCube & Wii Konverter")
                                .size(24.0)
                                .color(egui::Color32::WHITE),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new("Klicke auf ein Format, um die Datei auszuwählen:")
                                .color(egui::Color32::LIGHT_GRAY),
                        );
                        ui.add_space(22.0);

                        let buttons = [
                            GameConversion::WbfsToIso,
                            GameConversion::WbfsToRvz,
                            GameConversion::IsoToRvz,
                            GameConversion::RvzToIso,
                            GameConversion::GcmToIso,
                            GameConversion::GcmToRvz,
                        ];

                        // 2 Spalten x 3 Reihen = 6 große Buttons
                        egui::Grid::new("format_grid")
                            .spacing([18.0, 14.0])
                            .show(ui, |ui| {
                                for (i, mode) in buttons.iter().enumerate() {
                                    let btn = egui::Button::new(
                                        egui::RichText::new(mode.title())
                                            .size(16.0)
                                            .color(egui::Color32::WHITE),
                                    )
                                    .fill(egui::Color32::from_rgba_unmultiplied(35, 42, 58, 230))
                                    .min_size(egui::vec2(210.0, 46.0));

                                    if ui.add_enabled(!running, btn).clicked() {
                                        self.trigger_conversion(ctx, *mode);
                                    }

                                    if i % 2 == 1 {
                                        ui.end_row();
                                    }
                                }
                            });
                    });
                }
            }

            // Statusanzeige unten
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                ui.add_space(16.0);
                let status_text = self.status.lock().unwrap().clone();
                ui.label(
                    egui::RichText::new(status_text)
                        .size(14.0)
                        .color(egui::Color32::from_rgb(160, 230, 170)),
                );
            });
        });
    }
}

fn perform_game_conversion(mode: GameConversion, input: &Path) -> Result<PathBuf, String> {
    match mode {
        GameConversion::WbfsToIso => {
            let out = input.with_extension("iso");
convert_wbfs_to_iso(input, &out)?;
Ok(out)
}
GameConversion::WbfsToRvz => {
let temp_iso = input.with_extension("temp_convert.iso");
let out_rvz = input.with_extension("rvz");
convert_wbfs_to_iso(input, &temp_iso)?;
let res = run_dolphin_tool(&temp_iso, &out_rvz, "rvz");
let _ = fs::remove_file(&temp_iso); // Temporäre ISO wieder löschen
res?;
Ok(out_rvz)
}
GameConversion::IsoToRvz | GameConversion::GcmToRvz => {
let out = input.with_extension("rvz");
run_dolphin_tool(input, &out, "rvz")?;
Ok(out)
}
GameConversion::RvzToIso => {
let out = input.with_extension("iso");
run_dolphin_tool(input, &out, "iso")?;
Ok(out)
}
GameConversion::GcmToIso => {
let out = input.with_extension("iso");
fs::copy(input, &out).map_err(|e| format!("Kopieren fehlgeschlagen: {}", e))?;
Ok(out)
}
}
}
fn run_dolphin_tool(input: &Path, output: &Path, format: &str) -> Result<(), String> {
let in_str = input.to_str().ok_or("Ungültiger Eingabepfad")?;
let out_str = output.to_str().ok_or("Ungültiger Zielpfad")?;
let mut args = vec!["convert", "-i", in_str, "-o", out_str, "-f", format];
if format == "rvz" {
args.extend_from_slice(&["-c", "zstd", "-l", "5"]);
}
let status = Command::new("DolphinTool.exe")
.args(&args)
.status()
.map_err(|_| {
"DolphinTool.exe nicht gefunden! Bitte kopiere sie aus deinem Dolphin-Ordner neben diese EXE."
.to_string()
})?;
if status.success() {
Ok(())
} else {
Err("DolphinTool.exe konnte die Datei nicht umwandeln.".to_string())
}
}
// Eingebauter WBFS -> ISO Konverter in reinem Rust
fn convert_wbfs_to_iso(wbfs_path: &Path, iso_path: &Path) -> Result<(), String> {
let mut reader = BufReader::new(
File::open(wbfs_path).map_err(|e| format!("WBFS konnte nicht geöffnet werden: {}", e))?,
);
let mut header = [0u8; 512];
reader
.read_exact(&mut header)
.map_err(|_| "WBFS-Header zu kurz oder beschädigt.".to_string())?;
if &header[0..4] != b"WBFS" {
return Err("Keine gültige WBFS-Datei.".to_string());
}
let hd_sec_sz_s = header[8];
let wbfs_sec_sz_s = header[9];
let hd_sec_sz = 1u64 << hd_sec_sz_s;
let wbfs_sec_sz = 1u64 << wbfs_sec_sz_s;
// Disc-Tabelle im ersten WBFS-Sektor auslesen
let disc_info_offset = hd_sec_sz;
reader
.seek(SeekFrom::Start(disc_info_offset))
.map_err(|e| e.to_string())?;
// 256 Bytes Disc-Header überspringen, danach folgt die wlba_table (u16 Big-Endian)
reader
.seek(SeekFrom::Current(256))
.map_err(|e| e.to_string())?;
let wii_iso_size: u64 = 4_699_979_776; // Standard Single-Layer Wii ISO
let total_blocks = ((wii_iso_size + wbfs_sec_sz - 1) / wbfs_sec_sz) as usize;
let mut table_bytes = vec![0u8; total_blocks * 2];
reader
.read_exact(&mut table_bytes)
.map_err(|_| "Zuordnungstabelle konnte nicht gelesen werden.".to_string())?;
let mut writer = BufWriter::new(
File::create(iso_path).map_err(|e| format!("ISO konnte nicht erstellt werden: {}", e))?,
);
let mut block_buf = vec![0u8; wbfs_sec_sz as usize];
let zero_buf = vec![0u8; wbfs_sec_sz as usize];
let mut written: u64 = 0;
for i in 0..total_blocks {
let wlba = u16::from_be_bytes([table_bytes[i * 2], table_bytes[i * 2 + 1]]) as u64;
let remaining = wii_iso_size - written;
let to_write = remaining.min(wbfs_sec_sz) as usize;
if wlba == 0 {
writer
.write_all(&zero_buf[..to_write])
.map_err(|e| e.to_string())?;
} else {
reader
.seek(SeekFrom::Start(wlba * wbfs_sec_sz))
.map_err(|e| e.to_string())?;
reader
.read_exact(&mut block_buf[..to_write])
.map_err(|e| format!("Lesefehler bei Block {}: {}", i, e))?;
writer
.write_all(&block_buf[..to_write])
.map_err(|e| e.to_string())?;
}
written += to_write as u64;
}
writer.flush().map_err(|e| e.to_string())?;
Ok(())
}
fn main() -> eframe::Result<()> {
let options = eframe::NativeOptions {
viewport: egui::ViewportBuilder::default().with_inner_size([560.0, 380.0]),
..Default::default()
};
eframe::run_native(
"Universal Konverter",
options,
Box::new(|_cc| Ok(Box::new(UniversalApp::default()))),
)
}
