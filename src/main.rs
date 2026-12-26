// no console window behind the app on Windows
#![cfg_attr(windows, windows_subsystem = "windows")]

mod flow;
mod font;
mod key;
#[cfg(target_os = "linux")]
mod launcher;

use eframe::egui;
use flow::{Art, Layout, Paper, Style, View, LETTERS};
use image::RgbImage;
use std::path::PathBuf;

pub const APP_NAME: &str = "Dotflow Maker";
/// Reverse-DNS id: used for the Wayland app id, the Flatpak and the launcher entry.
pub const APP_ID: &str = "io.github.redbeard1083.DotflowMaker";
pub const ICON_PNG: &[u8] = include_bytes!("../packaging/dotflow-maker.png");

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let shot = args
        .iter()
        .position(|a| a == "--screenshot")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from);

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(APP_NAME)
        .with_inner_size([1280.0, 820.0])
        .with_min_inner_size([900.0, 600.0])
        .with_app_id(APP_ID);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(ICON_PNG) {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }
    // a picture given on the command line (e.g. "Open with Dotflow Maker") is opened right away
    let open_file = args
        .iter()
        .skip(1)
        .enumerate()
        .find(|(i, a)| !a.starts_with("--") && (*i == 0 || args[*i] != "--screenshot"))
        .map(|(_, a)| PathBuf::from(a));
    if shot.is_some() {
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions {
        viewport,
        run_and_return: false,
        ..Default::default()
    };
    #[cfg(target_os = "macos")]
    if shot.is_some() {
        options.event_loop_builder = Some(Box::new(|b| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            b.with_activate_ignoring_other_apps(false);
        }));
    }
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |_cc| {
            let shot_mode = shot.is_some();
            let mut app = FlowApp::new(shot);
            // from the AppImage, add the app to the launcher the first time it runs
            #[cfg(target_os = "linux")]
            if !shot_mode && launcher::running_from_appimage() && !launcher::is_installed() {
                if let Ok(msg) = launcher::install() {
                    app.status = msg;
                }
            }
            let _ = shot_mode;
            if let Some(p) = open_file {
                app.load(&p);
            }
            Ok(Box::new(app))
        }),
    )
}

/// A friendly built-in picture so there's something to see before an image is opened.
pub fn sample_image() -> RgbImage {
    let (w, h) = (480u32, 360u32);
    RgbImage::from_fn(w, h, |x, y| {
        let (fx, fy) = (x as f32, y as f32);
        // sun
        let (sx, sy) = (360.0, 90.0);
        if ((fx - sx).powi(2) + (fy - sy).powi(2)).sqrt() < 48.0 {
            return image::Rgb([250, 205, 40]);
        }
        // flower
        if ((fx - 250.0).powi(2) + (fy - 300.0).powi(2)).sqrt() < 26.0 {
            return image::Rgb([220, 50, 70]);
        }
        // hills
        let hill1 = 250.0 + 30.0 * (fx / 70.0).sin();
        let hill2 = 290.0 + 22.0 * (fx / 45.0 + 1.3).sin();
        if fy > hill2 {
            return image::Rgb([40, 120, 50]);
        }
        if fy > hill1 {
            return image::Rgb([110, 185, 80]);
        }
        // tree
        let (tx, ty) = (120.0, 170.0);
        if (fx - tx).abs() < 16.0 && fy > ty && fy < hill1 + 10.0 {
            return image::Rgb([110, 70, 40]);
        }
        if ((fx - tx).powi(2) + ((fy - ty) * 1.2).powi(2)).sqrt() < 50.0 {
            return image::Rgb([40, 120, 50]);
        }
        // sky
        let _ = h;
        image::Rgb([135, 195, 245])
    })
}

struct FlowApp {
    source: RgbImage,
    source_name: String,
    num_colors: usize,
    columns: u32,
    cleanup: u32,
    layout: Layout,
    fill_gaps: bool,
    /// Small (gap-filling) letters as a share of full size.
    small: f32,
    /// Turn wide pictures sideways so they fill an upright page.
    rotate: bool,
    blend: f32,
    boost: f32,
    style: Style,
    paper: Paper,
    zoom: f32,

    art: Art,
    palette: Vec<[u8; 3]>,
    /// Color names shown in the printed key; `named_by_hand` marks ones the person typed.
    names: Vec<String>,
    named_by_hand: Vec<bool>,
    texture: Option<egui::TextureHandle>,
    dirty_prep: bool,
    dirty_palette: bool,
    dirty_layout: bool,
    dirty_tex: bool,
    status: String,

    shot: Option<PathBuf>,
    frame: u32,
    shot_requested: bool,
    shot_image: std::sync::Arc<std::sync::Mutex<Option<std::sync::Arc<egui::ColorImage>>>>,
}

impl FlowApp {
    fn new(shot: Option<PathBuf>) -> Self {
        let source = sample_image();
        let columns = 60;
        let art = Art::prepare(&flow::upright(&source, true), columns, 1.0);
        Self {
            source,
            source_name: "Sample picture".into(),
            num_colors: 6,
            columns,
            cleanup: 1,
            layout: Layout::Flow,
            fill_gaps: true,
            small: flow::SMALL,
            rotate: true,
            blend: 0.75,
            boost: 1.0,
            style: Style {
                size: 0.62,
                bold: 0.10,
                ink: 70,
                guides: false,
                view: View::Letters,
            },
            paper: Paper::Letter,
            zoom: 1.0,
            art,
            palette: Vec::new(),
            names: Vec::new(),
            named_by_hand: Vec::new(),
            texture: None,
            dirty_prep: false,
            dirty_palette: true,
            dirty_layout: true,
            dirty_tex: true,
            status: "Open a picture to begin, or try the sample.".into(),
            shot,
            frame: 0,
            shot_requested: false,
            shot_image: Default::default(),
        }
    }

    fn set_source(&mut self, img: RgbImage, name: String) {
        self.source = img;
        self.source_name = name;
        self.dirty_prep = true;
    }

    fn load(&mut self, path: &std::path::Path) {
        match image::open(path) {
            Ok(img) => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                self.status = format!("Opened {name}");
                self.set_source(img.to_rgb8(), name);
            }
            Err(e) => self.status = format!("Couldn't open that picture: {e}"),
        }
    }

    fn refresh(&mut self, ctx: &egui::Context) {
        // wait until a slider is let go before redoing the heavy work
        if ctx.input(|i| i.pointer.any_down()) && self.texture.is_some() {
            return;
        }
        if self.dirty_prep {
            self.art = Art::prepare(&flow::upright(&self.source, self.rotate), self.columns, self.boost);
            self.dirty_prep = false;
            self.dirty_palette = true;
        }
        if self.dirty_palette {
            self.palette = flow::pick_palette(&self.art.lab, self.num_colors);
            self.named_by_hand = vec![false; self.palette.len()];
            self.auto_names();
            self.dirty_palette = false;
            self.dirty_layout = true;
        }
        if self.dirty_layout {
            self.art.apply(&self.palette, self.cleanup, self.layout, self.fill_gaps, self.blend, self.small);
            self.dirty_layout = false;
            self.dirty_tex = true;
        }
        if self.dirty_tex || self.texture.is_none() {
            // preview the whole printed page, color key included
            let img = flow::render_page(&self.art, &self.palette, &self.names, &self.style, self.paper);
            let ci = egui::ColorImage::from_rgba_unmultiplied(
                [img.width() as usize, img.height() as usize],
                img.as_raw(),
            );
            match &mut self.texture {
                Some(t) => t.set(ci, egui::TextureOptions::LINEAR),
                None => self.texture = Some(ctx.load_texture("sheet", ci, egui::TextureOptions::LINEAR)),
            }
            self.dirty_tex = false;
        }
    }

    fn save(&mut self, finished: bool) {
        let name = if finished { "dotflow-finished.png" } else { "dotflow-sheet.png" };
        let Some(mut path) = rfd::FileDialog::new()
            .add_filter("PNG picture", &["png"])
            .set_file_name(name)
            .save_file()
        else {
            return;
        };
        if path.extension().is_none() {
            path.set_extension("png");
        }
        let mut st = self.style;
        if finished {
            st.view = View::Finished;
        } else if st.view == View::Finished {
            st.view = View::Letters;
        }
        let img = flow::render_page(&self.art, &self.palette, &self.names, &st, self.paper);
        self.status = match img.save_with_format(&path, image::ImageFormat::Png) {
            Ok(_) if finished => format!("Saved the finished look ({} × {} px at 300 DPI)", img.width(), img.height()),
            Ok(_) => format!("Saved the printable sheet ({} × {} px at 300 DPI)", img.width(), img.height()),
            Err(e) => format!("Couldn't save: {e}"),
        };
    }

    /// Fill in plain color names ("LIGHT BLUE") for every color the person hasn't renamed.
    fn auto_names(&mut self) {
        self.names.resize(self.palette.len(), String::new());
        self.named_by_hand.resize(self.palette.len(), false);
        let auto = key::palette_names(&self.palette);
        for i in 0..self.palette.len() {
            if !self.named_by_hand[i] {
                self.names[i] = auto[i].clone();
            }
        }
    }

    fn controls(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.heading(APP_NAME);
        ui.label(egui::RichText::new("Turn a picture into a color-by-letter sheet").weak());
        ui.add_space(8.0);

        section(ui, "1  Picture");
        ui.horizontal(|ui| {
            if ui.button("📂 Open picture…").clicked() {
                if let Some(p) = rfd::FileDialog::new()
                    .add_filter("Pictures", &["png", "jpg", "jpeg", "bmp", "gif", "webp"])
                    .pick_file()
                {
                    self.load(&p);
                }
            }
            if ui.button("Sample").clicked() {
                self.set_source(sample_image(), "Sample picture".into());
            }
        });
        ui.label(
            egui::RichText::new(format!(
                "{}  ({} × {})",
                self.source_name,
                self.source.width(),
                self.source.height()
            ))
            .small()
            .weak(),
        );
        ui.label(egui::RichText::new("Tip: you can also drop a picture onto the window.").small().weak());
        if ui
            .checkbox(&mut self.rotate, "turn wide pictures to fit the page")
            .on_hover_text("A landscape picture is turned a quarter turn so it fills an upright Letter/A4 page.")
            .changed()
        {
            self.dirty_prep = true;
        }

        section(ui, "2  Layout & colors");
        ui.horizontal(|ui| {
            ui.label("Letters:");
            let before = self.layout;
            ui.selectable_value(&mut self.layout, Layout::Flow, "Flowing contours");
            ui.selectable_value(&mut self.layout, Layout::Grid, "Straight grid");
            if before != self.layout {
                self.dirty_layout = true;
            }
        });
        if self.layout == Layout::Flow
            && ui
                .checkbox(&mut self.fill_gaps, "fill gaps with smaller letters")
                .changed()
        {
            self.dirty_layout = true;
        }
        if self.layout == Layout::Flow && self.fill_gaps {
            let mut small_pct = self.small * 100.0;
            if ui
                .add(
                    egui::Slider::new(&mut small_pct, 50.0..=90.0)
                        .step_by(5.0)
                        .text("small letter size")
                        .suffix(" %"),
                )
                .on_hover_text(
                    "Size of the small gap-filling letters compared with the big ones. Bigger is easier to read, but fewer gaps fit one, so a few more white spots stay empty.",
                )
                .changed()
            {
                self.small = small_pct / 100.0;
                self.dirty_layout = true;
            }
        }
        if ui
            .add(egui::Slider::new(&mut self.columns, 10..=75).text("letters across"))
            .changed()
        {
            self.dirty_prep = true;
        }
        ui.label(
            egui::RichText::new(format!("{} letters in total", self.art.dots.len()))
                .small()
                .weak(),
        );
        if ui
            .add(egui::Slider::new(&mut self.num_colors, 2..=8).text("colors"))
            .changed()
        {
            self.dirty_palette = true;
        }
        let mut blend_pct = self.blend * 100.0;
        if ui
            .add(egui::Slider::new(&mut blend_pct, 0.0..=100.0).text("mix colors in fades").suffix(" %"))
            .on_hover_text("Where the picture fades from one color to another, mixes dots of both so your eye blends them.")
            .changed()
        {
            self.blend = blend_pct / 100.0;
            self.dirty_layout = true;
        }
        if ui
            .add(egui::Slider::new(&mut self.boost, 0.0..=2.0).text("color boost"))
            .on_hover_text("Stronger light/dark contrast and more vivid colors.")
            .changed()
        {
            self.dirty_prep = true;
        }
        if ui
            .add(egui::Slider::new(&mut self.cleanup, 0..=3).text("smooth shapes"))
            .on_hover_text("Merges small specks into the area around them, giving cleaner shapes.")
            .changed()
        {
            self.dirty_layout = true;
        }

        ui.add_space(4.0);
        ui.label("Color key — click a color to match your marker, and name it for the printed key:");
        let counts = self.art.counts();
        let mut edited = false;
        let mut renamed = false;
        self.names.resize(self.palette.len(), String::new());
        self.named_by_hand.resize(self.palette.len(), false);
        for (i, col) in self.palette.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(LETTERS[i].to_string()).strong().size(18.0).monospace());
                if ui.color_edit_button_srgb(col).changed() {
                    edited = true;
                }
                if ui
                    .add_sized(
                        [150.0, 20.0],
                        egui::TextEdit::singleline(&mut self.names[i]).hint_text("color name"),
                    )
                    .changed()
                {
                    self.named_by_hand[i] = true;
                    renamed = true;
                }
                ui.label(egui::RichText::new(format!("{} dots", counts[i])).weak().small());
            });
        }
        if edited {
            self.auto_names();
            self.dirty_layout = true;
        }
        if renamed {
            self.dirty_tex = true;
        }
        if ui.button("↺ Pick colors from the picture again").clicked() {
            self.dirty_palette = true;
        }

        section(ui, "3  Letters");
        let mut changed = false;
        let mut bold_pct = self.style.bold * 100.0;
        changed |= ui
            .add(egui::Slider::new(&mut bold_pct, 3.0..=30.0).step_by(0.5).text("boldness").suffix(" %"))
            .on_hover_text("How thick each letter's lines are. Thinner lines are easier for markers to cover.")
            .changed();
        self.style.bold = bold_pct / 100.0;
        let mut size_pct = self.style.size * 100.0;
        changed |= ui
            .add(egui::Slider::new(&mut size_pct, 30.0..=95.0).text("letter size").suffix(" %"))
            .changed();
        self.style.size = size_pct / 100.0;
        changed |= ui.checkbox(&mut self.style.guides, "light circle around each letter").changed();
        if changed {
            self.dirty_tex = true;
        }

        section(ui, "4  Print");
        // final gray level of the printed letter grid (the color key stays solid black)
        let mut gray_pct = (255.0 - self.style.ink as f32) / 255.0 * 100.0;
        if ui
            .add(
                egui::Slider::new(&mut gray_pct, 5.0..=100.0)
                    .step_by(1.0)
                    .text("letter gray when printed")
                    .suffix(" %"),
            )
            .on_hover_text(
                "How dark the letters in the grid print: 100% is black, lower is a lighter gray that markers cover more easily. The color key at the top always prints solid black.",
            )
            .changed()
        {
            self.style.ink = (255.0 - gray_pct / 100.0 * 255.0).round().clamp(0.0, 255.0) as u8;
            self.dirty_tex = true;
        }
        ui.horizontal(|ui| {
            ui.label("Paper:");
            let before = self.paper;
            ui.selectable_value(&mut self.paper, Paper::Letter, "Letter");
            ui.selectable_value(&mut self.paper, Paper::A4, "A4");
            if before != self.paper {
                self.dirty_tex = true;
            }
        });
        let lay = flow::page_layout(&self.art, self.paper);
        let mm = lay.cell / flow::DPI * 25.4;
        egui::Frame::new()
            .fill(ui.visuals().extreme_bg_color)
            .corner_radius(6.0)
            .inner_margin(8.0)
            .show(ui, |ui| {
                ui.label(format!("Large dots on paper: {:.1} mm wide", mm));
                if self.layout == Layout::Flow && self.fill_gaps {
                    ui.label(format!("Small dots: {:.1} mm wide", mm * self.small));
                }
                ui.label(format!("Letter lines: {:.2} mm thick", mm * self.style.bold));
                ui.label(
                    egui::RichText::new("Pick a dot size close to your marker tip; fewer letters across makes bigger dots.")
                        .small()
                        .weak(),
                );
            });
        ui.add_space(4.0);
        if ui
            .add_sized([ui.available_width(), 32.0], egui::Button::new("🖨  Save letter sheet to print (PNG)…"))
            .clicked()
        {
            self.save(false);
        }
        if ui
            .add_sized([ui.available_width(), 28.0], egui::Button::new("🎨  Save finished look to print (PNG)…"))
            .on_hover_text("The finished picture with colored dots and a filled-in color key, as a full printable page.")
            .clicked()
        {
            self.save(true);
        }
        ui.add_space(6.0);
        #[cfg(target_os = "linux")]
        if launcher::managed_elsewhere() {
            // Flatpak puts the app in the launcher itself
        } else if launcher::is_installed() {
            if ui.small_button("Remove from app launcher").clicked() {
                self.status = launcher::uninstall().unwrap_or_else(|e| format!("Couldn't remove: {e}"));
            }
        } else if ui.small_button("Add Dotflow Maker to my app launcher").clicked() {
            self.status = launcher::install().unwrap_or_else(|e| format!("Couldn't add: {e}"));
        }
        ui.add_space(8.0);
        ui.label(egui::RichText::new(&self.status).small());
    }
}

fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(10.0);
    ui.separator();
    ui.label(egui::RichText::new(title).strong().size(15.0));
    ui.add_space(2.0);
}

impl eframe::App for FlowApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        // dropped files
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if let Some(p) = dropped.first() {
            self.load(p);
        }

        egui::Panel::left("controls")
            .resizable(false)
            .exact_size(330.0)
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.controls(ui));
            });

        self.refresh(&ctx);

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(egui::Color32::from_gray(58)).inner_margin(12.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let mut v = self.style.view;
                    ui.selectable_value(&mut v, View::Letters, "Letters (print)");
                    ui.selectable_value(&mut v, View::Hint, "Letters + color hint");
                    ui.selectable_value(&mut v, View::Finished, "Finished look");
                    if v != self.style.view {
                        self.style.view = v;
                        self.dirty_tex = true;
                    }
                    ui.separator();
                    ui.label("Zoom");
                    ui.add(egui::Slider::new(&mut self.zoom, 0.5..=6.0).logarithmic(true).show_value(false));
                    if ui.button("Fit").clicked() {
                        self.zoom = 1.0;
                    }
                });
                ui.add_space(8.0);
                if let Some(tex) = &self.texture {
                    let avail = ui.available_size();
                    let ts = tex.size_vec2();
                    let fit = (avail.x / ts.x).min(avail.y / ts.y);
                    let size = ts * fit * self.zoom;
                    egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                        let pad_x = ((avail.x - size.x) / 2.0).max(0.0);
                        let pad_y = ((avail.y - size.y) / 2.0).max(0.0);
                        ui.add_space(pad_y);
                        ui.horizontal(|ui| {
                            ui.add_space(pad_x);
                            ui.add(egui::Image::new((tex.id(), size)));
                        });
                    });
                }
            });

        // --screenshot support
        if let Some(path) = self.shot.clone() {
            self.frame += 1;
            ctx.request_repaint();
            if self.frame >= 120 && !self.shot_requested {
                self.shot_requested = true;
                let slot = self.shot_image.clone();
                let c2 = ctx.clone();
                ctx.request_screenshot(move |img| {
                    *slot.lock().unwrap() = Some(img);
                    c2.request_repaint();
                });
            }
            let img = self.shot_image.lock().unwrap().take();
            if let Some(img) = img {
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let [w, h] = img.size;
                let raw: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
                if let Some(buf) = image::RgbaImage::from_raw(w as u32, h as u32, raw) {
                    let _ = buf.save(&path);
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(img: &RgbImage, out: &str) {
        let mut art = Art::prepare(&flow::upright(img, true), 60, 1.0);
        let pal = flow::pick_palette(&art.lab, 6);
        art.apply(&pal, 1, Layout::Flow, true, 0.75, flow::SMALL);
        println!("{out}: palette {:?} counts {:?} dots {}", pal, art.counts(), art.dots.len());
        // colors used in bottom half
        let mut bottom = [0usize; 8];
        for d in &art.dots {
            if d.y > art.wh as f32 / 2.0 {
                bottom[d.label as usize] += 1;
            }
        }
        println!("  bottom half counts {:?}", bottom);
        for (c, n) in pal.iter().zip(crate::key::palette_names(&pal)) {
            println!("  {:?} -> {} (lab {:?})", c, n, flow::rgb_to_lab(*c));
        }
        let st = Style { size: 0.62, bold: 0.10, ink: 170, guides: false, view: View::Letters };
        std::fs::create_dir_all("shots").unwrap();
        let names: Vec<String> = crate::key::palette_names(&pal);
        let page = flow::render_page(&art, &pal, &names, &st, Paper::Letter);
        image::imageops::resize(&page, page.width() / 2, page.height() / 2, image::imageops::FilterType::Triangle)
            .save(format!("shots/{out}_letters.png"))
            .unwrap();
        let st = Style { view: View::Finished, ..st };
        let page = flow::render_page(&art, &pal, &names, &st, Paper::Letter);
        image::imageops::resize(&page, page.width() / 3, page.height() / 3, image::imageops::FilterType::Triangle)
            .save(format!("shots/{out}_finished.png"))
            .unwrap();
    }

    #[test]
    fn sample_page() {
        run(&sample_image(), "sample");
    }

    #[test]
    fn test_png() {
        let p = "../reference/test.png";
        if let Ok(img) = image::open(p) {
            run(&img.to_rgb8(), "testpng");
        }
    }

    #[test]
    fn unicorn() {
        let p = "../reference/6a3970f5f32b289f72d28e29_1627894475_PS60490-8.jpg";
        if let Ok(img) = image::open(p) {
            run(&img.to_rgb8(), "unicorn");
        }
    }
}
