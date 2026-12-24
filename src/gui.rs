//! Desktop GUI for the Persona Traffic Generator.

use crate::config::ConfigManager;
use crate::helpers::open_folder;
use crate::models::{
    category_display, AppState, BehaviorIntensity, FeatureFlags, PrivateApp, RunMode,
    RuntimeStatus, SITE_CATEGORIES,
};
use crate::session::RunSession;
use eframe::egui;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

pub fn run_gui(config: ConfigManager) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1200.0, 820.0])
            .with_min_inner_size([1000.0, 700.0])
            .with_title("Zscaler Lab — Persona Traffic Generator  v2.0"),
        ..Default::default()
    };
    eframe::run_native(
        "Zscaler Lab — Persona Traffic Generator  v2.0",
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::light());
            Ok(Box::new(TrafficGeneratorApp::new(config)))
        }),
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Run,
    Apps,
    Import,
    Status,
}

struct AppForm {
    enabled: bool,
    name: String,
    fqdn: String,
    port: String,
    path: String,
    title: String,
    selector: String,
    weight: String,
    personas: HashMap<String, bool>,
}

impl AppForm {
    fn new(persona_names: &[String]) -> Self {
        let mut personas = HashMap::new();
        for name in persona_names {
            personas.insert(name.clone(), false);
        }
        Self {
            enabled: true,
            name: String::new(),
            fqdn: String::new(),
            port: "443".into(),
            path: "/".into(),
            title: String::new(),
            selector: "body".into(),
            weight: "10".into(),
            personas,
        }
    }

    fn clear(&mut self) {
        self.enabled = true;
        self.name.clear();
        self.fqdn.clear();
        self.port = "443".into();
        self.path = "/".into();
        self.title.clear();
        self.selector = "body".into();
        self.weight = "10".into();
        for value in self.personas.values_mut() {
            *value = false;
        }
    }
}

struct TrafficGeneratorApp {
    config: ConfigManager,
    tab: Tab,
    persona_name: String,
    mode: RunMode,
    intensity: BehaviorIntensity,
    flag_ai: bool,
    flag_geo: bool,
    flag_tls: bool,
    flag_phish: bool,
    flag_malware: bool,
    flag_private: bool,
    quick_status: String,
    session_status: Option<Arc<Mutex<RuntimeStatus>>>,
    session_state: Option<Arc<crate::state::StateMachine>>,
    stop_flag: Option<Arc<AtomicBool>>,
    worker: Option<JoinHandle<()>>,
    running: bool,
    selected_app: Option<usize>,
    editing_app_idx: Option<usize>,
    form: AppForm,
    form_status: String,
    import_persona: String,
    import_category: String,
    import_file: String,
    import_status: String,
    preview_headers: Vec<String>,
    preview_rows: Vec<Vec<String>>,
    status_view: RuntimeStatus,
}

impl TrafficGeneratorApp {
    fn new(config: ConfigManager) -> Self {
        let names = config.persona_names();
        let first = names.first().cloned().unwrap_or_default();
        Self {
            form: AppForm::new(&names),
            persona_name: first.clone(),
            import_persona: first,
            import_category: SITE_CATEGORIES[0].to_string(),
            tab: Tab::Run,
            mode: RunMode::MixedRealistic,
            intensity: BehaviorIntensity::Medium,
            flag_ai: true,
            flag_geo: true,
            flag_tls: true,
            flag_phish: true,
            flag_malware: true,
            flag_private: true,
            quick_status: "Idle — select a persona and click Start".into(),
            session_status: None,
            session_state: None,
            stop_flag: None,
            worker: None,
            running: false,
            selected_app: None,
            editing_app_idx: None,
            form_status: String::new(),
            import_file: String::new(),
            import_status: String::new(),
            preview_headers: Vec::new(),
            preview_rows: Vec::new(),
            status_view: RuntimeStatus::default(),
            config,
        }
    }

    fn poll_worker(&mut self) {
        if let Some(status) = &self.session_status {
            self.status_view = status.lock().clone();
            self.quick_status = format!(
                "{} -- {} | Actions: {}  Blocked: {}  Elapsed: {:.0}s",
                self.status_view.state.as_str(),
                self.status_view.persona_name,
                self.status_view.actions_completed,
                self.status_view.blocked_count,
                self.status_view.elapsed_seconds
            );
        }
        if let Some(handle) = &self.worker {
            if handle.is_finished() {
                self.running = false;
                if let Some(handle) = self.worker.take() {
                    let _ = handle.join();
                }
            }
        }
        if matches!(
            self.status_view.state,
            AppState::Stopped | AppState::Error | AppState::Idle
        ) && self.worker.is_none()
        {
            self.running = false;
        }
    }

    fn start_enabled(&self) -> bool {
        !self.persona_name.is_empty() && !self.running
    }

    fn on_start(&mut self) {
        let Some(persona) = self.config.get_persona(&self.persona_name).cloned() else {
            rfd_error("Select a valid persona.");
            return;
        };
        let flags = FeatureFlags {
            enable_ai_tests: self.flag_ai,
            enable_restricted_geo_tests: self.flag_geo,
            enable_tls_tests: self.flag_tls,
            enable_phish_tests: self.flag_phish,
            enable_malware_tests: self.flag_malware,
            enable_private_app_tests: self.flag_private,
        };
        let session = RunSession::new(
            persona.clone(),
            self.mode,
            self.intensity,
            flags,
            self.config.private_apps.clone(),
            &self.config,
        );
        self.session_status = Some(session.status.clone());
        self.session_state = Some(session.sm.clone());
        self.stop_flag = Some(session.stop_flag());
        self.running = true;
        self.quick_status = format!(
            "Running -- {} / {} / {}",
            persona.display_name,
            self.mode.as_str(),
            self.intensity.as_str()
        );
        self.worker = Some(std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .expect("tokio runtime");
            runtime.block_on(session.run());
        }));
    }

    fn on_stop(&mut self) {
        if let Some(flag) = &self.stop_flag {
            flag.store(true, Ordering::SeqCst);
        }
        self.quick_status = "Stopping...".into();
    }

    fn on_reset(&mut self) {
        if self.running {
            rfd_warn("Stop the session first.");
            return;
        }
        self.session_status = None;
        self.session_state = None;
        self.stop_flag = None;
        self.status_view = RuntimeStatus::default();
        self.quick_status = "Idle -- select a persona and click Start".into();
    }

    fn ui_run(&mut self, ui: &mut egui::Ui) {
        ui.columns(2, |cols| {
            cols[0].group(|ui| {
                ui.set_min_width(360.0);
                ui.heading("Run Configuration");
                egui::Grid::new("run_cfg").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    ui.label("Persona:");
                    egui::ComboBox::from_id_salt("persona")
                        .width(220.0)
                        .selected_text(&self.persona_name)
                        .show_ui(ui, |ui| {
                            for name in self.config.persona_names() {
                                ui.selectable_value(&mut self.persona_name, name.clone(), &name);
                            }
                        });
                    ui.end_row();
                    ui.label("Run Mode:");
                    egui::ComboBox::from_id_salt("mode")
                        .width(220.0)
                        .selected_text(self.mode.as_str())
                        .show_ui(ui, |ui| {
                            for mode in RunMode::ALL {
                                ui.selectable_value(&mut self.mode, mode, mode.as_str());
                            }
                        });
                    ui.end_row();
                    ui.label("Intensity:");
                    egui::ComboBox::from_id_salt("intensity")
                        .width(220.0)
                        .selected_text(self.intensity.as_str())
                        .show_ui(ui, |ui| {
                            for intensity in BehaviorIntensity::ALL {
                                ui.selectable_value(
                                    &mut self.intensity,
                                    intensity,
                                    intensity.as_str(),
                                );
                            }
                        });
                    ui.end_row();
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(self.start_enabled(), egui::Button::new("▶  Start"))
                        .clicked()
                    {
                        self.on_start();
                    }
                    if ui
                        .add_enabled(self.running, egui::Button::new("■  Stop"))
                        .clicked()
                    {
                        self.on_stop();
                    }
                    if ui.button("Reset Stats").clicked() {
                        self.on_reset();
                    }
                });
            });

            cols[1].group(|ui| {
                ui.set_min_width(280.0);
                ui.heading("Feature Toggles");
                ui.checkbox(&mut self.flag_ai, "Enable AI tests");
                ui.checkbox(&mut self.flag_geo, "Enable Restricted Geo tests");
                ui.checkbox(&mut self.flag_tls, "Enable TLS tests");
                ui.checkbox(&mut self.flag_phish, "Enable Phishing simulation");
                ui.checkbox(&mut self.flag_malware, "Enable Malware tests");
                ui.checkbox(&mut self.flag_private, "Enable Private App tests");
            });
        });

        ui.add_space(12.0);
        ui.group(|ui| {
            ui.heading("Quick Status");
            ui.label(&self.quick_status);
        });
    }

    fn ui_apps(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical()
            .max_height(220.0)
            .show(ui, |ui| {
                egui::Grid::new("apps_tree")
                    .striped(true)
                    .num_columns(9)
                    .show(ui, |ui| {
                        for heading in [
                            "Enabled", "Name", "Fqdn", "Port", "Path", "Title", "Selector",
                            "Personas", "Weight",
                        ] {
                            ui.strong(heading);
                        }
                        ui.end_row();
                        let apps = self.config.private_apps.clone();
                        for (idx, app) in apps.iter().enumerate() {
                            let selected = self.selected_app == Some(idx);
                            if ui
                                .selectable_label(selected, if app.enabled { "Y" } else { "N" })
                                .clicked()
                            {
                                self.selected_app = Some(idx);
                            }
                            if ui.selectable_label(selected, &app.name).double_clicked() {
                                self.load_app_into_form(idx);
                            }
                            ui.label(&app.fqdn);
                            ui.label(app.port.to_string());
                            ui.label(&app.landing_path);
                            ui.label(&app.expected_title_substring);
                            ui.label(&app.expected_selector);
                            ui.label(app.allowed_personas.join(", "));
                            ui.label(app.weight.to_string());
                            ui.end_row();
                        }
                    });
            });

        ui.horizontal(|ui| {
            if ui.button("New App").clicked() {
                self.form.clear();
                self.editing_app_idx = None;
                self.form.name = "New App".into();
                self.form.fqdn = "app.lab.local".into();
                self.form_status = "Fill in the fields and click Save App".into();
            }
            if ui.button("Delete Selected").clicked() {
                if let Some(idx) = self.selected_app {
                    if idx < self.config.private_apps.len() {
                        let removed = self.config.private_apps.remove(idx);
                        self.selected_app = None;
                        self.form.clear();
                        self.editing_app_idx = None;
                        self.form_status = format!("Deleted: {}", removed.name);
                    }
                }
            }
            if ui.button("Save All to Disk").clicked() {
                match self.config.save_private_apps() {
                    Ok(()) => rfd_info(&format!(
                        "Saved {} private apps to disk.",
                        self.config.private_apps.len()
                    )),
                    Err(exc) => rfd_error(&format!("Save failed: {exc}")),
                }
            }
            if ui.button("Reload from Disk").clicked() {
                self.config.load_private_apps();
                self.form.clear();
                self.editing_app_idx = None;
                rfd_info(&format!(
                    "Loaded {} private apps from disk.",
                    self.config.private_apps.len()
                ));
            }
        });

        ui.group(|ui| {
            ui.heading("App Editor  (double-click a row above to edit, or click New App)");
            ui.horizontal(|ui| {
                ui.label("Enabled:");
                ui.checkbox(&mut self.form.enabled, "");
                ui.label("Name:");
                ui.add_sized([180.0, 22.0], egui::TextEdit::singleline(&mut self.form.name));
                ui.label("FQDN:");
                ui.add_sized([220.0, 22.0], egui::TextEdit::singleline(&mut self.form.fqdn));
                ui.label("Port:");
                ui.add_sized([60.0, 22.0], egui::TextEdit::singleline(&mut self.form.port));
            });
            ui.horizontal(|ui| {
                ui.label("Path:");
                ui.add_sized([120.0, 22.0], egui::TextEdit::singleline(&mut self.form.path));
                ui.label("Expected Title:");
                ui.add_sized([180.0, 22.0], egui::TextEdit::singleline(&mut self.form.title));
                ui.label("Selector:");
                ui.add_sized([120.0, 22.0], egui::TextEdit::singleline(&mut self.form.selector));
                ui.label("Weight:");
                ui.add_sized([60.0, 22.0], egui::TextEdit::singleline(&mut self.form.weight));
            });
            ui.label("Allowed Personas:");
            ui.horizontal_wrapped(|ui| {
                let names = self.config.persona_names();
                for name in names {
                    let display = self
                        .config
                        .get_persona(&name)
                        .map(|p| p.display_name.clone())
                        .unwrap_or_else(|| name.clone());
                    let entry = self.form.personas.entry(name).or_insert(false);
                    ui.checkbox(entry, display);
                }
            });
            ui.horizontal(|ui| {
                let label = if self.editing_app_idx.is_some() {
                    "Update App"
                } else {
                    "Save App"
                };
                if ui.button(label).clicked() {
                    self.save_app_from_form();
                }
                if ui.button("Clear Form").clicked() {
                    self.form.clear();
                    self.editing_app_idx = None;
                    self.form_status.clear();
                }
                ui.colored_label(egui::Color32::GREEN, &self.form_status);
            });
        });
    }

    fn load_app_into_form(&mut self, idx: usize) {
        if let Some(app) = self.config.private_apps.get(idx).cloned() {
            self.editing_app_idx = Some(idx);
            self.selected_app = Some(idx);
            self.form.enabled = app.enabled;
            self.form.name = app.name.clone();
            self.form.fqdn = app.fqdn.clone();
            self.form.port = app.port.to_string();
            self.form.path = app.landing_path.clone();
            self.form.title = app.expected_title_substring.clone();
            self.form.selector = app.expected_selector.clone();
            self.form.weight = app.weight.to_string();
            for (name, value) in self.form.personas.iter_mut() {
                *value = app.allowed_personas.iter().any(|p| p == name);
            }
            self.form_status = format!("Editing: {} (index {idx})", app.name);
        }
    }

    fn save_app_from_form(&mut self) {
        let name = self.form.name.trim().to_string();
        let fqdn = self.form.fqdn.trim().to_string();
        if name.is_empty() {
            rfd_error("Name is required.");
            return;
        }
        if fqdn.is_empty() {
            rfd_error("FQDN is required.");
            return;
        }
        let port: u16 = match self.form.port.trim().parse() {
            Ok(p) if (1..=65535).contains(&p) => p,
            _ => {
                rfd_error("Port must be a number between 1 and 65535.");
                return;
            }
        };
        let weight = self.form.weight.trim().parse().unwrap_or(10);
        let allowed: Vec<String> = self
            .form
            .personas
            .iter()
            .filter(|(_, v)| **v)
            .map(|(k, _)| k.clone())
            .collect();
        let app = PrivateApp {
            enabled: self.form.enabled,
            name: name.clone(),
            fqdn,
            port,
            landing_path: {
                let path = self.form.path.trim();
                if path.is_empty() {
                    "/".into()
                } else {
                    path.to_string()
                }
            },
            expected_title_substring: self.form.title.trim().to_string(),
            expected_selector: {
                let sel = self.form.selector.trim();
                if sel.is_empty() {
                    "body".into()
                } else {
                    sel.to_string()
                }
            },
            allowed_personas: allowed,
            weight,
        };
        if let Some(idx) = self.editing_app_idx {
            if idx < self.config.private_apps.len() {
                self.config.private_apps[idx] = app;
                self.form_status = format!("Updated: {name}");
            }
        } else {
            self.config.private_apps.push(app);
            self.form_status = format!("Added: {name}");
        }
        self.editing_app_idx = None;
    }

    fn ui_import(&mut self, ui: &mut egui::Ui) {
        ui.label(
            "Import websites from a CSV file into a persona's site list.\n\
             The CSV needs a header row.  For most categories use a column named 'url'.\n\
             For search_queries use 'query'.  For restricted_geo_sites also include 'country_code' and 'label'.\n\
             Duplicates are automatically skipped.",
        );
        ui.add_space(8.0);
        ui.group(|ui| {
            ui.heading("Import Settings");
            egui::Grid::new("import_grid").num_columns(4).show(ui, |ui| {
                ui.label("Target Persona:");
                egui::ComboBox::from_id_salt("import_persona")
                    .selected_text(&self.import_persona)
                    .show_ui(ui, |ui| {
                        for name in self.config.persona_names() {
                            ui.selectable_value(&mut self.import_persona, name.clone(), name);
                        }
                    });
                ui.label("Site Category:");
                egui::ComboBox::from_id_salt("import_cat")
                    .selected_text(category_display(&self.import_category))
                    .show_ui(ui, |ui| {
                        for cat in SITE_CATEGORIES {
                            ui.selectable_value(
                                &mut self.import_category,
                                cat.to_string(),
                                category_display(cat),
                            );
                        }
                    });
                ui.end_row();
                ui.label("CSV File:");
                ui.add_sized([420.0, 22.0], egui::TextEdit::singleline(&mut self.import_file));
                if ui.button("Browse...").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("CSV files", &["csv"])
                        .add_filter("All files", &["*"])
                        .pick_file()
                    {
                        self.import_file = path.to_string_lossy().to_string();
                        self.preview_csv(&path);
                    }
                }
                ui.end_row();
            });
            ui.horizontal(|ui| {
                if ui.button("Import CSV").clicked() {
                    self.do_csv_import();
                }
                ui.label(&self.import_status);
            });
        });

        ui.add_space(8.0);
        ui.group(|ui| {
            ui.heading("CSV Preview (first 20 rows)");
            egui::ScrollArea::both().show(ui, |ui| {
                egui::Grid::new("csv_preview").striped(true).show(ui, |ui| {
                    for header in &self.preview_headers {
                        ui.strong(header);
                    }
                    ui.end_row();
                    for row in &self.preview_rows {
                        for cell in row {
                            ui.label(cell);
                        }
                        ui.end_row();
                    }
                });
            });
        });
    }

    fn preview_csv(&mut self, path: &PathBuf) {
        self.preview_headers.clear();
        self.preview_rows.clear();
        match std::fs::File::open(path) {
            Ok(file) => {
                let mut reader = csv::Reader::from_reader(file);
                if let Ok(headers) = reader.headers() {
                    self.preview_headers = headers.iter().map(|h| h.trim().to_string()).collect();
                }
                for (i, rec) in reader.records().enumerate() {
                    if i >= 20 {
                        break;
                    }
                    if let Ok(row) = rec {
                        self.preview_rows
                            .push(row.iter().map(|c| c.trim().to_string()).collect());
                    }
                }
            }
            Err(exc) => self.import_status = format!("Preview error: {exc}"),
        }
    }

    fn do_csv_import(&mut self) {
        let path = PathBuf::from(self.import_file.trim());
        if !path.is_file() {
            rfd_error("Select a valid CSV file first.");
            return;
        }
        if self.import_persona.is_empty() {
            rfd_error("Select a target persona.");
            return;
        }
        if !SITE_CATEGORIES.contains(&self.import_category.as_str()) {
            rfd_error("Select a valid site category.");
            return;
        }
        let (added, skipped, errors) =
            self.config
                .import_sites_csv(&path, &self.import_persona, &self.import_category);
        let mut msg = format!("Added {added} sites, skipped {skipped} duplicates.");
        if !errors.is_empty() {
            msg.push_str(&format!("\n\nWarnings ({}):\n", errors.len()));
            msg.push_str(&errors.iter().take(10).cloned().collect::<Vec<_>>().join("\n"));
        }
        self.import_status = format!("Done: +{added}, skipped {skipped}");
        rfd_info(&msg);
    }

    fn ui_status(&mut self, ui: &mut egui::Ui) {
        ui.group(|ui| {
            ui.heading("Runtime Metrics");
            egui::Grid::new("metrics").num_columns(2).show(ui, |ui| {
                ui.strong("State:");
                ui.label(self.status_view.state.as_str());
                ui.end_row();
                ui.strong("Persona:");
                ui.label(if self.status_view.persona_name.is_empty() {
                    "---"
                } else {
                    &self.status_view.persona_name
                });
                ui.end_row();
                ui.strong("URL:");
                ui.label(if self.status_view.current_url.is_empty() {
                    "---".into()
                } else {
                    self.status_view.current_url.chars().take(100).collect::<String>()
                });
                ui.end_row();
                ui.strong("Action:");
                ui.label(if self.status_view.current_action.is_empty() {
                    "---".into()
                } else {
                    self.status_view
                        .current_action
                        .chars()
                        .take(80)
                        .collect::<String>()
                });
                ui.end_row();
                ui.strong("Last Result:");
                ui.label(if self.status_view.last_result.is_empty() {
                    "---"
                } else {
                    &self.status_view.last_result
                });
                ui.end_row();
            });
        });
        ui.add_space(8.0);
        ui.group(|ui| {
            ui.heading("Counters");
            ui.horizontal(|ui| {
                ui.strong("Actions:");
                ui.label(self.status_view.actions_completed.to_string());
                ui.strong("Blocked:");
                ui.label(self.status_view.blocked_count.to_string());
                ui.strong("Warnings:");
                ui.label(self.status_view.warning_count.to_string());
                ui.strong("Failures:");
                ui.label(self.status_view.failure_count.to_string());
                ui.strong("Elapsed:");
                ui.label(format!("{:.0}s", self.status_view.elapsed_seconds));
                ui.strong("Browser Restarts:");
                ui.label(self.status_view.browser_restart_count.to_string());
            });
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("Open Logs Folder").clicked() {
                open_folder(&self.config.root.join("logs"));
            }
            if ui.button("Open Screenshots Folder").clicked() {
                open_folder(&self.config.root.join("screenshots"));
            }
        });
    }
}

impl eframe::App for TrafficGeneratorApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_worker();
        ui.ctx().request_repaint_after(Duration::from_millis(250));

        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                for (tab, label) in [
                    (Tab::Run, "  Run Controls  "),
                    (Tab::Apps, "  Private Apps  "),
                    (Tab::Import, "  Site Import  "),
                    (Tab::Status, "  Status & Logs  "),
                ] {
                    if ui.selectable_label(self.tab == tab, label).clicked() {
                        self.tab = tab;
                    }
                }
            });
            ui.separator();
            match self.tab {
                Tab::Run => self.ui_run(ui),
                Tab::Apps => self.ui_apps(ui),
                Tab::Import => self.ui_import(ui),
                Tab::Status => self.ui_status(ui),
            }
        });
    }

    fn on_exit(&mut self) {
        if let Some(flag) = &self.stop_flag {
            flag.store(true, Ordering::SeqCst);
        }
    }
}

fn rfd_error(msg: &str) {
    rfd::MessageDialog::new()
        .set_title("Error")
        .set_description(msg)
        .set_level(rfd::MessageLevel::Error)
        .show();
}

fn rfd_warn(msg: &str) {
    rfd::MessageDialog::new()
        .set_title("Warning")
        .set_description(msg)
        .set_level(rfd::MessageLevel::Warning)
        .show();
}

fn rfd_info(msg: &str) {
    rfd::MessageDialog::new()
        .set_title("Info")
        .set_description(msg)
        .set_level(rfd::MessageLevel::Info)
        .show();
}
