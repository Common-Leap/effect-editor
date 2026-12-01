//! Every widget of the kit on one page. `cargo run -p eff_ui --example gallery`.
//!
//! The snapshot tests include this file and render [`Gallery`] in both themes.

#![allow(dead_code)]

use eff_ui::{
    badge, button, card_frame, choice, colour_rgb, colour_rgba, drag_f32, drag_i64, drag_u64,
    icon_button, icons, primary_button, search_field, status_bar, tabs, text_field, theme,
    timeline, toggle, toggle_button, toolbar, toolbar_separator, tree_row, vec2_field, vec3_field,
    Confirm, EmptyState, Key, KeyframeEditor, Kind, PropertyGrid, Section, Theme, Toasts, TreeRow,
};
use egui::{CentralPanel, Panel, RichText, ScrollArea, Ui};

/// The gallery's state: one value for every widget.
pub struct Gallery {
    pub dark: bool,
    installed: Option<bool>,
    pub query: String,
    pub selected_node: usize,
    pub expanded: [bool; 3],
    pub tab: usize,
    pub rate: f32,
    pub life: i64,
    pub seed: u64,
    pub scale: [f32; 2],
    pub offset: [f32; 3],
    pub visible: bool,
    pub blend: usize,
    pub name: String,
    pub tint: [f32; 4],
    pub glow: [f32; 3],
    pub opacity: Vec<Key<1>>,
    pub colour_keys: Vec<Key<4>>,
    pub velocity: Vec<Key<3>>,
    pub frame: f32,
    pub playing: bool,
    pub looping: bool,
    pub grid: bool,
    pub toasts: Toasts,
    pub confirm_open: bool,
}

impl Default for Gallery {
    fn default() -> Self {
        let mut toasts = Toasts::new().offset(egui::vec2(-16.0, -76.0));
        toasts.ok("Saved p_fire_burst.eff");
        toasts.warn("Texture 12 is missing; drawn as a checkerboard");
        Self {
            dark: true,
            installed: None,
            query: "spark".into(),
            selected_node: 2,
            expanded: [true, true, false],
            tab: 0,
            rate: 12.5,
            life: 40,
            seed: 1234,
            scale: [1.0, 1.0],
            offset: [0.0, 2.5, -1.0],
            visible: true,
            blend: 1,
            name: "Spark trail".into(),
            tint: [1.0, 0.55, 0.12, 0.8],
            glow: [2.4, 1.2, 0.3],
            opacity: vec![
                Key::new(0.0, [0.0]),
                Key::new(0.15, [1.0]),
                Key::new(0.7, [0.8]),
                Key::new(1.0, [0.0]),
            ],
            colour_keys: vec![
                Key::new(0.0, [1.0, 0.9, 0.4, 1.0]),
                Key::new(0.4, [1.0, 0.35, 0.05, 1.0]),
                Key::new(1.0, [0.25, 0.05, 0.6, 0.0]),
            ],
            velocity: vec![
                Key::new(0.0, [0.0, 2.0, 0.5]),
                Key::new(0.5, [0.6, 1.0, -0.4]),
                Key::new(1.0, [1.0, -0.5, 0.0]),
            ],
            frame: 24.0,
            playing: false,
            looping: true,
            grid: true,
            toasts,
            confirm_open: false,
        }
    }
}

impl Gallery {
    /// The gallery in the dark or light theme.
    pub fn new(dark: bool) -> Self {
        Self {
            dark,
            ..Default::default()
        }
    }

    /// Draws the whole page.
    pub fn ui(&mut self, ui: &mut Ui) {
        if self.installed != Some(self.dark) {
            let theme = if self.dark {
                Theme::dark()
            } else {
                Theme::light()
            };
            theme::install(ui.ctx(), &theme);
            self.installed = Some(self.dark);
        }
        let theme = theme::current(ui);

        Panel::top("toolbar").show(ui, |ui| {
            toolbar(ui, |ui| {
                icon_button(ui, icons::FILE_PLUS, "New effect");
                icon_button(ui, icons::FOLDER_OPEN, "Open");
                icon_button(ui, icons::FLOPPY_DISK, "Save");
                icon_button(ui, icons::EXPORT, "Export");
                toolbar_separator(ui);
                icon_button(ui, icons::ARROW_COUNTER_CLOCKWISE, "Undo");
                icon_button(ui, icons::ARROW_CLOCKWISE, "Redo");
                toolbar_separator(ui);
                toggle_button(ui, &mut self.grid, icons::GRID_FOUR, "Show grid");
                icon_button(ui, icons::ARROWS_OUT, "Frame the effect");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (icon, hover) = if self.dark {
                        (icons::SUN, "Light theme")
                    } else {
                        (icons::MOON, "Dark theme")
                    };
                    if icon_button(ui, icon, hover).clicked() {
                        self.dark = !self.dark;
                    }
                    if primary_button(ui, "Export PNG").clicked() {
                        self.toasts.info("Exported frame 24");
                    }
                    if button(ui, "Delete emitter").clicked() {
                        self.confirm_open = true;
                    }
                });
            });
        });

        Panel::bottom("status").show(ui, |ui| {
            status_bar(ui, |ui| {
                ui.label("p_fire_burst.eff");
                ui.label("3 emitters");
                ui.label("41 particles");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    badge(ui, "Edited", Kind::Accent);
                });
            });
        });

        Panel::bottom("timeline").show(ui, |ui| {
            timeline(
                ui,
                &mut self.frame,
                60.0,
                &mut self.playing,
                &mut self.looping,
            );
        });

        Panel::left("outline").default_size(240.0).show(ui, |ui| {
            ui.add_space(8.0);
            search_field(ui, &mut self.query, "Search");
            ui.add_space(4.0);
            // depth, icon, label, expanded child count, badge, dim
            type TreeExample<'a> = (
                usize,
                &'a str,
                &'a str,
                Option<usize>,
                Option<&'a str>,
                bool,
            );
            let rows: [TreeExample; 7] = [
                (0, icons::SPARKLE, "p_fire_burst", Some(0), None, false),
                (1, icons::FLOW_ARROW, "Core flash", None, None, false),
                (
                    1,
                    icons::FLOW_ARROW,
                    "Spark trail",
                    Some(1),
                    Some("2"),
                    false,
                ),
                (2, icons::IMAGE, "spark_soft.bntx", None, None, false),
                (2, icons::CUBE, "trail_ribbon", None, None, false),
                (
                    1,
                    icons::FLOW_ARROW,
                    "Smoke (hidden)",
                    Some(2),
                    Some("4"),
                    true,
                ),
                (0, icons::STACK, "Shared textures", None, Some("12"), false),
            ];
            let mut skip_below: Option<usize> = None;
            for (index, (depth, icon, label, expander, count, dim)) in rows.into_iter().enumerate()
            {
                if let Some(level) = skip_below {
                    if depth > level {
                        continue;
                    }
                    skip_below = None;
                }
                let mut row = TreeRow::new(label)
                    .depth(depth)
                    .icon(icon)
                    .selected(self.selected_node == index)
                    .dim(dim);
                if let Some(e) = expander {
                    row = row.expanded(self.expanded[e]);
                }
                if let Some(count) = count {
                    row = row.badge(count);
                }
                let response = tree_row(ui, row);
                if let (true, Some(e)) = (response.toggled, expander) {
                    self.expanded[e] = !self.expanded[e];
                }
                if response.clicked {
                    self.selected_node = index;
                }
                if expander.is_some_and(|e| !self.expanded[e]) {
                    skip_below = Some(depth);
                }
                response.response.context_menu(|ui| {
                    let _ = ui.button("Rename");
                    let _ = ui.button("Duplicate");
                    let _ = ui.button("Delete");
                });
            }
        });

        Panel::right("inspector")
            .default_size(380.0)
            .show(ui, |ui| {
                ScrollArea::vertical().show(ui, |ui| {
                    ui.add_space(8.0);
                    tabs(ui, &mut self.tab, &["Emitter", "Particle", "Shader"]);
                    ui.add_space(8.0);
                    Section::new("Emission").badge("6").show(ui, |ui| {
                        PropertyGrid::new("emission").show(ui, |grid| {
                            grid.row("Rate").hover("Particles emitted per frame").edit(
                                &mut self.rate,
                                10.0,
                                |ui, v| {
                                    drag_f32(ui, v).range(0.0..=1000.0).suffix("/ frame").show()
                                },
                            );
                            grid.row("Life")
                                .hover("How many frames each particle lives")
                                .edit(&mut self.life, 40, |ui, v| {
                                    drag_i64(ui, v).range(1..=10_000).suffix("frames").show()
                                });
                            grid.row("Seed")
                                .edit(&mut self.seed, 0, |ui, v| drag_u64(ui, v).show());
                            grid.row("Scale")
                                .edit(&mut self.scale, [1.0, 1.0], |ui, v| {
                                    vec2_field(ui, v).name("Scale").show()
                                });
                            grid.row("Offset")
                                .edit(&mut self.offset, [0.0; 3], |ui, v| {
                                    vec3_field(ui, v).name("Offset").show()
                                });
                            grid.row("Visible").edit(&mut self.visible, true, toggle);
                            grid.row("Blend").edit(&mut self.blend, 0, |ui, v| {
                                choice(ui, "blend", v, &["Normal", "Add", "Subtract", "Multiply"])
                            });
                            grid.row("Name").show(|ui| text_field(ui, &mut self.name));
                        });
                    });
                    Section::new("Colour").show(ui, |ui| {
                        PropertyGrid::new("colour").show(ui, |grid| {
                            grid.row("Tint").hover("Multiplies the texture").edit(
                                &mut self.tint,
                                [1.0; 4],
                                colour_rgba,
                            );
                            grid.row("Glow")
                                .hover("Added on top; above 1 is over-bright")
                                .edit(&mut self.glow, [0.0; 3], colour_rgb);
                        });
                    });
                    Section::new("Opacity over life").show(ui, |ui| {
                        KeyframeEditor::new("opacity", &mut self.opacity)
                            .value_range(0.0..=1.0)
                            .height(140.0)
                            .table(false)
                            .show(ui);
                    });
                    Section::new("Colour over life").show(ui, |ui| {
                        KeyframeEditor::new("colour_keys", &mut self.colour_keys)
                            .colour()
                            .height(120.0)
                            .show(ui);
                    });
                    Section::new("Velocity over life")
                        .default_open(false)
                        .show(ui, |ui| {
                            KeyframeEditor::new("velocity", &mut self.velocity).show(ui);
                        });
                });
            });

        CentralPanel::default()
            .frame(egui::Frame::new().fill(theme.page).inner_margin(16))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    badge(ui, "Neutral", Kind::Neutral);
                    badge(ui, "Accent", Kind::Accent);
                    badge(ui, "Warning", Kind::Warn);
                    badge(ui, "Error", Kind::Error);
                    badge(ui, "Ok", Kind::Ok);
                });
                ui.add_space(12.0);
                card_frame(ui).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("Icons").color(theme.dim));
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
                        for (name, icon) in icons::ALL {
                            icon_button(ui, icon, name);
                        }
                    });
                });
                ui.add_space(12.0);
                card_frame(ui).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_height(150.0);
                    if EmptyState::new(icons::SPARKLE, "No emitter selected")
                        .action("Add emitter")
                        .show(ui)
                    {
                        self.toasts.info("Added an emitter");
                    }
                });
            });

        if self.confirm_open {
            match eff_ui::confirm(
                ui.ctx(),
                "delete",
                "Delete Spark trail?",
                "Delete emitter",
                |ui| {
                    ui.label("2 children");
                },
            ) {
                Confirm::Waiting => {}
                Confirm::Yes | Confirm::No => self.confirm_open = false,
            }
        }
        self.toasts.show(ui.ctx());
    }
}

fn main() -> eframe::Result {
    let mut gallery = Gallery::default();
    eframe::run_ui_native(
        "eff_ui gallery",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_inner_size([1180.0, 860.0]),
            ..Default::default()
        },
        move |ui, _frame| gallery.ui(ui),
    )
}
