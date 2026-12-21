//! Estado principal, lógica de actualización, interfaz, atajos y modales de `nota`.

use crate::autosave;
use crate::config::{
    self, Config, ExternalTheme, ExternalThemePoll, FileSignature, ThemeMode, ThemePreset,
    THEME_PRESETS,
};
use crate::files::{self, DetectedEncoding, LineEnding};
use crate::markdown as md_preview;
use crate::mime_assoc::{self, CategoryState, MimeCategory};
use crate::noctalia;
use crate::spell::{self, SpellDict, SpellSettings};
use crate::syntax::{self, EditorHighlighter};
use crate::theme::{self, Palette};
use iced::keyboard;
use iced::widget::{
    button, checkbox, column, container, markdown, mouse_area, operation, row, rule, scrollable,
    slider, space, stack, text, text_editor, text_input,
};
use iced::{clipboard, event, mouse, window, Alignment, Element, Event, Font, Length, Padding, Subscription, Task};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

const AUTOSAVE_DEBOUNCE: Duration = Duration::from_secs(2);
const UNDO_COALESCE_WINDOW: Duration = Duration::from_millis(500);
const MAX_HISTORY_ENTRIES: usize = 200;
const MIN_FONT_SIZE: f32 = 8.0;
const MAX_FONT_SIZE: f32 = 48.0;
/// Píxeles de desplazamiento de touchpad que equivalen a un paso de zoom (1 px de fuente).
const ZOOM_PIXELS_PER_STEP: f32 = 40.0;

fn editor_id() -> iced::widget::Id {
    iced::widget::Id::new("nota_editor")
}

fn file_dialog(title: &str, directory: Option<PathBuf>) -> rfd::AsyncFileDialog {
    let mut dialog = rfd::AsyncFileDialog::new()
        .set_title(title)
        .add_filter("Todos los archivos", &["*"]);
    for (label, formats) in syntax::EXTENSION_GROUPS {
        // Los filtros del portal usan globs sensibles a mayúsculas.
        let patterns: Vec<String> = formats
            .iter()
            .flat_map(|(extensions, _)| *extensions)
            .map(|extension| {
                extension
                    .chars()
                    .map(|letter| format!("[{letter}{}]", letter.to_ascii_uppercase()))
                    .collect()
            })
            .collect();
        dialog = dialog.add_filter(*label, &patterns);
    }
    if let Some(directory) = directory {
        dialog = dialog.set_directory(directory);
    }
    dialog
}

/// Menú desplegable actualmente abierto en la barra superior.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveMenu {
    File,
    Edit,
}

/// Acción diferida cuando hay cambios sin guardar en un archivo con nombre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingAction {
    CloseWindow(window::Id),
    ExitApp,
    NewFile,
    OpenFile,
}

/// Guardado en espera de que el usuario acepte pasar de Windows-1252 a UTF-8.
#[derive(Debug, Clone, PartialEq)]
struct EncodingPrompt {
    path: PathBuf,
    offending: char,
    then: Option<PendingAction>,
}

/// Entrada de historial para Deshacer / Rehacer.
#[derive(Debug, Clone, PartialEq)]
struct HistoryEntry {
    text: String,
    cursor: text_editor::Cursor,
}

/// Pila acotada de Deshacer / Rehacer con agrupación de escritura continua.
#[derive(Debug, Default)]
struct UndoStack {
    undo: Vec<HistoryEntry>,
    redo: Vec<HistoryEntry>,
    last_coalesced_at: Option<Instant>,
}

impl UndoStack {
    fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.last_coalesced_at = None;
    }

    fn record_edit(
        &mut self,
        before: HistoryEntry,
        is_coalesceable: bool,
        now: Instant,
    ) {
        let should_coalesce = is_coalesceable
            && self
                .last_coalesced_at
                .is_some_and(|prev| now.duration_since(prev) <= UNDO_COALESCE_WINDOW)
            && !self.undo.is_empty();

        if !should_coalesce {
            if self.undo.len() >= MAX_HISTORY_ENTRIES {
                self.undo.remove(0);
            }
            self.undo.push(before);
        }

        self.redo.clear();
        self.last_coalesced_at = if is_coalesceable { Some(now) } else { None };
    }

    fn undo(&mut self, current: HistoryEntry) -> Option<HistoryEntry> {
        let prev = self.undo.pop()?;
        if self.redo.len() >= MAX_HISTORY_ENTRIES {
            self.redo.remove(0);
        }
        self.redo.push(current);
        self.last_coalesced_at = None;
        Some(prev)
    }

    fn redo(&mut self, current: HistoryEntry) -> Option<HistoryEntry> {
        let next = self.redo.pop()?;
        if self.undo.len() >= MAX_HISTORY_ENTRIES {
            self.undo.remove(0);
        }
        self.undo.push(current);
        self.last_coalesced_at = None;
        Some(next)
    }

    fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

/// Mensajes de la aplicación `nota`.
#[derive(Debug, Clone)]
pub enum Message {
    EditorAction(text_editor::Action),
    ToggleMenu(ActiveMenu),
    CloseMenu,
    MenuNew,
    MenuOpen,
    MenuSave,
    MenuSaveAs,
    MenuSettings,
    MenuExit,
    SettingsSelectPreset(ThemePreset),
    SettingsOpacityChanged(f32),
    SettingsFontSizeChanged(f32),
    SettingsFontChanged(String),
    SettingsColorChanged(ColorField, String),
    SettingsToggleExternalTheme,
    SettingsExternalPathChanged(String),
    SettingsToggleAutoFormatMarkdown,
    SettingsNoctaliaConnect,
    SettingsNoctaliaConnected(Result<(), String>),
    SettingsMimeSetAll,
    SettingsMimeClearAll,
    SettingsMimeToggleCategory(MimeCategory),
    SettingsMimeUpdated(Result<(mime_assoc::Status, String), String>),
    SettingsReset,
    SettingsSave,
    SettingsCancel,
    ThemeWatchTick,
    FilePickedToOpen(Option<PathBuf>),
    FilePickedToSave(Option<PathBuf>),
    EditUndo,
    EditRedo,
    EditCut,
    EditCopy,
    EditPaste,
    ClipboardReadForPaste(Option<String>),
    EditSelectAll,
    WindowEvent(Event),
    WindowCloseRequested(window::Id),
    WindowIdResolved(Option<window::Id>),
    AutosaveTick,
    ConfirmSaveAndContinue,
    ConfirmDiscardAndContinue,
    ConfirmCancel,
    EncodingConfirmUtf8,
    EncodingCancel,
    EscapePressed,
    /// Rueda del ratón, se haya usado o no para desplazar el editor (Ctrl+rueda = zoom).
    WheelScrolled(mouse::ScrollDelta),
    ModifiersChanged(keyboard::Modifiers),
    ZoomReset,
    SpellToggle,
    SpellLoaded(Result<SpellDict, String>),
    SpellSuggested(String, Vec<String>),
    ToggleMarkdown,
    ToggleThemeMode,
    SystemThemeChanged(iced::theme::Mode),
    Noop,
}

/// Campo de color editable en la configuración.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorField {
    Background,
    Text,
    Accent,
    Bar,
}

/// Corrector ortográfico: apagado al arrancar y nunca guardado en la configuración.
#[derive(Debug, Default)]
struct SpellState {
    enabled: bool,
    loading: bool,
    /// Se carga en la primera pulsación de F7 y se reutiliza hasta cerrar.
    dict: Option<SpellDict>,
    /// Palabra mal escrita bajo el cursor y sus sugerencias (`None` mientras se calculan).
    hint: Option<(String, Option<Vec<String>>)>,
    /// Sube cada vez que se reemplaza el `Content` entero, para que el resaltador repinte desde arriba.
    content_generation: u64,
}

/// Estado completo de la aplicación.
pub struct NotaState {
    config: Config,
    palette: Palette,
    font: Font,
    content: text_editor::Content,
    current_path: Option<PathBuf>,
    encoding: DetectedEncoding,
    line_ending: LineEnding,
    is_dirty: bool,
    /// Texto tal como quedó en disco (o en el borrador) tras abrir o guardar; `is_dirty` se calcula contra él.
    saved_text: String,
    status_message: Option<String>,
    line_count: usize,
    buffer_bytes: usize,
    word_count: usize,
    history: UndoStack,
    active_menu: Option<ActiveMenu>,
    pending_action: Option<PendingAction>,
    /// Acción que se reanuda cuando termine el diálogo «Guardar como» lanzado desde el modal de confirmación.
    after_save: Option<PendingAction>,
    encoding_prompt: Option<EncodingPrompt>,
    show_settings: bool,
    settings_backup: Option<Config>,
    external_theme: Option<ExternalTheme>,
    external_theme_sig: Option<FileSignature>,
    /// Polaridad reportada por el escritorio (`None` si aún no se conoce).
    system_theme_is_dark: Option<bool>,
    /// Directorio de configuración de Noctalia donde registrar la plantilla (`None` con `NOTA_CONFIG_DIR`).
    noctalia_home: Option<PathBuf>,
    noctalia_status: noctalia::Status,
    noctalia_connecting: bool,
    noctalia_feedback: Option<Result<(), String>>,
    /// Entorno XDG para gestionar asociaciones MIME (`None` con `NOTA_CONFIG_DIR`).
    mime_env: Option<mime_assoc::Environment>,
    mime_status: mime_assoc::Status,
    mime_busy: bool,
    mime_feedback: Option<Result<String, String>>,
    pending_draft_at: Option<Instant>,
    window_id: Option<window::Id>,
    modifiers: keyboard::Modifiers,
    /// Ajuste de tamaño de fuente con Ctrl+rueda; solo dura la sesión y se suma al tamaño configurado.
    zoom_delta: f32,
    /// Desplazamiento acumulado que todavía no llega a un paso de zoom (ruedas de alta resolución y touchpads).
    zoom_accum: f32,
    spell: SpellState,
    /// Vista formateada activa (solo para documentos Markdown).
    markdown_mode: bool,
    /// Markdown ya parseado mientras la vista formateada está activa.
    markdown_items: Vec<markdown::Item>,
    /// Ruta de `theme.toml` por defecto ya resuelta (cambia con `NOTA_CONFIG_DIR`).
    default_theme_label: String,
    theme_path_placeholder: String,
}

impl NotaState {
    /// Inicializa el estado cargando el archivo pasado por CLI o restaurando el borrador.
    pub fn boot(
        config: Config,
        config_warning: Option<String>,
        cli_path: Option<PathBuf>,
    ) -> (Self, Task<Message>) {
        let (external_theme, external_theme_sig, ext_warn) =
            load_initial_external_theme(&config);
        let effective_ext = if config.follow_external_theme {
            external_theme.as_ref()
        } else {
            None
        };
        let palette = Palette::from_effective(&config, effective_ext, None);
        let font = theme::resolve_font(
            effective_ext
                .and_then(|t| t.font.as_deref())
                .unwrap_or(&config.font),
        );

        let mut initial_text = String::new();
        let mut current_path = None;
        let mut encoding = DetectedEncoding::Utf8;
        let mut line_ending = LineEnding::Lf;
        let mut status_message = config_warning.or(ext_warn);
        let mut format_on_open = false;

        if let Some(path) = cli_path {
            if path.exists() {
                match files::load_file(&path) {
                    Ok(loaded) => {
                        initial_text = loaded.content;
                        encoding = loaded.encoding;
                        line_ending = loaded.line_ending;
                        format_on_open =
                            config.auto_format_markdown && md_preview::is_markdown_path(&path);
                        current_path = Some(path);
                    }
                    Err(err) => {
                        status_message = Some(err);
                    }
                }
            } else {
                current_path = Some(path);
                status_message = Some("Archivo nuevo (se creará al guardar)".to_string());
            }
        } else {
            match autosave::load_draft() {
                Ok(Some(draft)) => {
                    initial_text = draft;
                    if !initial_text.is_empty() {
                        status_message = status_message.or_else(|| {
                            Some("Borrador restaurado".to_string())
                        });
                    }
                }
                Ok(None) => {}
                Err(err) => {
                    status_message = status_message.or(Some(err));
                }
            }
        }

        let content = text_editor::Content::with_text(&initial_text);
        let line_count = content.line_count();
        let word_count = count_words(&initial_text);
        let saved_text = content.text();
        let buffer_bytes = saved_text.len();
        let default_theme_label = config::default_external_theme_label();
        // Con NOTA_CONFIG_DIR la instancia es aislada: no se ofrece tocar la config real de Noctalia.
        let noctalia_home = if config::override_dir().is_some() {
            None
        } else {
            noctalia::config_home()
        };
        let noctalia_status = noctalia_home
            .as_deref()
            .map_or(noctalia::Status::NoNoctalia, noctalia::detect);
        let mime_env = mime_assoc::Environment::from_system();
        let mime_status = mime_env
            .as_ref()
            .map_or_else(mime_assoc::Status::default, mime_assoc::detect);

        let mut state = Self {
            config,
            palette,
            font,
            content,
            current_path,
            encoding,
            line_ending,
            is_dirty: false,
            saved_text,
            status_message,
            line_count,
            buffer_bytes,
            word_count,
            history: UndoStack::default(),
            active_menu: None,
            pending_action: None,
            after_save: None,
            encoding_prompt: None,
            show_settings: false,
            settings_backup: None,
            external_theme,
            external_theme_sig,
            system_theme_is_dark: None,
            noctalia_home,
            noctalia_status,
            noctalia_connecting: false,
            noctalia_feedback: None,
            mime_env,
            mime_status,
            mime_busy: false,
            mime_feedback: None,
            pending_draft_at: None,
            window_id: None,
            modifiers: keyboard::Modifiers::default(),
            zoom_delta: 0.0,
            zoom_accum: 0.0,
            spell: SpellState::default(),
            markdown_mode: false,
            markdown_items: Vec::new(),
            theme_path_placeholder: format!("Ruta opcional (por defecto {default_theme_label})"),
            default_theme_label,
        };
        state.set_markdown_mode(format_on_open);

        let init_task = Task::batch([
            window::oldest().map(Message::WindowIdResolved),
            state.focus_editor(),
        ]);

        (state, init_task)
    }

    /// Título de ventana dinámico: `nombre-archivo — nota`, con `*` si hay cambios sin guardar.
    pub fn title(&self) -> String {
        let name = self
            .current_path
            .as_deref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("Sin título");

        let dirty_marker = if self.is_dirty { "*" } else { "" };
        format!("{dirty_marker}{name} — nota")
    }

    /// Suscripciones activas: cierre de ventana, teclado global (cuando el editor no tiene foco) y timer de borrador.
    pub fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            window::close_requests().map(Message::WindowCloseRequested),
            event::listen().map(Message::WindowEvent),
            event::listen_with(raw_input_event),
            iced::system::theme_changes().map(Message::SystemThemeChanged),
        ];

        if self.pending_draft_at.is_some() && self.current_path.is_none() {
            subs.push(
                iced::time::every(Duration::from_millis(400)).map(|_| Message::AutosaveTick),
            );
        }

        if self.config.follow_external_theme {
            subs.push(
                iced::time::every(Duration::from_millis(750)).map(|_| Message::ThemeWatchTick),
            );
        }

        Subscription::batch(subs)
    }

    /// Procesa un mensaje y actualiza el estado.
    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::WindowIdResolved(id) => {
                if self.window_id.is_none() {
                    self.window_id = id;
                    return iced::system::theme().map(Message::SystemThemeChanged);
                }
                Task::none()
            }
            Message::EditorAction(action) => {
                if self.modifiers.control()
                    && matches!(action, text_editor::Action::Scroll { .. })
                {
                    // Ctrl+rueda hace zoom (ver `WheelScrolled`); no desplaza el texto.
                    return Task::none();
                }
                self.active_menu = None;
                let is_edit = action.is_edit();

                if is_edit {
                    let before_text = self.content.text();
                    let before_cursor = self.content.cursor();
                    let coalesceable = is_coalesceable_edit(&action);

                    self.content.perform(action);

                    let after_text = self.content.text();
                    if after_text != before_text {
                        self.history.record_edit(
                            HistoryEntry {
                                text: before_text,
                                cursor: before_cursor,
                            },
                            coalesceable,
                            Instant::now(),
                        );
                        self.on_buffer_mutated(&after_text);
                    }
                } else {
                    self.content.perform(action);
                }

                if is_edit {
                    // Mientras se escribe no se sugiere nada, solo al mover el cursor.
                    self.spell.hint = None;
                    Task::none()
                } else {
                    self.refresh_spell_hint()
                }
            }
            Message::ToggleMenu(menu) => {
                if self.modal_open() {
                    return Task::none();
                }
                self.active_menu = if self.active_menu == Some(menu) {
                    None
                } else {
                    Some(menu)
                };
                Task::none()
            }
            Message::CloseMenu => {
                self.active_menu = None;
                self.focus_editor()
            }
            Message::MenuNew => {
                self.active_menu = None;
                if self.needs_confirmation_for(PendingAction::NewFile) {
                    self.pending_action = Some(PendingAction::NewFile);
                    Task::none()
                } else {
                    self.reset_to_untitled();
                    self.focus_editor()
                }
            }
            Message::MenuOpen => {
                self.active_menu = None;
                if self.needs_confirmation_for(PendingAction::OpenFile) {
                    self.pending_action = Some(PendingAction::OpenFile);
                    Task::none()
                } else {
                    // Una nota sin título sigue en el borrador: lo escribimos ya para no perder los últimos 2 s.
                    self.flush_draft_if_untitled();
                    self.pick_file_to_open()
                }
            }
            Message::MenuSave => {
                self.active_menu = None;
                self.save_current_or_prompt()
            }
            Message::MenuSaveAs => {
                self.active_menu = None;
                self.pick_file_to_save()
            }
            Message::MenuSettings => {
                self.active_menu = None;
                if self.pending_action.is_some() || self.encoding_prompt.is_some() {
                    return Task::none();
                }
                if !self.show_settings {
                    self.settings_backup = Some(self.config.clone());
                    self.show_settings = true;
                    self.noctalia_feedback = None;
                    if let Some(home) = &self.noctalia_home {
                        self.noctalia_status = noctalia::detect(home);
                    }
                    self.mime_feedback = None;
                    if let Some(env) = &self.mime_env {
                        self.mime_status = mime_assoc::detect(env);
                    }
                }
                Task::none()
            }
            Message::SettingsSelectPreset(preset) => {
                self.config.follow_external_theme = false;
                self.config.colors = preset.to_colors();
                self.refresh_appearance();
                Task::none()
            }
            Message::SettingsOpacityChanged(opacity) => {
                self.config.opacity = opacity.clamp(0.05, 1.0);
                self.refresh_appearance();
                Task::none()
            }
            Message::SettingsFontSizeChanged(size) => {
                self.config.font_size = size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
                self.zoom_delta = 0.0;
                Task::none()
            }
            Message::SettingsFontChanged(font_name) => {
                self.config.font = font_name;
                self.refresh_appearance();
                Task::none()
            }
            Message::SettingsColorChanged(field, value) => {
                self.config.follow_external_theme = false;
                match field {
                    ColorField::Background => self.config.colors.background = value,
                    ColorField::Text => self.config.colors.text = value,
                    ColorField::Accent => self.config.colors.accent = value,
                    ColorField::Bar => self.config.colors.bar = value,
                }
                self.refresh_appearance();
                Task::none()
            }
            Message::SettingsToggleExternalTheme => {
                self.config.follow_external_theme = !self.config.follow_external_theme;
                if self.config.follow_external_theme {
                    self.external_theme_sig = None;
                    self.poll_external_theme_now();
                } else {
                    self.refresh_appearance();
                }
                Task::none()
            }
            Message::SettingsExternalPathChanged(path) => {
                self.config.external_theme_path = path;
                self.external_theme_sig = None;
                self.external_theme = None;
                if self.config.follow_external_theme {
                    self.poll_external_theme_now();
                } else {
                    self.refresh_appearance();
                }
                Task::none()
            }
            Message::SettingsToggleAutoFormatMarkdown => {
                self.config.auto_format_markdown = !self.config.auto_format_markdown;
                Task::none()
            }
            Message::SettingsNoctaliaConnect => {
                if self.noctalia_connecting {
                    return Task::none();
                }
                let Some(home) = self.noctalia_home.clone() else {
                    return Task::none();
                };
                self.noctalia_connecting = true;
                self.noctalia_feedback = None;
                // El registro y la aplicación de la paleta corren fuera del hilo de la UI.
                Task::perform(
                    async move {
                        match noctalia::register(&home) {
                            Ok(_) => match noctalia::apply_templates() {
                                Ok(()) => Ok(()),
                                Err(err) => Err(format!("Registrado, pero no se aplicó la paleta: {err}")),
                            },
                            Err(err) => Err(err),
                        }
                    },
                    Message::SettingsNoctaliaConnected,
                )
            }
            Message::SettingsNoctaliaConnected(result) => {
                self.noctalia_connecting = false;
                if let Some(home) = &self.noctalia_home {
                    self.noctalia_status = noctalia::detect(home);
                }
                match result {
                    Ok(()) => {
                        self.noctalia_feedback = Some(Ok(()));
                        if self.config.follow_external_theme {
                            self.external_theme_sig = None;
                            self.poll_external_theme_now();
                        }
                    }
                    Err(err) => {
                        self.noctalia_feedback = Some(Err(err));
                    }
                }
                Task::none()
            }
            Message::SettingsMimeSetAll => {
                if self.mime_busy {
                    return Task::none();
                }
                let Some(env) = self.mime_env.clone() else {
                    return Task::none();
                };
                self.mime_busy = true;
                self.mime_feedback = None;
                Task::perform(
                    async move {
                        mime_assoc::set_default(&env, mime_assoc::all_categories()).map(|status| {
                            (
                                status,
                                "nota establecida como predeterminada".to_string(),
                            )
                        })
                    },
                    Message::SettingsMimeUpdated,
                )
            }
            Message::SettingsMimeClearAll => {
                if self.mime_busy {
                    return Task::none();
                }
                let Some(env) = self.mime_env.clone() else {
                    return Task::none();
                };
                self.mime_busy = true;
                self.mime_feedback = None;
                Task::perform(
                    async move {
                        mime_assoc::unset_default(&env, mime_assoc::all_categories()).map(
                            |status| {
                                (
                                    status,
                                    "Asociaciones predeterminadas quitadas".to_string(),
                                )
                            },
                        )
                    },
                    Message::SettingsMimeUpdated,
                )
            }
            Message::SettingsMimeToggleCategory(category) => {
                if self.mime_busy {
                    return Task::none();
                }
                let Some(env) = self.mime_env.clone() else {
                    return Task::none();
                };
                let remove = self.mime_status.state_for(category) == CategoryState::All;
                let label = mime_assoc::label_for(category);
                self.mime_busy = true;
                self.mime_feedback = None;
                Task::perform(
                    async move {
                        if remove {
                            mime_assoc::unset_default(&env, &[category]).map(|status| {
                                (status, format!("Quitada de {label}"))
                            })
                        } else {
                            mime_assoc::set_default(&env, &[category]).map(|status| {
                                (status, format!("Predeterminada para {label}"))
                            })
                        }
                    },
                    Message::SettingsMimeUpdated,
                )
            }
            Message::SettingsMimeUpdated(result) => {
                self.mime_busy = false;
                match result {
                    Ok((status, msg)) => {
                        self.mime_status = status;
                        self.mime_feedback = Some(Ok(msg));
                    }
                    Err(err) => {
                        self.mime_feedback = Some(Err(err));
                        if let Some(env) = &self.mime_env {
                            self.mime_status = mime_assoc::detect(env);
                        }
                    }
                }
                Task::none()
            }
            Message::SettingsReset => {
                self.config = Config::default();
                self.external_theme_sig = None;
                self.poll_external_theme_now();
                self.refresh_appearance();
                Task::none()
            }
            Message::SettingsSave => {
                self.config = self.config.clone().sanitized();
                if self.config.follow_external_theme {
                    self.external_theme_sig = None;
                    self.poll_external_theme_now();
                }
                self.refresh_appearance();
                match config::save_config(&self.config) {
                    Ok(()) => {
                        self.status_message = Some("Configuración guardada".to_string());
                    }
                    Err(err) => {
                        self.status_message = Some(err);
                    }
                }
                self.show_settings = false;
                self.settings_backup = None;
                self.focus_editor()
            }
            Message::SettingsCancel => {
                if let Some(backup) = self.settings_backup.take() {
                    self.config = backup;
                    self.external_theme_sig = None;
                    if self.config.follow_external_theme {
                        self.poll_external_theme_now();
                    }
                    self.refresh_appearance();
                }
                self.show_settings = false;
                self.focus_editor()
            }
            Message::ThemeWatchTick => {
                if self.config.follow_external_theme {
                    self.poll_external_theme_now();
                }
                Task::none()
            }
            Message::MenuExit => {
                self.active_menu = None;
                if self.needs_confirmation_for(PendingAction::ExitApp) {
                    self.pending_action = Some(PendingAction::ExitApp);
                    Task::none()
                } else {
                    self.flush_draft_if_untitled();
                    self.close_main_window()
                }
            }
            Message::WindowCloseRequested(id) => {
                self.active_menu = None;
                self.window_id = Some(id);
                if self.needs_confirmation_for(PendingAction::CloseWindow(id)) {
                    self.pending_action = Some(PendingAction::CloseWindow(id));
                    Task::none()
                } else {
                    self.flush_draft_if_untitled();
                    window::close(id)
                }
            }
            Message::FilePickedToOpen(maybe_path) => {
                if let Some(path) = maybe_path {
                    self.load_path(path);
                }
                self.focus_editor()
            }
            Message::FilePickedToSave(maybe_path) => {
                let continuation = self.after_save.take();
                match maybe_path {
                    Some(path) => self.save_to(path, continuation),
                    None => self.focus_editor(),
                }
            }
            Message::EditUndo => {
                self.active_menu = None;
                let current = HistoryEntry {
                    text: self.content.text(),
                    cursor: self.content.cursor(),
                };
                if let Some(prev) = self.history.undo(current) {
                    self.apply_history_snapshot(prev);
                }
                self.focus_editor()
            }
            Message::EditRedo => {
                self.active_menu = None;
                let current = HistoryEntry {
                    text: self.content.text(),
                    cursor: self.content.cursor(),
                };
                if let Some(next) = self.history.redo(current) {
                    self.apply_history_snapshot(next);
                }
                self.focus_editor()
            }
            Message::EditCopy => {
                self.active_menu = None;
                let task = if let Some(selected) = self.content.selection() {
                    clipboard::write(selected)
                } else {
                    Task::none()
                };
                Task::batch([task, self.focus_editor()])
            }
            Message::EditCut => {
                self.active_menu = None;
                if let Some(selected) = self.content.selection() {
                    let before = HistoryEntry {
                        text: self.content.text(),
                        cursor: self.content.cursor(),
                    };
                    self.content
                        .perform(text_editor::Action::Edit(text_editor::Edit::Delete));
                    let after_text = self.content.text();
                    if after_text != before.text {
                        self.history.record_edit(before, false, Instant::now());
                        self.on_buffer_mutated(&after_text);
                    }
                    Task::batch([clipboard::write(selected), self.focus_editor()])
                } else {
                    self.focus_editor()
                }
            }
            Message::EditPaste => {
                self.active_menu = None;
                clipboard::read().map(Message::ClipboardReadForPaste)
            }
            Message::ClipboardReadForPaste(maybe_text) => {
                if let Some(clip_text) = maybe_text {
                    let normalized = files::normalize_to_lf(&clip_text);
                    let before = HistoryEntry {
                        text: self.content.text(),
                        cursor: self.content.cursor(),
                    };
                    self.content
                        .perform(text_editor::Action::Edit(text_editor::Edit::Paste(
                            Arc::new(normalized),
                        )));
                    let after_text = self.content.text();
                    if after_text != before.text {
                        self.history.record_edit(before, false, Instant::now());
                        self.on_buffer_mutated(&after_text);
                    }
                }
                self.focus_editor()
            }
            Message::EditSelectAll => {
                self.active_menu = None;
                self.content.perform(text_editor::Action::SelectAll);
                self.focus_editor()
            }
            Message::WindowEvent(event) => {
                if let Event::Keyboard(keyboard::Event::KeyPressed {
                    key,
                    physical_key,
                    modifiers,
                    ..
                }) = event
                {
                    let allow_editor_shortcuts = !self.modal_open();
                    if let Some(msg) = map_global_shortcut(
                        &key,
                        physical_key,
                        modifiers,
                        allow_editor_shortcuts,
                    ) {
                        return self.update(msg);
                    }
                }
                Task::none()
            }
            Message::AutosaveTick => {
                if let Some(last_edit) = self.pending_draft_at {
                    if last_edit.elapsed() >= AUTOSAVE_DEBOUNCE && self.current_path.is_none() {
                        self.flush_draft_if_untitled();
                    }
                }
                Task::none()
            }
            Message::ConfirmSaveAndContinue => {
                let Some(action) = self.pending_action else {
                    return Task::none();
                };
                let Some(path) = self.current_path.clone() else {
                    // Nota sin título: pedir ruta y continuar solo si el guardado sale bien.
                    self.pending_action = None;
                    self.after_save = Some(action);
                    return self.pick_file_to_save();
                };
                // Si falla el guardado, el documento queda abierto y el error en la barra de estado.
                self.pending_action = None;
                self.save_to(path, Some(action))
            }
            Message::ConfirmDiscardAndContinue => {
                let Some(action) = self.pending_action.take() else {
                    return Task::none();
                };
                self.execute_pending_action(action)
            }
            Message::ConfirmCancel => {
                self.pending_action = None;
                self.focus_editor()
            }
            Message::EncodingConfirmUtf8 => {
                let Some(prompt) = self.encoding_prompt.take() else {
                    return Task::none();
                };
                self.finish_save(prompt.path, prompt.then)
            }
            Message::EncodingCancel => {
                self.encoding_prompt = None;
                self.status_message = Some("Guardado cancelado".to_string());
                self.focus_editor()
            }
            Message::EscapePressed => {
                if self.encoding_prompt.is_some() {
                    return self.update(Message::EncodingCancel);
                }
                if self.pending_action.is_some() {
                    self.pending_action = None;
                    return self.focus_editor();
                }
                if self.show_settings {
                    return self.update(Message::SettingsCancel);
                }
                if self.active_menu.is_some() {
                    self.active_menu = None;
                    return self.focus_editor();
                }
                Task::none()
            }
            Message::ModifiersChanged(modifiers) => {
                self.modifiers = modifiers;
                self.zoom_accum = 0.0;
                Task::none()
            }
            Message::WheelScrolled(delta) => {
                if !self.modifiers.control() || self.modal_open() {
                    return Task::none();
                }
                self.zoom_accum += match delta {
                    mouse::ScrollDelta::Lines { y, .. } => y,
                    mouse::ScrollDelta::Pixels { y, .. } => y / ZOOM_PIXELS_PER_STEP,
                };
                let steps = self.zoom_accum.trunc();
                if steps != 0.0 {
                    self.zoom_accum -= steps;
                    self.apply_zoom(steps);
                }
                Task::none()
            }
            Message::ZoomReset => {
                if self.zoom_delta != 0.0 {
                    self.zoom_delta = 0.0;
                    self.zoom_accum = 0.0;
                    self.status_message = Some(format!(
                        "Fuente: {:.0} px (tamaño normal)",
                        self.effective_font_size()
                    ));
                }
                Task::none()
            }
            Message::SpellToggle => {
                if self.modal_open() {
                    return Task::none();
                }
                if self.spell.enabled {
                    self.spell.enabled = false;
                    self.spell.hint = None;
                    self.status_message = Some("Corrector apagado".to_string());
                    return Task::none();
                }
                if self.spell.dict.is_some() {
                    return self.enable_spell();
                }
                if !self.spell.loading {
                    self.spell.loading = true;
                    self.status_message = Some("Cargando diccionario...".to_string());
                    return Task::perform(async { spell::load_spanish() }, Message::SpellLoaded);
                }
                Task::none()
            }
            Message::SpellLoaded(result) => {
                self.spell.loading = false;
                match result {
                    Ok(dict) => {
                        self.spell.dict = Some(dict);
                        self.enable_spell()
                    }
                    Err(err) => {
                        self.status_message = Some(err);
                        Task::none()
                    }
                }
            }
            Message::SpellSuggested(word, suggestions) => {
                // Solo si el cursor sigue sobre esa palabra.
                if let Some((current, pending)) = &mut self.spell.hint {
                    if *current == word {
                        *pending = Some(suggestions);
                    }
                }
                Task::none()
            }
            Message::ToggleMarkdown => {
                if self.modal_open() || !self.is_markdown_document() {
                    return Task::none();
                }
                self.set_markdown_mode(!self.markdown_mode);
                if self.markdown_mode {
                    self.active_menu = None;
                }
                self.focus_editor()
            }
            Message::ToggleThemeMode => {
                if self.modal_open() {
                    return Task::none();
                }
                let next_mode = if self.palette.is_dark {
                    ThemeMode::Light
                } else {
                    ThemeMode::Dark
                };
                self.config.theme_mode = next_mode;
                self.refresh_appearance();
                if let Err(err) = config::save_config(&self.config) {
                    self.status_message = Some(err);
                }
                self.focus_editor()
            }
            Message::SystemThemeChanged(mode) => {
                let is_dark = match mode {
                    iced::theme::Mode::Dark => Some(true),
                    iced::theme::Mode::Light => Some(false),
                    iced::theme::Mode::None => None,
                };
                if self.system_theme_is_dark != is_dark {
                    self.system_theme_is_dark = is_dark;
                    self.refresh_appearance();
                }
                Task::none()
            }
            Message::Noop => Task::none(),
        }
    }

    /// Construye la interfaz principal: barra de menús delgada, área de texto, barra de estado y overlays.
    pub fn view(&self) -> Element<'_, Message> {
        let menu_bar = self.view_menu_bar();

        let editor: Element<'_, Message> = if self.markdown_mode && self.is_markdown_document() {
            md_preview::view(
                &self.markdown_items,
                self.font,
                self.palette,
                self.effective_font_size(),
            )
        } else {
            let language = self
                .current_path
                .as_deref()
                .filter(|_| syntax::within_limits(self.buffer_bytes, self.line_count))
                .and_then(syntax::language_for_path);
            text_editor(&self.content)
                .id(editor_id())
                .placeholder("Escribe aquí...")
                .font(self.font)
                .size(self.effective_font_size())
                .padding(Padding::from([14, 18]))
                .height(Length::Fill)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                .style(theme::editor_style(self.palette))
                .key_binding(editor_key_binding)
                .on_action(Message::EditorAction)
                // Siempre con el mismo resaltador: cambiar de tipo reiniciaría el widget y perdería el foco.
                .highlight_with::<EditorHighlighter>(
                    syntax::Settings::new(
                        language,
                        self.palette,
                        SpellSettings {
                            dict: self.spell.dict.clone().filter(|_| self.spell.enabled),
                            color: self.palette.danger,
                            generation: self.spell.content_generation,
                        },
                    ),
                    spell::to_format,
                )
                .into()
        };

        let status_bar = self.view_status_bar();

        let main_layout = column![
            menu_bar,
            rule::horizontal(1),
            container(editor).width(Length::Fill).height(Length::Fill),
            rule::horizontal(1),
            status_bar,
        ]
        .width(Length::Fill)
        .height(Length::Fill);

        let base = container(main_layout)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::root_container(self.palette));

        let mut layers: Vec<Element<'_, Message>> = vec![base.into()];

        if let Some(menu) = self.active_menu {
            layers.push(self.view_menu_overlay(menu));
        }

        if self.show_settings {
            layers.push(self.view_settings_modal());
        }

        if let Some(pending) = self.pending_action {
            layers.push(self.view_confirm_modal(pending));
        }

        if let Some(prompt) = &self.encoding_prompt {
            layers.push(self.view_encoding_modal(prompt));
        }

        stack(layers)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_menu_bar(&self) -> Element<'_, Message> {
        let file_btn = self.menu_bar_button("Archivo", ActiveMenu::File);
        let edit_btn = self.menu_bar_button("Editar", ActiveMenu::Edit);
        let view_btn = self.disabled_menu_bar_button("Ver");
        let search_btn = self.disabled_menu_bar_button("Buscar");
        let help_btn = self.disabled_menu_bar_button("Ayuda");

        let items = row![file_btn, edit_btn, view_btn, search_btn, help_btn]
            .spacing(4)
            .align_y(Alignment::Center);

        container(items)
            .width(Length::Fill)
            .padding(Padding::from([4, 10]))
            .style(theme::bar_container(self.palette))
            .into()
    }

    fn menu_bar_button<'a>(&self, label: &'a str, menu: ActiveMenu) -> Element<'a, Message> {
        let active = self.active_menu == Some(menu);
        button(text(label).size(13))
            .padding(Padding::from([4, 10]))
            .style(theme::menu_button_style(self.palette, active, false))
            .on_press(Message::ToggleMenu(menu))
            .into()
    }

    fn disabled_menu_bar_button<'a>(&self, label: &'a str) -> Element<'a, Message> {
        button(text(label).size(13))
            .padding(Padding::from([4, 10]))
            .style(theme::menu_button_style(self.palette, false, true))
            .into()
    }

    fn view_menu_overlay(&self, menu: ActiveMenu) -> Element<'_, Message> {
        let dropdown_items: Element<'_, Message> = match menu {
            ActiveMenu::File => column![
                self.dropdown_item("Nuevo", "Ctrl+N", true, Message::MenuNew),
                self.dropdown_item("Abrir...", "Ctrl+O", true, Message::MenuOpen),
                rule::horizontal(1),
                self.dropdown_item("Guardar", "Ctrl+S", true, Message::MenuSave),
                self.dropdown_item("Guardar como...", "Ctrl+Shift+S", true, Message::MenuSaveAs),
                rule::horizontal(1),
                self.dropdown_item("Configuración...", "Ctrl+,", true, Message::MenuSettings),
                rule::horizontal(1),
                self.dropdown_item("Salir", "Ctrl+Q", true, Message::MenuExit),
            ]
            .spacing(2)
            .width(235)
            .into(),
            ActiveMenu::Edit => {
                let has_selection = self.content.selection().is_some();
                column![
                    self.dropdown_item(
                        "Deshacer",
                        "Ctrl+Z",
                        self.history.can_undo(),
                        Message::EditUndo
                    ),
                    self.dropdown_item(
                        "Rehacer",
                        "Ctrl+Y",
                        self.history.can_redo(),
                        Message::EditRedo
                    ),
                    rule::horizontal(1),
                    self.dropdown_item("Cortar", "Ctrl+X", has_selection, Message::EditCut),
                    self.dropdown_item("Copiar", "Ctrl+C", has_selection, Message::EditCopy),
                    self.dropdown_item("Pegar", "Ctrl+V", true, Message::EditPaste),
                    rule::horizontal(1),
                    self.dropdown_item(
                        "Seleccionar todo",
                        "Ctrl+A",
                        true,
                        Message::EditSelectAll
                    ),
                ]
                .spacing(2)
                .width(235)
                .into()
            }
        };

        let popup = mouse_area(
            container(dropdown_items)
                .padding(6)
                .style(theme::popup_container(self.palette)),
        )
        .on_press(Message::Noop);

        let left_offset = match menu {
            ActiveMenu::File => 10.0,
            ActiveMenu::Edit => 78.0,
        };

        let positioned = container(
            row![space().width(left_offset), popup],
        )
        .padding(Padding::from([34, 0]))
        .width(Length::Fill)
        .height(Length::Fill);

        // Un click fuera del desplegable cierra el menú.
        mouse_area(positioned)
            .on_press(Message::CloseMenu)
            .into()
    }

    fn dropdown_item<'a>(
        &self,
        label: &'a str,
        shortcut: &'a str,
        enabled: bool,
        msg: Message,
    ) -> Element<'a, Message> {
        let shortcut_color = self.palette.text_muted;
        let label_row = row![
            text(label).size(13),
            space::horizontal(),
            text(shortcut).size(12).color(shortcut_color),
        ]
        .width(Length::Fill)
        .align_y(Alignment::Center);

        let btn = button(label_row)
            .width(Length::Fill)
            .padding(Padding::from([6, 10]))
            .style(theme::menu_button_style(self.palette, false, !enabled));

        if enabled {
            btn.on_press(msg).into()
        } else {
            btn.into()
        }
    }

    fn view_status_bar(&self) -> Element<'_, Message> {
        let encoding = self.encoding.label();
        let opacity_pct = self.effective_opacity_percent();
        let left_info = format!(
            "{encoding} · Líneas: {} · Palabras: {} · {opacity_pct}%",
            self.line_count, self.word_count
        );

        let theme_btn = theme::theme_toggle_button(self.palette, Message::ToggleThemeMode);
        let mut bar_row = row![
            theme_btn,
            space().width(8),
            text(left_info).size(12).color(self.palette.text_muted),
        ]
        .align_y(Alignment::Center)
        .width(Length::Fill);

        let show_format = self.is_markdown_document();
        let has_status = self.spell.hint.is_some() || self.status_message.is_some();

        if let Some((word, suggestions)) = &self.spell.hint {
            let hint = match suggestions {
                None => format!("«{word}» → ..."),
                Some(list) if list.is_empty() => format!("«{word}»: sin sugerencias"),
                Some(list) => format!("«{word}» → {}", list.join(", ")),
            };
            bar_row = bar_row
                .push(space::horizontal())
                .push(text(hint).size(12).color(self.palette.danger));
        } else if let Some(status) = &self.status_message {
            bar_row = bar_row
                .push(space::horizontal())
                .push(text(status).size(12).color(self.palette.accent_opaque));
        } else if show_format {
            bar_row = bar_row.push(space::horizontal());
        }

        if show_format {
            if has_status {
                bar_row = bar_row.push(space().width(12));
            }
            let palette = self.palette;
            let format_toggle = checkbox(self.markdown_mode)
                .label("Format")
                .size(12)
                .text_size(12)
                .font(self.font)
                .spacing(5)
                .style(move |_theme, status| {
                    let (checked, hovered) = match status {
                        checkbox::Status::Active { is_checked } => (is_checked, false),
                        checkbox::Status::Hovered { is_checked } => (is_checked, true),
                        checkbox::Status::Disabled { is_checked } => (is_checked, false),
                    };
                    checkbox::Style {
                        background: if checked {
                            iced::Background::Color(palette.accent_opaque)
                        } else if hovered {
                            iced::Background::Color(palette.hover_bg)
                        } else {
                            iced::Background::Color(iced::Color::TRANSPARENT)
                        },
                        icon_color: palette.bar_opaque,
                        border: iced::Border {
                            color: if checked {
                                palette.accent_opaque
                            } else {
                                palette.border_subtle
                            },
                            width: 1.0,
                            radius: 3.0.into(),
                        },
                        text_color: Some(if checked {
                            palette.accent_opaque
                        } else {
                            palette.text_muted
                        }),
                    }
                })
                .on_toggle(|_| Message::ToggleMarkdown);

            bar_row = bar_row.push(format_toggle);
        }

        container(bar_row)
            .width(Length::Fill)
            .padding(Padding::new(0.0).top(4.0).bottom(4.0).left(8.0).right(14.0))
            .style(theme::bar_container(self.palette))
            .into()
    }

    fn view_confirm_modal(&self, _pending: PendingAction) -> Element<'_, Message> {
        let (title, body, save_label) = match self
            .current_path
            .as_deref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
        {
            Some(file_name) => (
                "Cambios sin guardar",
                format!("¿Deseas guardar los cambios en «{file_name}» antes de continuar?"),
                "Guardar",
            ),
            None => (
                "Nota sin título",
                "Esta nota solo existe como borrador. ¿Quieres guardarla en un archivo antes de \
                 empezar una nueva? Si la descartas, el borrador se borrará."
                    .to_string(),
                "Guardar como...",
            ),
        };

        let card = container(
            column![
                text(title).size(16),
                text(body).size(13).color(self.palette.text_muted),
                row![
                    space::horizontal(),
                    button(text("Cancelar").size(13))
                        .padding(Padding::from([7, 14]))
                        .style(theme::modal_button_style(self.palette, false, false))
                        .on_press(Message::ConfirmCancel),
                    button(text("Descartar").size(13))
                        .padding(Padding::from([7, 14]))
                        .style(theme::modal_button_style(self.palette, false, true))
                        .on_press(Message::ConfirmDiscardAndContinue),
                    button(text(save_label).size(13))
                        .padding(Padding::from([7, 14]))
                        .style(theme::modal_button_style(self.palette, true, false))
                        .on_press(Message::ConfirmSaveAndContinue),
                ]
                .spacing(8)
                .width(Length::Fill),
            ]
            .spacing(14)
            .width(380),
        )
        .padding(20)
        .style(theme::popup_container(self.palette));

        mouse_area(
            container(card)
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .style(theme::modal_backdrop()),
        )
        .on_press(Message::Noop)
        .into()
    }

    fn view_encoding_modal(&self, prompt: &EncodingPrompt) -> Element<'_, Message> {
        let code = prompt.offending as u32;
        let body = format!(
            "Este archivo está en Windows-1252, pero el texto tiene «{}» (U+{code:04X}), que no \
             existe en esa codificación. Si continúas se guardará en UTF-8; los programas \
             antiguos de Windows podrían mostrar mal los acentos.",
            prompt.offending
        );

        let card = container(
            column![
                text("Cambio de codificación").size(16),
                text(body).size(13).color(self.palette.text_muted),
                row![
                    space::horizontal(),
                    button(text("Cancelar").size(13))
                        .padding(Padding::from([7, 14]))
                        .style(theme::modal_button_style(self.palette, false, false))
                        .on_press(Message::EncodingCancel),
                    button(text("Guardar en UTF-8").size(13))
                        .padding(Padding::from([7, 14]))
                        .style(theme::modal_button_style(self.palette, true, false))
                        .on_press(Message::EncodingConfirmUtf8),
                ]
                .spacing(8)
                .width(Length::Fill),
            ]
            .spacing(14)
            .width(400),
        )
        .padding(20)
        .style(theme::popup_container(self.palette));

        mouse_area(
            container(card)
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .style(theme::modal_backdrop()),
        )
        .on_press(Message::Noop)
        .into()
    }

    fn view_settings_modal(&self) -> Element<'_, Message> {
        let mut preset_rows = column![].spacing(6);
        for chunk in THEME_PRESETS.chunks(3) {
            let mut row_items = row![].spacing(6).width(Length::Fill);
            for preset in chunk {
                row_items = row_items.push(self.settings_theme_chip(*preset));
            }
            preset_rows = preset_rows.push(row_items);
        }

        let opacity_pct = self.config.opacity_percent();
        let opacity_row = row![
            slider(0.05..=1.0, self.config.opacity, Message::SettingsOpacityChanged)
                .step(0.01_f32)
                .width(Length::Fill)
                .style(theme::slider_style(self.palette)),
            text(format!("{opacity_pct}%")).size(12).width(42),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        let font_size_int = self.config.font_size.round();
        let font_size_row = row![
            button(text("-").size(13))
                .padding(Padding::from([4, 10]))
                .style(theme::chip_button_style(self.palette, false))
                .on_press(Message::SettingsFontSizeChanged(self.config.font_size - 1.0)),
            slider(8.0..=48.0, self.config.font_size, Message::SettingsFontSizeChanged)
                .step(1.0_f32)
                .width(Length::Fill)
                .style(theme::slider_style(self.palette)),
            button(text("+").size(13))
                .padding(Padding::from([4, 10]))
                .style(theme::chip_button_style(self.palette, false))
                .on_press(Message::SettingsFontSizeChanged(self.config.font_size + 1.0)),
            text(format!("{font_size_int:.0} px")).size(12).width(44),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let font_chips = row![
            self.settings_font_chip("monospace"),
            self.settings_font_chip("sans-serif"),
            self.settings_font_chip("serif"),
        ]
        .spacing(6);

        let font_input = text_input("Ej: JetBrains Mono, Fira Code", &self.config.font)
            .on_input(Message::SettingsFontChanged)
            .padding(Padding::from([7, 10]))
            .size(13)
            .style(theme::text_input_style(self.palette));

        let color_grid = column![
            row![
                self.settings_color_field("Fondo", ColorField::Background, &self.config.colors.background),
                self.settings_color_field("Texto", ColorField::Text, &self.config.colors.text),
            ]
            .spacing(10),
            row![
                self.settings_color_field("Acento", ColorField::Accent, &self.config.colors.accent),
                self.settings_color_field("Barra", ColorField::Bar, &self.config.colors.bar),
            ]
            .spacing(10),
        ]
        .spacing(8);

        let ext_active = self.config.follow_external_theme;
        let ext_status = match &self.noctalia_feedback {
            Some(Err(err)) => format!("Noctalia: {err}"),
            Some(Ok(())) if self.external_theme.is_none() => {
                "Conectado a Noctalia; aplicando paleta…".to_string()
            }
            _ if !ext_active => "Desactivado (usando tema de la app)".to_string(),
            _ if self.external_theme.is_some() => {
                "Activo (aplicando theme.toml en vivo)".to_string()
            }
            _ if self.noctalia_status == noctalia::Status::Registered => {
                "Conectado a Noctalia · esperando paleta".to_string()
            }
            _ if self.config.external_theme_path.trim().is_empty() => {
                format!("Esperando archivo ({})", self.default_theme_label)
            }
            _ => "Esperando archivo (ruta personalizada)".to_string(),
        };

        let mut ext_section = column![
            row![
                text("Tema externo en vivo").size(12).color(self.palette.text_muted),
                space::horizontal(),
                button(text(if ext_active { "Activado" } else { "Desactivado" }).size(12))
                    .padding(Padding::from([4, 10]))
                    .style(theme::chip_button_style(self.palette, ext_active))
                    .on_press(Message::SettingsToggleExternalTheme),
            ]
            .align_y(Alignment::Center),
            text(ext_status).size(11).color(self.palette.accent_opaque),
        ]
        .spacing(6);

        if self.noctalia_status == noctalia::Status::NotRegistered
            && self.noctalia_home.is_some()
        {
            let label = if self.noctalia_connecting {
                "Conectando…"
            } else {
                "Conectar con Noctalia"
            };
            let mut connect_button = button(text(label).size(12))
                .padding(Padding::from([4, 10]))
                .style(theme::chip_button_style(self.palette, false));
            if !self.noctalia_connecting {
                connect_button = connect_button.on_press(Message::SettingsNoctaliaConnect);
            }
            ext_section = ext_section.push(
                row![space::horizontal(), connect_button]
                    .width(Length::Fill)
                    .align_y(Alignment::Center),
            );
        }

        let ext_section = ext_section.push(
            text_input(&self.theme_path_placeholder, &self.config.external_theme_path)
                .on_input(Message::SettingsExternalPathChanged)
                .padding(Padding::from([6, 10]))
                .size(12)
                .style(theme::text_input_style(self.palette)),
        );

        let auto_format = self.config.auto_format_markdown;
        let auto_format_label = if auto_format {
            "Activado"
        } else {
            "Desactivado"
        };
        let markdown_row = row![
            text("Formatear Markdown automáticamente")
                .size(12)
                .color(self.palette.text_muted),
            space::horizontal(),
            button(text(auto_format_label).size(12))
                .padding(Padding::from([4, 10]))
                .style(theme::chip_button_style(self.palette, auto_format))
                .on_press(Message::SettingsToggleAutoFormatMarkdown),
        ]
        .align_y(Alignment::Center);

        let mime_enabled = !self.mime_busy && self.mime_env.is_some();
        let (mime_status_text, mime_status_color) = match &self.mime_feedback {
            Some(Ok(msg)) => (msg.clone(), self.palette.accent_opaque),
            Some(Err(err)) => (err.clone(), self.palette.danger),
            None if self.mime_env.is_none() => (
                "Desactivado en instancia aislada (NOTA_CONFIG_DIR)".to_string(),
                self.palette.text_muted,
            ),
            None if self.mime_status.all_default() => (
                "Predeterminada para todos los formatos compatibles".to_string(),
                self.palette.accent_opaque,
            ),
            None if self.mime_status.active_count() > 0 => (
                format!(
                    "Predeterminada para {} de 4 categorías",
                    self.mime_status.active_count()
                ),
                self.palette.accent_opaque,
            ),
            None if self.mime_status.any_default() => (
                "Predeterminada parcialmente".to_string(),
                self.palette.accent_opaque,
            ),
            None => (
                "No es la aplicación predeterminada".to_string(),
                self.palette.text_muted,
            ),
        };

        let mut mime_header = row![
            text("Aplicación predeterminada")
                .size(12)
                .color(self.palette.text_muted),
            space::horizontal(),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        if !self.mime_status.all_default() {
            let mut set_all_btn = button(text("Usar para todos").size(12))
                .padding(Padding::from([4, 10]))
                .style(theme::chip_button_style(self.palette, false));
            if mime_enabled {
                set_all_btn = set_all_btn.on_press(Message::SettingsMimeSetAll);
            }
            mime_header = mime_header.push(set_all_btn);
        }

        if self.mime_status.any_default() {
            let mut clear_btn = button(text("Quitar").size(12))
                .padding(Padding::from([4, 10]))
                .style(theme::chip_button_style(self.palette, false));
            if mime_enabled {
                clear_btn = clear_btn.on_press(Message::SettingsMimeClearAll);
            }
            mime_header = mime_header.push(clear_btn);
        }

        let mime_grid = column![
            row![
                self.settings_mime_chip(MimeCategory::Text, mime_enabled),
                self.settings_mime_chip(MimeCategory::Data, mime_enabled),
            ]
            .spacing(6)
            .width(Length::Fill),
            row![
                self.settings_mime_chip(MimeCategory::Code, mime_enabled),
                self.settings_mime_chip(MimeCategory::Web, mime_enabled),
            ]
            .spacing(6)
            .width(Length::Fill),
        ]
        .spacing(6);

        let mime_section = column![
            mime_header,
            text(mime_status_text).size(11).color(mime_status_color),
            mime_grid,
        ]
        .spacing(6);

        let body = scrollable(
            column![
                markdown_row,
                rule::horizontal(1),
                mime_section,
                rule::horizontal(1),
                ext_section,
                rule::horizontal(1),
                text("Tema").size(12).color(self.palette.text_muted),
                preset_rows,
                rule::horizontal(1),
                text("Opacidad del fondo").size(12).color(self.palette.text_muted),
                opacity_row,
                text("Tamaño de texto").size(12).color(self.palette.text_muted),
                font_size_row,
                text("Fuente").size(12).color(self.palette.text_muted),
                font_chips,
                font_input,
                rule::horizontal(1),
                text("Colores (hex #RRGGBB)").size(12).color(self.palette.text_muted),
                color_grid,
            ]
            .spacing(10)
            .padding(Padding::new(0.0).right(8.0)),
        )
        .width(Length::Fill)
        .height(Length::Fill);

        let card = container(
            column![
                row![
                    text("Configuración").size(16),
                    space::horizontal(),
                    text("Vista previa en vivo")
                        .size(12)
                        .color(self.palette.accent_opaque),
                ]
                .align_y(Alignment::Center),
                body,
                rule::horizontal(1),
                row![
                    button(text("Restablecer").size(13))
                        .padding(Padding::from([7, 12]))
                        .style(theme::modal_button_style(self.palette, false, false))
                        .on_press(Message::SettingsReset),
                    space::horizontal(),
                    button(text("Cancelar").size(13))
                        .padding(Padding::from([7, 14]))
                        .style(theme::modal_button_style(self.palette, false, false))
                        .on_press(Message::SettingsCancel),
                    button(text("Guardar").size(13))
                        .padding(Padding::from([7, 14]))
                        .style(theme::modal_button_style(self.palette, true, false))
                        .on_press(Message::SettingsSave),
                ]
                .spacing(8)
                .width(Length::Fill),
            ]
            .spacing(12)
            .width(Length::Fill)
            .height(Length::Fill),
        )
        .width(450)
        .height(Length::Fill)
        .max_height(490)
        .padding(18)
        .style(theme::popup_container(self.palette));

        mouse_area(
            container(card)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(24)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .style(theme::transparent_backdrop()),
        )
        .on_press(Message::Noop)
        .into()
    }

    fn settings_theme_chip(&self, preset: ThemePreset) -> Element<'_, Message> {
        let selected = self.config.colors == preset.to_colors();
        let bg = theme::parse_hex_color(preset.background, self.palette.bar_opaque);
        let accent = theme::parse_hex_color(preset.accent, self.palette.accent_opaque);

        let content = row![
            container(space().width(10).height(10))
                .style(theme::swatch_container(bg, accent)),
            text(preset.name).size(12),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        button(content)
            .width(Length::Fill)
            .padding(Padding::from([6, 8]))
            .style(theme::chip_button_style(self.palette, selected))
            .on_press(Message::SettingsSelectPreset(preset))
            .into()
    }

    fn settings_font_chip(&self, name: &'static str) -> Element<'_, Message> {
        let selected = self.config.font.trim().eq_ignore_ascii_case(name);
        button(text(name).size(12))
            .padding(Padding::from([5, 10]))
            .style(theme::chip_button_style(self.palette, selected))
            .on_press(Message::SettingsFontChanged(name.to_string()))
            .into()
    }

    fn settings_mime_chip(&self, category: MimeCategory, enabled: bool) -> Element<'_, Message> {
        let state = self.mime_status.state_for(category);
        let selected = state == CategoryState::All;
        let label = match state {
            CategoryState::Partial => format!("{} (parcial)", mime_assoc::label_for(category)),
            _ => mime_assoc::label_for(category).to_string(),
        };
        let mut chip = button(text(label).size(12))
            .width(Length::Fill)
            .padding(Padding::from([5, 10]))
            .style(theme::chip_button_style(self.palette, selected));
        if enabled {
            chip = chip.on_press(Message::SettingsMimeToggleCategory(category));
        }
        chip.into()
    }

    fn settings_color_field<'a>(
        &self,
        label: &'a str,
        field: ColorField,
        value: &str,
    ) -> Element<'a, Message> {
        let preview = theme::parse_hex_color(value, self.palette.bar_opaque);
        row![
            container(space().width(16).height(16))
                .style(theme::swatch_container(preview, self.palette.border_subtle)),
            text(label).size(12).width(44).color(self.palette.text_muted),
            text_input("#RRGGBB", value)
                .on_input(move |v| Message::SettingsColorChanged(field, v))
                .padding(Padding::from([5, 8]))
                .size(12)
                .width(Length::Fill)
                .style(theme::text_input_style(self.palette)),
        ]
        .spacing(6)
        .width(Length::Fill)
        .align_y(Alignment::Center)
        .into()
    }

    fn refresh_appearance(&mut self) {
        let ext = if self.config.follow_external_theme {
            self.external_theme.as_ref()
        } else {
            None
        };
        self.palette = Palette::from_effective(&self.config, ext, self.system_theme_is_dark);
        let font_name = ext
            .and_then(|t| t.font.as_deref())
            .unwrap_or(&self.config.font);
        self.font = theme::resolve_font(font_name);
    }

    /// Tamaño configurado (o el del tema externo) sin el zoom de sesión.
    fn base_font_size(&self) -> f32 {
        if self.config.follow_external_theme {
            if let Some(size) = self.external_theme.as_ref().and_then(|t| t.font_size) {
                return size;
            }
        }
        self.config.font_size
    }

    fn effective_font_size(&self) -> f32 {
        (self.base_font_size() + self.zoom_delta).clamp(MIN_FONT_SIZE, MAX_FONT_SIZE)
    }

    fn enable_spell(&mut self) -> Task<Message> {
        self.spell.enabled = true;
        self.status_message = Some("Corrector activo · F7 lo apaga".to_string());
        self.refresh_spell_hint()
    }

    /// Marca la palabra mal escrita bajo el cursor y pide sus sugerencias en segundo plano
    /// (una palabra larga puede tardar más de 100 ms).
    fn refresh_spell_hint(&mut self) -> Task<Message> {
        let Some(dict) = self.spell.dict.clone().filter(|_| self.spell.enabled) else {
            self.spell.hint = None;
            return Task::none();
        };
        let position = self.content.cursor().position;
        let word = self.content.line(position.line).and_then(|line| {
            let text = line.text;
            let range = spell::word_at(&text, position.column)?;
            Some(text[range].to_string())
        });
        let Some(word) = word.filter(|w| !dict.is_correct(w)) else {
            self.spell.hint = None;
            return Task::none();
        };
        if self.spell.hint.as_ref().is_some_and(|(cached, _)| *cached == word) {
            return Task::none();
        }
        self.spell.hint = Some((word.clone(), None));
        Task::perform(
            async move {
                let suggestions = dict.suggestions(&word);
                (word, suggestions)
            },
            |(word, suggestions)| Message::SpellSuggested(word, suggestions),
        )
    }

    /// Cambia el zoom de sesión en `steps` píxeles (positivo agranda) sin salirse de los límites.
    fn apply_zoom(&mut self, steps: f32) {
        let base = self.base_font_size();
        let target = (base + self.zoom_delta + steps).clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
        self.zoom_delta = target - base;
        self.status_message = Some(if self.zoom_delta == 0.0 {
            format!("Fuente: {target:.0} px (tamaño normal)")
        } else {
            format!("Fuente: {target:.0} px · Ctrl+0 restaura")
        });
    }

    fn effective_opacity_percent(&self) -> u8 {
        let opacity = if self.config.follow_external_theme {
            self.external_theme
                .as_ref()
                .and_then(|t| t.opacity)
                .unwrap_or(self.config.opacity)
        } else {
            self.config.opacity
        };
        (opacity.clamp(0.05, 1.0) * 100.0).round() as u8
    }

    fn poll_external_theme_now(&mut self) {
        let Ok(path) = config::resolve_external_theme_path(&self.config) else {
            return;
        };

        match config::poll_external_theme(&path, self.external_theme_sig) {
            ExternalThemePoll::Unchanged => {}
            ExternalThemePoll::Missing => {
                if self.external_theme.is_some() || self.external_theme_sig.is_some() {
                    self.external_theme = None;
                    self.external_theme_sig = None;
                    self.refresh_appearance();
                }
            }
            ExternalThemePoll::Updated(theme, sig) => {
                self.external_theme = Some(theme);
                self.external_theme_sig = Some(sig);
                self.refresh_appearance();
            }
            ExternalThemePoll::Error(err, sig) => {
                self.external_theme_sig = Some(sig);
                self.status_message = Some(err);
            }
        }
    }

    /// Color de texto opaco configurado (usado también en el estilo base de la aplicación).
    pub fn text_color(&self) -> iced::Color {
        self.palette.text_opaque
    }

    /// Tema base de `iced` acorde a la polaridad actual (scrollbars y controles nativos).
    pub fn iced_theme(&self) -> iced::Theme {
        if self.palette.is_dark {
            iced::Theme::TokyoNight
        } else {
            iced::Theme::Light
        }
    }

    fn modal_open(&self) -> bool {
        self.show_settings || self.pending_action.is_some() || self.encoding_prompt.is_some()
    }

    /// El documento actual admite vista formateada solo si su extensión es Markdown.
    fn is_markdown_document(&self) -> bool {
        self.current_path
            .as_deref()
            .is_some_and(md_preview::is_markdown_path)
    }

    fn set_markdown_mode(&mut self, enabled: bool) {
        self.markdown_mode = enabled;
        if enabled {
            self.markdown_items = markdown::parse(&self.content.text()).collect();
        } else {
            self.markdown_items.clear();
        }
    }

    fn focus_editor(&self) -> Task<Message> {
        if self.markdown_mode {
            Task::none()
        } else {
            operation::focus(editor_id())
        }
    }

    /// Indica si `action` debe pedir confirmación antes de ejecutarse.
    ///
    /// Con un archivo con nombre, pregunta si hay cambios sin guardar. Con una nota sin
    /// título solo pregunta «Nuevo», porque es la única acción que borra el borrador;
    /// abrir, cerrar y salir lo conservan en disco.
    fn needs_confirmation_for(&self, action: PendingAction) -> bool {
        if self.current_path.is_some() {
            self.is_dirty
        } else {
            matches!(action, PendingAction::NewFile) && !self.content.text().trim().is_empty()
        }
    }

    fn on_buffer_mutated(&mut self, text: &str) {
        self.is_dirty = text != self.saved_text;
        self.line_count = self.content.line_count();
        self.buffer_bytes = text.len();
        self.word_count = count_words(text);
        self.status_message = None;
        if self.current_path.is_none() {
            self.pending_draft_at = Some(Instant::now());
        }
    }

    fn apply_history_snapshot(&mut self, entry: HistoryEntry) {
        let mut next_content = text_editor::Content::with_text(&entry.text);
        next_content.move_to(entry.cursor);
        self.content = next_content;
        self.spell.content_generation += 1;
        let text = self.content.text();
        self.on_buffer_mutated(&text);
    }

    fn flush_draft_if_untitled(&mut self) {
        if self.current_path.is_some() {
            self.pending_draft_at = None;
            return;
        }
        let text = self.content.text();
        let res = if text.is_empty() {
            autosave::delete_draft()
        } else {
            autosave::save_draft(&text)
        };
        if let Err(err) = res {
            self.status_message = Some(err);
        }
        self.pending_draft_at = None;
    }

    /// Empieza una nota sin título.
    ///
    /// Si se venía de una nota sin título (ya confirmada o guardada), su borrador se borra.
    /// Si se venía de un archivo con nombre, el borrador pertenece a otra nota: se recupera
    /// en lugar de borrarlo, porque solo hay un hueco de borrador y el autoguardado lo pisaría.
    fn reset_to_untitled(&mut self) {
        let was_untitled = self.current_path.is_none();
        let mut restored = None;
        let mut draft_error = None;
        if was_untitled {
            draft_error = autosave::delete_draft().err();
        } else {
            match autosave::load_draft() {
                Ok(Some(draft)) if !draft.trim().is_empty() => restored = Some(draft),
                Ok(_) => {}
                Err(err) => draft_error = Some(err),
            }
        }

        self.content = match &restored {
            Some(draft) => text_editor::Content::with_text(draft),
            None => text_editor::Content::new(),
        };
        self.spell.content_generation += 1;
        self.current_path = None;
        self.encoding = DetectedEncoding::Utf8;
        self.line_ending = LineEnding::Lf;
        self.is_dirty = false;
        self.saved_text = self.content.text();
        self.line_count = self.content.line_count();
        self.buffer_bytes = self.saved_text.len();
        self.word_count = count_words(&self.saved_text);
        self.history.clear();
        self.pending_draft_at = None;
        self.set_markdown_mode(false);
        self.status_message = draft_error
            .or_else(|| restored.is_some().then(|| "Borrador restaurado".to_string()));
    }

    fn load_path(&mut self, path: PathBuf) {
        match files::load_file(&path) {
            Ok(loaded) => {
                self.word_count = count_words(&loaded.content);
                self.content = text_editor::Content::with_text(&loaded.content);
                self.spell.content_generation += 1;
                self.line_count = self.content.line_count();
                self.current_path = Some(path);
                self.encoding = loaded.encoding;
                self.line_ending = loaded.line_ending;
                self.is_dirty = false;
                self.saved_text = self.content.text();
                self.buffer_bytes = self.saved_text.len();
                self.history.clear();
                self.pending_draft_at = None;
                self.set_markdown_mode(
                    self.config.auto_format_markdown && self.is_markdown_document(),
                );
                self.status_message = None;
            }
            Err(err) => {
                self.status_message = Some(err);
            }
        }
    }

    fn save_current_or_prompt(&mut self) -> Task<Message> {
        if let Some(path) = self.current_path.clone() {
            self.save_to(path, None)
        } else {
            self.pick_file_to_save()
        }
    }

    /// Guarda en `path` y luego ejecuta `then`; si el guardado cambiaría Windows-1252 a UTF-8, pregunta antes.
    fn save_to(&mut self, path: PathBuf, then: Option<PendingAction>) -> Task<Message> {
        if let Some(offending) = files::char_forcing_utf8(&self.content.text(), self.encoding) {
            self.encoding_prompt = Some(EncodingPrompt {
                path,
                offending,
                then,
            });
            return Task::none();
        }
        self.finish_save(path, then)
    }

    fn finish_save(&mut self, path: PathBuf, then: Option<PendingAction>) -> Task<Message> {
        if self.write_to_path(path) {
            if let Some(action) = then {
                return self.execute_pending_action(action);
            }
        }
        self.focus_editor()
    }

    fn write_to_path(&mut self, path: PathBuf) -> bool {
        let was_untitled = self.current_path.is_none();
        let is_markdown = md_preview::is_markdown_path(&path);
        let text = self.content.text();
        match files::save_file(&path, &text, self.line_ending, self.encoding) {
            Ok(final_encoding) => {
                let changed_encoding = final_encoding != self.encoding;
                let previous_label = self.encoding.label();
                self.current_path = Some(path);
                if !is_markdown {
                    self.set_markdown_mode(false);
                }
                self.encoding = final_encoding;
                self.is_dirty = false;
                self.saved_text = text;
                self.pending_draft_at = None;
                self.status_message = Some(if changed_encoding {
                    format!("Guardado en {} (antes {previous_label})", final_encoding.label())
                } else {
                    "Guardado".to_string()
                });
                // El borrador pertenece a la nota sin título; guardar otro archivo no debe tocarlo.
                if was_untitled {
                    if let Err(err) = autosave::delete_draft() {
                        self.status_message = Some(err);
                    }
                }
                true
            }
            Err(err) => {
                self.status_message = Some(err);
                false
            }
        }
    }

    fn pick_file_to_open(&self) -> Task<Message> {
        let start_dir = self.initial_dialog_dir();
        Task::perform(
            async move {
                file_dialog("Abrir nota", start_dir)
                    .pick_file()
                    .await
                    .map(|handle| handle.path().to_path_buf())
            },
            Message::FilePickedToOpen,
        )
    }

    fn pick_file_to_save(&self) -> Task<Message> {
        let start_dir = self.initial_dialog_dir();
        let default_name = self
            .current_path
            .as_deref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("nota.md")
            .to_string();

        Task::perform(
            async move {
                file_dialog("Guardar nota", start_dir)
                    .set_file_name(&default_name)
                    .save_file()
                    .await
                    .map(|handle| handle.path().to_path_buf())
            },
            Message::FilePickedToSave,
        )
    }

    fn initial_dialog_dir(&self) -> Option<PathBuf> {
        self.current_path
            .as_deref()
            .and_then(|p| p.parent())
            .map(PathBuf::from)
            .or_else(|| std::env::current_dir().ok())
    }

    fn execute_pending_action(&mut self, action: PendingAction) -> Task<Message> {
        match action {
            PendingAction::CloseWindow(id) => window::close(id),
            PendingAction::ExitApp => self.close_main_window(),
            PendingAction::NewFile => {
                self.reset_to_untitled();
                self.focus_editor()
            }
            PendingAction::OpenFile => self.pick_file_to_open(),
        }
    }

    fn close_main_window(&self) -> Task<Message> {
        if let Some(id) = self.window_id {
            window::close(id)
        } else {
            window::oldest().then(|maybe_id| {
                maybe_id.map_or_else(iced::exit, window::close)
            })
        }
    }
}

/// Mapea atajos dentro del editor enfocando primero comandos de aplicación y luego atajos estándar de `iced`.
fn editor_key_binding(key_press: text_editor::KeyPress) -> Option<text_editor::Binding<Message>> {
    if !matches!(key_press.status, text_editor::Status::Focused { .. }) {
        return None;
    }

    if let Some(msg) = map_app_or_undo_shortcut(
        &key_press.key,
        key_press.physical_key,
        key_press.modifiers,
    ) {
        return Some(text_editor::Binding::Custom(msg));
    }

    if matches!(
        key_press.key.as_ref(),
        keyboard::Key::Named(keyboard::key::Named::Escape)
    ) {
        return Some(text_editor::Binding::Custom(Message::EscapePressed));
    }

    if is_spell_toggle(&key_press.key, key_press.modifiers) {
        return Some(text_editor::Binding::Custom(Message::SpellToggle));
    }

    text_editor::Binding::from_key_press(key_press)
}

/// Atajos de aplicación y Undo/Redo capturados cuando el editor tiene foco.
fn map_app_or_undo_shortcut(
    key: &keyboard::Key,
    physical_key: keyboard::key::Physical,
    modifiers: keyboard::Modifiers,
) -> Option<Message> {
    if !modifiers.command() || modifiers.alt() {
        return None;
    }

    match key.to_latin(physical_key) {
        Some('n') if !modifiers.shift() => Some(Message::MenuNew),
        Some('o') if !modifiers.shift() => Some(Message::MenuOpen),
        Some('s') if modifiers.shift() => Some(Message::MenuSaveAs),
        Some('s') if !modifiers.shift() => Some(Message::MenuSave),
        Some('q') if !modifiers.shift() => Some(Message::MenuExit),
        Some(',') if !modifiers.shift() => Some(Message::MenuSettings),
        Some('z') if modifiers.shift() => Some(Message::EditRedo),
        Some('z') if !modifiers.shift() => Some(Message::EditUndo),
        Some('y') if !modifiers.shift() => Some(Message::EditRedo),
        Some('0') if !modifiers.shift() => Some(Message::ZoomReset),
        Some('m') if modifiers.shift() => Some(Message::ToggleMarkdown),
        _ => None,
    }
}

/// Atajos globales cuando el foco no está dentro del editor (p. ej. menús o modal).
fn map_global_shortcut(
    key: &keyboard::Key,
    physical_key: keyboard::key::Physical,
    modifiers: keyboard::Modifiers,
    allow_editor_shortcuts: bool,
) -> Option<Message> {
    if matches!(key.as_ref(), keyboard::Key::Named(keyboard::key::Named::Escape)) {
        return Some(Message::EscapePressed);
    }

    if !allow_editor_shortcuts {
        return None;
    }

    if is_spell_toggle(key, modifiers) {
        return Some(Message::SpellToggle);
    }

    if let Some(msg) = map_app_or_undo_shortcut(key, physical_key, modifiers) {
        return Some(msg);
    }

    if !modifiers.command() || modifiers.alt() {
        return None;
    }

    match key.to_latin(physical_key) {
        Some('a') if !modifiers.shift() => Some(Message::EditSelectAll),
        Some('c') if !modifiers.shift() => Some(Message::EditCopy),
        Some('x') if !modifiers.shift() => Some(Message::EditCut),
        Some('v') if !modifiers.shift() => Some(Message::EditPaste),
        _ => None,
    }
}

/// `F7` sin modificadores enciende o apaga el corrector.
fn is_spell_toggle(key: &keyboard::Key, modifiers: keyboard::Modifiers) -> bool {
    modifiers.is_empty() && matches!(key.as_ref(), keyboard::Key::Named(keyboard::key::Named::F7))
}

/// Rueda y modificadores llegan aunque el editor ya haya usado el evento para desplazarse.
fn raw_input_event(event: Event, _status: event::Status, _window: window::Id) -> Option<Message> {
    match event {
        Event::Mouse(mouse::Event::WheelScrolled { delta }) => Some(Message::WheelScrolled(delta)),
        Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
            Some(Message::ModifiersChanged(modifiers))
        }
        _ => None,
    }
}

fn is_coalesceable_edit(action: &text_editor::Action) -> bool {
    matches!(
        action,
        text_editor::Action::Edit(text_editor::Edit::Insert(c)) if !c.is_whitespace()
    )
}

fn load_initial_external_theme(
    config: &Config,
) -> (Option<ExternalTheme>, Option<FileSignature>, Option<String>) {
    if !config.follow_external_theme {
        return (None, None, None);
    }
    let Ok(path) = config::resolve_external_theme_path(config) else {
        return (None, None, None);
    };
    match config::poll_external_theme(&path, None) {
        ExternalThemePoll::Updated(theme, sig) => (Some(theme), Some(sig), None),
        ExternalThemePoll::Error(err, sig) => (None, Some(sig), Some(err)),
        ExternalThemePoll::Missing | ExternalThemePoll::Unchanged => (None, None, None),
    }
}

fn count_words(text: &str) -> usize {
    text.split_whitespace().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cursor_at(line: usize, column: usize) -> text_editor::Cursor {
        text_editor::Cursor {
            position: text_editor::Position { line, column },
            selection: None,
        }
    }

    #[test]
    fn undo_stack_coalesces_typing_and_redoes() {
        let mut stack = UndoStack::default();
        let t0 = Instant::now();

        stack.record_edit(
            HistoryEntry {
                text: String::new(),
                cursor: cursor_at(0, 0),
            },
            true,
            t0,
        );
        // Segunda letra en < 500ms se agrupa con la primera
        stack.record_edit(
            HistoryEntry {
                text: "h".to_string(),
                cursor: cursor_at(0, 1),
            },
            true,
            t0 + Duration::from_millis(80),
        );

        let undone = stack
            .undo(HistoryEntry {
                text: "ho".to_string(),
                cursor: cursor_at(0, 2),
            })
            .expect("should undo burst");
        assert_eq!(undone.text, "");

        let redone = stack.redo(undone).expect("should redo burst");
        assert_eq!(redone.text, "ho");
    }

    #[test]
    fn editor_content_roundtrips_text_for_dirty_baseline() {
        for sample in ["", "abc", "abc\n", "uno\ndos\n\n", "  sangría\tfinal  "] {
            let content: text_editor::Content = text_editor::Content::with_text(sample);
            assert_eq!(content.text(), sample, "round-trip de {sample:?}");
        }
    }

    /// Estado sin título con texto, sin leer el borrador real del usuario.
    fn untitled_state_with(text_value: &str) -> NotaState {
        let missing = std::env::temp_dir().join("nota_test_no_existe_nunca.md");
        let (mut state, _) = NotaState::boot(Config::default(), None, Some(missing));
        state.current_path = None;
        state.content = text_editor::Content::with_text(text_value);
        state.saved_text = state.content.text();
        state
    }

    #[test]
    fn new_on_untitled_note_with_text_asks_first() {
        let mut state = untitled_state_with("idea importante");
        let _ = state.update(Message::MenuNew);
        assert_eq!(state.pending_action, Some(PendingAction::NewFile));
        assert_eq!(state.content.text(), "idea importante");
    }

    #[test]
    fn untitled_note_only_asks_on_new() {
        let state = untitled_state_with("algo");
        assert!(state.needs_confirmation_for(PendingAction::NewFile));
        assert!(!state.needs_confirmation_for(PendingAction::OpenFile));
        assert!(!state.needs_confirmation_for(PendingAction::ExitApp));

        let blank = untitled_state_with("  \n\t");
        assert!(!blank.needs_confirmation_for(PendingAction::NewFile));
    }

    #[test]
    fn save_from_untitled_prompt_resumes_only_after_saving() {
        let mut state = untitled_state_with("borrador");
        let _ = state.update(Message::MenuNew);
        let _ = state.update(Message::ConfirmSaveAndContinue);
        assert_eq!(state.pending_action, None);
        assert_eq!(state.after_save, Some(PendingAction::NewFile));

        // Cancelar el diálogo no debe crear la nota nueva ni borrar el texto.
        let _ = state.update(Message::FilePickedToSave(None));
        assert_eq!(state.after_save, None);
        assert_eq!(state.content.text(), "borrador");
    }

    #[test]
    fn undo_back_to_saved_text_clears_dirty() {
        let mut state = untitled_state_with("abc");
        state.current_path = Some(std::env::temp_dir().join("nota_test_dirty.md"));
        let _ = state.update(Message::EditorAction(text_editor::Action::Move(
            text_editor::Motion::DocumentEnd,
        )));
        let _ = state.update(Message::EditorAction(text_editor::Action::Edit(
            text_editor::Edit::Insert('d'),
        )));
        assert!(state.is_dirty);
        let _ = state.update(Message::EditUndo);
        assert_eq!(state.content.text(), "abc");
        assert!(!state.is_dirty);
    }

    #[test]
    fn saving_windows1252_with_unmappable_text_asks_first() {
        let dir = std::env::temp_dir().join(format!("nota_enc_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("crear dir temporal");
        let path = dir.join("viejo.txt");
        std::fs::write(&path, [b'C', b'a', b'f', 0xE9]).expect("escribir 1252");

        let (mut state, _) = NotaState::boot(Config::default(), None, Some(path.clone()));
        assert_eq!(state.encoding, DetectedEncoding::Windows1252);
        state.content = text_editor::Content::with_text("Café 🦀");
        state.is_dirty = true;

        let _ = state.update(Message::MenuSave);
        assert_eq!(
            state.encoding_prompt.as_ref().map(|p| p.offending),
            Some('🦀')
        );
        assert_eq!(std::fs::read(&path).expect("leer"), [b'C', b'a', b'f', 0xE9]);

        let _ = state.update(Message::EncodingConfirmUtf8);
        assert!(state.encoding_prompt.is_none());
        assert_eq!(state.encoding, DetectedEncoding::Utf8);
        assert_eq!(std::fs::read_to_string(&path).expect("leer"), "Café 🦀");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Único test que toca el borrador: `.cargo/config.toml` lo aísla en `target/nota-dev`.
    #[test]
    fn new_from_named_file_restores_draft_instead_of_deleting_it() {
        assert!(
            std::env::var_os(config::CONFIG_DIR_ENV).is_some(),
            "cargo test debe definir NOTA_CONFIG_DIR para no tocar el borrador real"
        );
        let draft = autosave::draft_path().expect("ruta de borrador");
        autosave::save_draft_to(&draft, "borrador de otra nota").expect("escribir borrador");

        let (restored, _) = NotaState::boot(Config::default(), None, None);
        assert_eq!(restored.content.text(), "borrador de otra nota");
        assert!(!restored.markdown_mode);

        let dir = std::env::temp_dir().join(format!("nota_new_named_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("crear dir temporal");
        let named = dir.join("archivo.md");
        std::fs::write(&named, "contenido").expect("escribir archivo");

        let (mut state, _) = NotaState::boot(Config::default(), None, Some(named));
        assert!(state.markdown_mode);
        let _ = state.update(Message::MenuNew);

        assert_eq!(state.current_path, None);
        assert_eq!(state.content.text(), "borrador de otra nota");
        assert!(!state.is_dirty);
        assert!(!state.markdown_mode);
        assert!(state.markdown_items.is_empty());
        assert!(draft.exists(), "el borrador no debe borrarse");

        // Ctrl+N ahora sí pregunta, porque la nota sin título tiene texto.
        let _ = state.update(Message::MenuNew);
        assert_eq!(state.pending_action, Some(PendingAction::NewFile));

        let _ = autosave::delete_draft_at(&draft);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn markdown_opens_formatted_and_toggle_preserves_editor_state() {
        let dir = std::env::temp_dir().join(format!("nota_md_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("crear dir temporal");

        let source = "# Título\n\nTexto **fuerte**";
        let md = dir.join("nota.md");
        std::fs::write(&md, source).expect("escribir md");
        let (mut state, init_task) = NotaState::boot(Config::default(), None, Some(md));
        assert!(state.is_markdown_document());
        assert!(state.markdown_mode);
        assert!(!state.markdown_items.is_empty());
        assert_eq!(init_task.units(), 1, "solo se solicita la ventana inicial");

        let initial_cursor = state.content.cursor();
        assert_eq!(state.update(Message::ToggleMarkdown).units(), 1);
        assert!(!state.markdown_mode);
        assert!(state.markdown_items.is_empty());
        assert_eq!(state.content.text(), source);
        assert_eq!(state.content.cursor(), initial_cursor);

        let _ = state.update(Message::EditorAction(text_editor::Action::Move(
            text_editor::Motion::DocumentEnd,
        )));
        let cursor = state.content.cursor();

        let _ = state.update(Message::ToggleMarkdown);
        assert!(state.markdown_mode);
        assert!(!state.markdown_items.is_empty());
        assert_eq!(state.content.text(), source);

        let _ = state.update(Message::ToggleMarkdown);
        assert!(!state.markdown_mode);
        assert!(state.markdown_items.is_empty());
        assert_eq!(state.content.text(), source);
        assert_eq!(state.content.cursor(), cursor);

        let markdown = dir.join("segunda.markdown");
        std::fs::write(&markdown, source).expect("escribir markdown");
        let open_task = state.update(Message::FilePickedToOpen(Some(markdown)));
        assert_eq!(open_task.units(), 0);
        assert!(state.markdown_mode);
        assert!(!state.markdown_items.is_empty());

        let txt = dir.join("nota.txt");
        std::fs::write(&txt, source).expect("escribir txt");
        let _ = state.update(Message::FilePickedToOpen(Some(txt.clone())));
        assert!(!state.markdown_mode);
        assert!(state.markdown_items.is_empty());
        let (txt_state, _) = NotaState::boot(Config::default(), None, Some(txt));
        assert!(!txt_state.markdown_mode);
        assert!(!state.is_markdown_document());
        let _ = state.update(Message::ToggleMarkdown);
        assert!(!state.markdown_mode, "en .txt el interruptor no hace nada");

        let _ = state.update(Message::FilePickedToSave(Some(dir.join("guardada.md"))));
        assert!(state.is_markdown_document());
        assert!(!state.markdown_mode);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn markdown_opens_in_editor_when_auto_format_is_disabled() {
        let dir = std::env::temp_dir().join(format!("nota_md_disabled_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("crear dir temporal");
        let path = dir.join("nota.md");
        std::fs::write(&path, "# Título").expect("escribir md");

        let config = Config {
            auto_format_markdown: false,
            ..Config::default()
        };
        let (mut state, _) = NotaState::boot(config, None, Some(path.clone()));
        assert!(!state.markdown_mode);
        assert!(state.markdown_items.is_empty());

        let _ = state.update(Message::ToggleMarkdown);
        assert!(state.markdown_mode);
        let open_task = state.update(Message::FilePickedToOpen(Some(path)));
        assert_eq!(open_task.units(), 1);
        assert!(!state.markdown_mode);
        assert!(state.markdown_items.is_empty());

        let _ = state.update(Message::MenuSettings);
        let _ = state.update(Message::SettingsToggleAutoFormatMarkdown);
        assert!(state.config.auto_format_markdown);
        assert!(!state.markdown_mode);
        let _ = state.update(Message::SettingsCancel);
        assert!(!state.config.auto_format_markdown);

        let _ = state.update(Message::MenuSettings);
        let _ = state.update(Message::SettingsReset);
        assert!(state.config.auto_format_markdown);
        assert!(!state.markdown_mode);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn word_count_handles_whitespace() {
        assert_eq!(count_words(""), 0);
        assert_eq!(count_words("   \n\t "), 0);
        assert_eq!(count_words("hola   mundo\nesto es nota"), 5);
    }

    #[test]
    fn ctrl_wheel_zooms_within_limits_and_ctrl0_resets() {
        let mut state = untitled_state_with("");
        let base = state.effective_font_size();
        let notch_up = mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 };

        // Sin Ctrl la rueda no cambia la fuente.
        let _ = state.update(Message::WheelScrolled(notch_up));
        assert_eq!(state.effective_font_size(), base);

        let _ = state.update(Message::ModifiersChanged(keyboard::Modifiers::CTRL));
        let _ = state.update(Message::WheelScrolled(notch_up));
        let _ = state.update(Message::WheelScrolled(notch_up));
        assert_eq!(state.effective_font_size(), base + 2.0);

        // El touchpad acumula píxeles hasta completar un paso.
        let half = mouse::ScrollDelta::Pixels { x: 0.0, y: -ZOOM_PIXELS_PER_STEP / 2.0 };
        let _ = state.update(Message::WheelScrolled(half));
        assert_eq!(state.effective_font_size(), base + 2.0);
        let _ = state.update(Message::WheelScrolled(half));
        assert_eq!(state.effective_font_size(), base + 1.0);

        for _ in 0..100 {
            let _ = state.update(Message::WheelScrolled(notch_up));
        }
        assert_eq!(state.effective_font_size(), MAX_FONT_SIZE);
        // Al bajar desde el tope responde enseguida (no acumula zoom "fantasma").
        let _ = state.update(Message::WheelScrolled(mouse::ScrollDelta::Lines { x: 0.0, y: -1.0 }));
        assert_eq!(state.effective_font_size(), MAX_FONT_SIZE - 1.0);

        let _ = state.update(Message::ZoomReset);
        assert_eq!(state.effective_font_size(), base);
        assert_eq!(state.config.font_size, base, "el zoom no toca la configuración");
    }

    #[test]
    fn f7_toggles_spell_check_and_hints_word_under_cursor() {
        let dict = spellbook::Dictionary::new("SET UTF-8\n", "2\nhola\nmundo\n").unwrap();
        let mut state = untitled_state_with("hola mumdo");
        // Diccionario ya cargado: F7 no tiene que buscarlo en el sistema.
        state.spell.dict = Some(SpellDict(Arc::new(dict)));

        let _ = state.update(Message::SpellToggle);
        assert!(state.spell.enabled);
        assert!(state.spell.hint.is_none(), "el cursor está en «hola»");

        let _ = state.update(Message::EditorAction(text_editor::Action::Move(
            text_editor::Motion::DocumentEnd,
        )));
        let (word, _) = state.spell.hint.clone().expect("«mumdo» no está en el diccionario");
        assert_eq!(word, "mumdo");

        let _ = state.update(Message::SpellToggle);
        assert!(!state.spell.enabled);
        assert!(state.spell.hint.is_none());
    }

    #[test]
    fn toggle_theme_mode_persists_and_adapts_external_palette() {
        assert!(
            std::env::var_os(config::CONFIG_DIR_ENV).is_some(),
            "cargo test debe definir NOTA_CONFIG_DIR para no tocar la config real"
        );
        let cfg_path = config::config_path().expect("ruta de config");
        let _ = std::fs::remove_file(&cfg_path);

        let mut state = untitled_state_with("");
        let initial_status = state.status_message.clone();
        state.system_theme_is_dark = Some(true);
        state.refresh_appearance();
        assert!(state.palette.is_dark);
        assert_eq!(state.config.theme_mode, ThemeMode::Auto);

        // Al pulsar pasa a claro y guarda en config.toml sin mostrar aviso en la barra.
        let _ = state.update(Message::ToggleThemeMode);
        assert_eq!(state.config.theme_mode, ThemeMode::Light);
        assert!(!state.palette.is_dark);
        assert_eq!(state.status_message, initial_status);

        // Al recargar la config en una nueva instancia, se mantiene claro aunque el sistema sea oscuro.
        let (reloaded_cfg, warn) = config::load_or_create_at(&cfg_path);
        assert!(warn.is_none());
        assert_eq!(reloaded_cfg.theme_mode, ThemeMode::Light);

        let (mut reopened, _) = NotaState::boot(reloaded_cfg, None, None);
        let _ = reopened.update(Message::SystemThemeChanged(iced::theme::Mode::Dark));
        assert!(!reopened.palette.is_dark);

        // Si cambia la paleta externa, adopta los nuevos colores pero mantiene la elección clara.
        reopened.external_theme = Some(ExternalTheme {
            background: Some("#101b14".to_string()),
            text: Some("#d6e7dc".to_string()),
            accent: Some("#4ade80".to_string()),
            bar: Some("#0c140f".to_string()),
            ..ExternalTheme::default()
        });
        reopened.refresh_appearance();
        assert!(!reopened.palette.is_dark);

        // Pulsar de nuevo vuelve a oscuro y persiste sin mostrar aviso en la barra.
        let reopened_status = reopened.status_message.clone();
        let _ = reopened.update(Message::ToggleThemeMode);
        assert_eq!(reopened.config.theme_mode, ThemeMode::Dark);
        assert!(reopened.palette.is_dark);
        assert_eq!(reopened.status_message, reopened_status);

        let (final_cfg, _) = config::load_or_create_at(&cfg_path);
        assert_eq!(final_cfg.theme_mode, ThemeMode::Dark);
        let _ = std::fs::remove_file(&cfg_path);
    }
}
