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
    SwitchMenu,
    VideoAudioMenu,
    ImageMenu,
}

#[derive(Clone, Copy)]
enum ConversionTask {
    // GameCube & Wii
    WbfsToIso,
    WbfsToRvz,
    IsoToRvz,
    RvzToIso,
    GcmToRvz,
    GczWiaToRvz,
    // Switch
    XciToNsp,
    NspToXci,
    // Video & Audio (inkl. Switch nus3audio)
    VideoToMp4,
    VideoToMkv,
    ToMp3,
    ToWav,
    ToFlac,
    AudioToNus3Audio,
    // Bilder (reines Rust!)
    ImageToPng,
    ImageToJpg,
    ImageToWebp,
    ImageToBmp,
}

impl ConversionTask {
    fn title(&self) -> &'static str {
        match self {
            Self::WbfsToIso => "WBFS -> ISO",
            Self::WbfsToRvz => "WBFS -> RVZ",
            Self::IsoToRvz => "ISO -> RVZ",
            Self::RvzToIso => "RVZ -> ISO",
            Self::GcmToRvz => "GCM -> RVZ",
            Self::GczWiaToRvz => "GCZ / WIA -> RVZ",

            Self::XciToNsp => "Switch: XCI -> NSP",
            Self::NspToXci => "Switch: NSP -> XCI",

            Self::VideoToMp4 => "Video -> MP4",
            Self::VideoToMkv => "Video -> MKV",
            Self::ToMp3 => "Video / Audio -> MP3",
            Self::ToWav => "Video / Audio -> WAV",
            Self::ToFlac => "Video / Audio -> FLAC",
            Self::AudioToNus3Audio => "Musik -> NUS3AUDIO (Switch)",

            Self::ImageToPng => "Bild -> PNG",
            Self::ImageToJpg => "Bild -> JPG",
            Self::ImageToWebp => "Bild -> WEBP",
            Self::ImageToBmp => "Bild -> BMP",
        }
    }

    fn extensions(&self) -> &'static [&'static str] {
        match self {
            Self::WbfsToIso | Self::WbfsToRvz => &["wbfs"],
            Self::IsoToRvz => &["iso"],
            Self::RvzToIso => &["rvz"],
            Self::GcmToRvz => &["gcm"],
            Self::GczWiaToRvz => &["gcz", "wia"],

            Self::XciToNsp => &["xci"],
            Self::NspToXci => &["nsp"],

            Self::VideoToMp4 | Self::VideoToMkv => &["mp4", "mkv", "avi", "webm", "mov", "flv"],
            Self::ToMp3 | Self::ToWav | Self::ToFlac | Self::AudioToNus3Audio => {
                &["mp3", "wav", "flac", "ogg", "m4a", "mp4", "mkv", "webm"]
            }

            Self::ImageToPng | Self::ImageToJpg | Self::ImageToWebp | Self::ImageToBmp => {
                &["png", "jpg", "jpeg", "webp", "bmp", "ico"]
            }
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
            status: Arc::new(Mutex::new("Bereit. Wähle eine Kategorie.".to_string())),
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
            let _ = fs::write("bg_config.txt", path.to_string_lossy().as_bytes());
        }
    }

    fn trigger_task(&self, ctx: &egui::Context, task: ConversionTask) {
        if *self.is_running.lock().unwrap() {
            return;
        }

        let file = rfd::FileDialog::new()
            .add_filter("Unterstützte Dateien", task.extensions())
            .pick_file();

        if let Some(input_path) = file {
            let status_clone = Arc::clone(&self.status);
            let running_clone = Arc::clone(&self.is_running);
            let ctx_clone = ctx.clone();

            *running_clone.lock().unwrap() = true;
            *status_clone.lock().unwrap() = format!("Konvertiere: {} ...", task.title());

            thread::spawn(move || {
                let res = execute_task(task, &input_path);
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

fn dark_button(text: &str, size: [f32; 2], accent: bool) -> egui::Button<'static> {
    let fill = if accent {
        egui::Color32::from_rgba_unmultiplied(35, 85, 185, 240)
    } else {
        egui::Color32::from_rgba_unmultiplied(22, 26, 36, 240)
    };
    egui::Button::new(
        egui::RichText::new(text.to_string())
            .size(16.0)
            .strong()
            .color(egui::Color32::WHITE),
    )
    .fill(fill)
    .stroke(egui::Stroke::new(1.5, egui::Color32::from_rgb(110, 140, 210)))
    .min_size(egui::vec2(size[0], size[1]))
}

impl eframe::App for UniversalApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.bg_loaded_once {
            self.bg_loaded_once = true;
            if let Ok(saved_path) = fs::read_to_string("bg_config.txt") {
                let p = PathBuf::from(saved_path.trim());
                if p.exists() {
                    self.load_background(ctx, &p);
                }
            }
        }

        let panel_frame = egui::Frame::NONE.fill(egui::Color32::from_rgb(18, 20, 26));

        egui::CentralPanel::default().frame(panel_frame).show(ctx, |ui| {
            let rect = ui.max_rect();

            if let Some(ref tex) = self.bg_texture {
                ui.painter().image(
                    tex.id(),
                    rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
                ui.painter()
                    .rect_filled(rect, 0.0, egui::Color32::from_black_alpha(145));
            }

            ui.add_space(14.0);

            // Obere Navigationsleiste
            ui.horizontal(|ui| {
                ui.add_space(14.0);
                if self.screen != Screen::MainMenu {
                    if ui.add(dark_button("<- Hauptmenü", [140.0, 32.0], false)).clicked() {
                        self.screen = Screen::MainMenu;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(14.0);
                    if ui
                        .add(dark_button("Hintergrundbild...", [165.0, 32.0], false))
                        .clicked()
                    {
                        if let Some(img_path) = rfd::FileDialog::new()
                            .add_filter("Bilder", &["png", "jpg", "jpeg", "webp"])
                            .pick_file()
                        {
                            self.load_background(ctx, &img_path);
                        }
                    }
                });
            });

            ui.add_space(18.0);
            let running = *self.is_running.lock().unwrap();

            match self.screen {
                Screen::MainMenu => {
                    ui.vertical_centered(|ui| {
                        ui.heading(
                            egui::RichText::new("Universal Konverter")
                                .size(28.0)
                                .strong()
                                .color(egui::Color32::WHITE),
                        );
                        ui.add_space(24.0);

                        egui::Grid::new("main_grid")
                            .spacing([18.0, 16.0])
                            .show(ui, |ui| {
                                if ui
                                    .add(dark_button("GameCube / Wii Files", [240.0, 56.0], true))
                                    .clicked()
                                {
                                    self.screen = Screen::GameCubeWiiMenu;
                                }
                                if ui
                                    .add(dark_button("Nintendo Switch (XCI / NSP)", [240.0, 56.0], true))
                                    .clicked()
                                {
                                    self.screen = Screen::SwitchMenu;
                                }
                                ui.end_row();

                                if ui
                                    .add(dark_button("Videos & Musik (inkl. NUS3)", [240.0, 56.0], true))
                                    .clicked()
                                {
                                    self.screen = Screen::VideoAudioMenu;
                                }
                                if ui
                                    .add(dark_button("Bilder (PNG / JPG / WEBP)", [240.0, 56.0], true))
                                    .clicked()
                                {
                                    self.screen = Screen::ImageMenu;
                                }
                                ui.end_row();
                            });
                    });
                }

                Screen::GameCubeWiiMenu => {
                    self.render_task_grid(
                        ui,
                        ctx,
                        running,
                        "GameCube & Wii Konverter",
&[
ConversionTask::WbfsToIso,
ConversionTask::WbfsToRvz,
ConversionTask::IsoToRvz,
ConversionTask::RvzToIso,
ConversionTask::GcmToRvz,
ConversionTask::GczWiaToRvz,
],
);
}
Screen::SwitchMenu => {
self.render_task_grid(
ui,
ctx,
running,
"Nintendo Switch Konverter",
&[ConversionTask::XciToNsp, ConversionTask::NspToXci],
);
}
Screen::VideoAudioMenu => {
self.render_task_grid(
ui,
ctx,
running,
"Video & Musik Konverter",
&[
ConversionTask::VideoToMp4,
ConversionTask::VideoToMkv,
ConversionTask::ToMp3,
ConversionTask::ToWav,
ConversionTask::ToFlac,
ConversionTask::AudioToNus3Audio,
],
);
}
Screen::ImageMenu => {
self.render_task_grid(
ui,
ctx,
running,
"Bild-Konverter (Ohne Zusatztools)",
&[
ConversionTask::ImageToPng,
ConversionTask::ImageToJpg,
ConversionTask::ImageToWebp,
ConversionTask::ImageToBmp,
],
);
}
}
// Gut lesbare dunkle Status-Box unten
ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
ui.add_space(14.0);
let status_text = self.status.lock().unwrap().clone();
egui::Frame::NONE
.fill(egui::Color32::from_rgba_unmultiplied(15, 18, 25, 235))
.corner_radius(8.0)
.inner_margin(egui::Margin::symmetric(16, 8))
.show(ui, |ui| {
ui.label(
egui::RichText::new(status_text)
.size(14.0)
.strong()
.color(egui::Color32::from_rgb(130, 245, 155)),
);
});
});
});
}
}
impl UniversalApp {
fn render_task_grid(
&self,
ui: &mut egui::Ui,
ctx: &egui::Context,
running: bool,
heading: &str,
tasks: &[ConversionTask],
) {
ui.vertical_centered(|ui| {
ui.heading(
egui::RichText::new(heading)
.size(23.0)
.strong()
.color(egui::Color32::WHITE),
);
ui.add_space(18.0);
egui::Grid::new(heading)
.spacing([18.0, 14.0])
.show(ui, |ui| {
for (i, task) in tasks.iter().enumerate() {
if ui
.add_enabled(!running, dark_button(task.title(), [235.0, 46.0], false))
.clicked()
{
self.trigger_task(ctx, *task);
}
if i % 2 == 1 {
ui.end_row();
}
}
});
});
}
}
fn execute_task(task: ConversionTask, input: &Path) -> Result<PathBuf, String> {
let in_str = input.to_str().ok_or("Ungültiger Dateipfad")?;
match task {
// GameCube & Wii
ConversionTask::WbfsToIso => {
let out = input.with_extension("iso");
convert_wbfs_to_iso(input, &out)?;
Ok(out)
}
ConversionTask::WbfsToRvz => {
let temp_iso = input.with_extension("temp_convert.iso");
let out_rvz = input.with_extension("rvz");
convert_wbfs_to_iso(input, &temp_iso)?;
let res = run_cmd(
"DolphinTool.exe",
&[
"convert",
"-i",
temp_iso.to_str().unwrap(),
"-o",
out_rvz.to_str().unwrap(),
"-f",
"rvz",
"-c",
"zstd",
"-l",
"5",
],
"DolphinTool.exe fehlt im Programmordner!",
);
let _ = fs::remove_file(&temp_iso);
res?;
Ok(out_rvz)
}
ConversionTask::IsoToRvz | ConversionTask::GcmToRvz | ConversionTask::GczWiaToRvz => {
let out = input.with_extension("rvz");
run_cmd(
"DolphinTool.exe",
&[
"convert",
"-i",
in_str,
"-o",
out.to_str().unwrap(),
"-f",
"rvz",
"-c",
"zstd",
"-l",
"5",
],
"DolphinTool.exe fehlt im Programmordner!",
)?;
Ok(out)
}
ConversionTask::RvzToIso => {
let out = input.with_extension("iso");
run_cmd(
"DolphinTool.exe",
&["convert", "-i", in_str, "-o", out.to_str().unwrap(), "-f", "iso"],
"DolphinTool.exe fehlt im Programmordner!",
)?;
Ok(out)
}
// Nintendo Switch
ConversionTask::XciToNsp => {
let out = input.with_extension("nsp");
run_cmd(
"4nxci.exe",
&[in_str],
"4nxci.exe (inkl. prod.keys) fehlt im Programmordner!",
)?;
Ok(out)
}
ConversionTask::NspToXci => {
let out = input.with_extension("xci");
run_cmd(
"squirrel.exe",
&["-b", "xci", "-o", ".", in_str],
"squirrel.exe (NSC_BUILDER) fehlt im Programmordner!",
)?;
Ok(out)
}
// Video & Audio via FFmpeg
ConversionTask::VideoToMp4
| ConversionTask::VideoToMkv
| ConversionTask::ToMp3
| ConversionTask::ToWav
| ConversionTask::ToFlac => {
let ext = match task {
ConversionTask::VideoToMp4 => "mp4",
ConversionTask::VideoToMkv => "mkv",
ConversionTask::ToMp3 => "mp3",
ConversionTask::ToWav => "wav",
ConversionTask::ToFlac => "flac",
_ => unreachable!(),
};
let out = input.with_extension(ext);
run_cmd(
"ffmpeg.exe",
&["-i", in_str, "-y", out.to_str().unwrap()],
"ffmpeg.exe fehlt im Programmordner!",
)?;
Ok(out)
}
// Switch Musik-Mod (.nus3audio) über FFmpeg -> WAV -> nus3audio.exe
ConversionTask::AudioToNus3Audio => {
let temp_wav = input.with_extension("temp_nus.wav");
let out_nus = input.with_extension("nus3audio");
run_cmd(
"ffmpeg.exe",
&["-i", in_str, "-ar", "48000", "-ac", "2", "-y", temp_wav.to_str().unwrap()],
"ffmpeg.exe fehlt im Programmordner!",
)?;
let res = run_cmd(
"nus3audio.exe",
&["-n", "-w", out_nus.to_str().unwrap(), temp_wav.to_str().unwrap()],
"nus3audio.exe fehlt im Programmordner!",
);
let _ = fs::remove_file(&temp_wav);
res?;
Ok(out_nus)
}
// Bilder (komplett in reinem Rust ohne externe Tools)
ConversionTask::ImageToPng
| ConversionTask::ImageToJpg
| ConversionTask::ImageToWebp
| ConversionTask::ImageToBmp => {
let ext = match task {
ConversionTask::ImageToPng => "png",
ConversionTask::ImageToJpg => "jpg",
ConversionTask::ImageToWebp => "webp",
ConversionTask::ImageToBmp => "bmp",
_ => unreachable!(),
};
let out = input.with_extension(ext);
let img = image::open(input).map_err(|e| format!("Bildfehler: {}", e))?;
img.save(&out)
.map_err(|e| format!("Speicherfehler: {}", e))?;
Ok(out)
}
}
}
fn run_cmd(tool: &str, args: &[&str], missing_msg: &str) -> Result<(), String> {
let status = Command::new(tool)
.args(args)
.status()
.map_err(|_| missing_msg.to_string())?;
if status.success() {
Ok(())
} else {
Err(format!("{} hat einen Fehler gemeldet.", tool))
}
}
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
let hd_sec_sz = 1u64 << header[8];
let wbfs_sec_sz = 1u64 << header[9];
reader
.seek(SeekFrom::Start(hd_sec_sz + 256))
.map_err(|e| e.to_string())?;
let wii_iso_size: u64 = 4_699_979_776;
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
viewport: egui::ViewportBuilder::default().with_inner_size([600.0, 410.0]),
..Default::default()
};
eframe::run_native(
"Universal Konverter",
options,
Box::new(|_cc| Ok(Box::new(UniversalApp::default()))),
)
}
