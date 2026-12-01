//! Effect Editor: make and edit Smash Ultimate effect files and other games' particle files.

use std::path::PathBuf;

use eff_edit::container::Container;
use eff_editor::{EditorApp, Host};

/// File pickers on the desktop.
struct Desktop;

impl Host for Desktop {
    fn pick_open(&mut self) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .add_filter("Effect files", &["eff", "ptcl"])
            .pick_file()
    }

    fn pick_save(&mut self, suggested: &str, container: Container) -> Option<PathBuf> {
        let extension = container.extension();
        rfd::FileDialog::new()
            .set_file_name(suggested)
            .add_filter("Effect file", &[extension])
            .save_file()
            .map(|path| {
                if path.extension().is_none() {
                    path.with_extension(extension)
                } else {
                    path
                }
            })
    }

    fn pick_image(&mut self) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .add_filter("PNG image", &["png"])
            .pick_file()
    }

    fn pick_save_image(&mut self, suggested: &str) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_file_name(suggested)
            .add_filter("PNG image", &["png"])
            .save_file()
    }
}

/// What the editor remembers between runs.
#[derive(serde::Serialize, serde::Deserialize, Default)]
#[serde(default)]
struct Remembered {
    recent: Vec<PathBuf>,
    light: bool,
}

fn remembered_path() -> Option<PathBuf> {
    Some(dirs::config_dir()?.join("effect-editor").join("state.json"))
}

fn load_remembered() -> Remembered {
    remembered_path()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn store_remembered(state: &Remembered) {
    if let Some(path) = remembered_path() {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(bytes) = serde_json::to_vec_pretty(state) {
            let _ = std::fs::write(path, bytes);
        }
    }
}

struct App {
    editor: EditorApp,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if ui.ctx().input(|i| i.viewport().close_requested()) && !self.editor.quit {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.editor.request_quit();
        }
        self.editor.ui(ui);
        let title = match &self.editor.doc {
            Some(doc) => {
                let dirty = if doc.has_unsaved_edits() { " •" } else { "" };
                format!("{}{dirty} — Effect Editor", doc.title())
            }
            None => "Effect Editor".to_string(),
        };
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::Title(title));
        if self.editor.quit {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn on_exit(&mut self) {
        store_remembered(&Remembered {
            recent: self.editor.recent.clone(),
            light: !self.editor.dark,
        });
    }
}

fn main() -> anyhow::Result<()> {
    // RADV can fail silently during wgpu's Linux auto-detection; Vulkan works there.
    #[cfg(target_os = "linux")]
    if std::env::var_os("WGPU_BACKEND").is_none() {
        std::env::set_var("WGPU_BACKEND", "vulkan");
    }
    let open: Option<PathBuf> = std::env::args_os().nth(1).map(PathBuf::from);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("effect-editor")
            .with_title("Effect Editor")
            .with_inner_size([1500.0, 920.0])
            .with_min_inner_size([960.0, 600.0]),
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: egui_wgpu::WgpuConfiguration {
            wgpu_setup: egui_wgpu::WgpuSetup::CreateNew(egui_wgpu::WgpuSetupCreateNew {
                instance_descriptor: wgpu::InstanceDescriptor::new_without_display_handle(),
                display_handle: None,
                power_preference: wgpu::PowerPreference::HighPerformance,
                native_adapter_selector: None,
                device_descriptor: std::sync::Arc::new(eff_preview::scene::device_descriptor),
            }),
            ..Default::default()
        },
        ..Default::default()
    };
    eframe::run_native(
        "Effect Editor",
        options,
        Box::new(move |cc| {
            let remembered = load_remembered();
            let theme = if remembered.light {
                eff_ui::Theme::light()
            } else {
                eff_ui::Theme::dark()
            };
            eff_ui::theme::install(&cc.egui_ctx, &theme);
            if let Some(render_state) = &cc.wgpu_render_state {
                eff_editor::viewport::install(render_state);
            }
            let mut editor = EditorApp::new(Box::new(Desktop));
            editor.recent = remembered.recent;
            editor.dark = !remembered.light;
            if let Some(path) = open {
                editor.open(Some(path));
            }
            Ok(Box::new(App { editor }))
        }),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))
}
