use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::NiceEguiApp;
use summertime_dsp::{
    AirMode, BloomMode, DustMode, NoiseMode, Preset, PresetCategory, SummertimeParams, WarmthMode,
    WobbleMode, PRESETS,
};

use crate::params::{
    HostAirMode, HostBloomMode, HostDustMode, HostNoiseMode, HostWarmthMode, HostWobbleMode,
    SummertimeHostParams,
};
use crate::telemetry::UiTelemetry;
use crate::ui_anim::{
    paint_module_title, update_and_paint_module_anim, ModuleAnimState, ModuleKind,
};
use crate::ui_knob::{draw_knob, KnobOutput, KnobState};
use crate::ui_theme::{
    ensure_paper_texture, install_theme, paint_paper_background, ACCENT_AIR, ACCENT_BLOOM,
    ACCENT_DUST, ACCENT_NOISE, ACCENT_WARMTH, ACCENT_WOBBLE, BG_CARD, BG_PAPER, BG_PAPER_RGBA,
    INK_PRIMARY, INK_SECONDARY, MINT_OK, PEACH_CLIP, TRACK_BG,
};
use crate::updater::{
    open_release_page, spawn_check_updates, spawn_download_and_install, CheckOutcome, ReleaseInfo,
    UpdateError, WorkerResult, CURRENT_VERSION, RELEASES_PAGE_URL,
};
use crate::user_presets::{
    delete_user_preset, load_user_presets, open_presets_folder, spawn_save_preset_dialog,
    UserPreset,
};

/// Fixed logical window size required by the `summertime` specification.
pub const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(680.0, 360.0);

const METER_SILENCE_THRESHOLD: f32 = 0.001;
const METER_DECAY_RATE: f32 = 14.0;
const MACRO_KNOB_DIAMETER: f32 = 64.0;
const MIX_KNOB_DIAMETER: f32 = 34.0;
const OUT_KNOB_DIAMETER: f32 = 30.0;
const PRESET_MATCH_TOLERANCE: f32 = 1e-3;
const PRESET_PILL_WIDTH: f32 = 224.0;
const PRESET_PILL_HEIGHT: f32 = 24.0;
const PRESET_DROPDOWN_WIDTH: f32 = 224.0;
const PRESET_PILL_MAX_CHARS: usize = 24;
const PRESET_ROW_MAX_CHARS: usize = 20;
const SCALE_STEPS: [f32; 4] = [1.0, 1.15, 1.3, 1.5];
const MAX_UNDO_STEPS: usize = 64;
const PRESET_CATEGORY_ORDER: [PresetCategory; 5] = [
    PresetCategory::Init,
    PresetCategory::DrumBus,
    PresetCategory::Melodic,
    PresetCategory::Bass,
    PresetCategory::Master,
];

/// Custom `680x360` minimalist lo-fi editor rendered with `egui::Painter`.
pub struct SummertimeEditor {
    params: Arc<SummertimeHostParams>,
    telemetry: Arc<UiTelemetry>,
    open_state: Option<OpenEditorState>,
    modules: [ModuleUiState; 6],
    out_knob: KnobState,
    out_meter: f32,
    noise_meter: f32,
    last_preset_idx: Option<usize>,
    last_user_preset_name: Option<String>,
    preset_dropdown_open: bool,
    pending_delete_user_preset: Option<usize>,
    user_presets: Vec<UserPreset>,
    skipped_user_presets: usize,
    user_presets_dirty: Arc<AtomicBool>,
    current_zoom: f32,
    has_resized: Option<Arc<AtomicBool>>,
    save_btn_alpha: f32,
    help_hover_t: f32,
    size_hover_t: f32,
    title_hover_t: f32,
    update_modal: Option<UpdateModalState>,
    update_worker: Option<UpdateWorker>,
    undo_stack: Vec<SummertimeParams>,
    redo_stack: Vec<SummertimeParams>,
    gesture_start_snapshot: Option<SummertimeParams>,
}

enum UpdateModalState {
    Prompt,
    Checking,
    UpToDate,
    Available(ReleaseInfo),
    Downloading {
        version: String,
        release_url: String,
    },
    InstallerLaunched {
        version: String,
    },
    Error {
        message: String,
        release_url: String,
    },
}

struct UpdateWorker {
    rx: std::sync::mpsc::Receiver<WorkerResult>,
    cancel: Arc<AtomicBool>,
}

struct OpenEditorState {
    _egui_ctx: egui::Context,
    gui_ctx: GuiContext,
    paper_texture: Option<egui::TextureHandle>,
}

impl SummertimeEditor {
    /// Attaches the flag set once `baseview` delivers an initial `resized` event.
    pub(crate) fn with_has_resized(mut self, has_resized: Arc<AtomicBool>) -> Self {
        self.has_resized = Some(has_resized);
        self
    }
}

#[cfg(target_os = "windows")]
mod win32_paint_guard {
    use std::ffi::c_void;
    use std::ptr;

    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    type Hwnd = *mut c_void;

    const GWLP_WNDPROC: i32 = -4;
    const WM_PAINT: u32 = 0x000F;
    const WM_NCDESTROY: u32 = 0x0082;
    const PROP_NAME: &[u16] = &[
        b'S' as u16,
        b'U' as u16,
        b'M' as u16,
        b'M' as u16,
        b'E' as u16,
        b'R' as u16,
        b'T' as u16,
        b'I' as u16,
        b'M' as u16,
        b'E' as u16,
        b'_' as u16,
        b'P' as u16,
        b'R' as u16,
        b'O' as u16,
        b'C' as u16,
        0,
    ];

    #[link(name = "user32")]
    extern "system" {
        fn GetWindowLongPtrW(hwnd: Hwnd, index: i32) -> isize;
        fn SetWindowLongPtrW(hwnd: Hwnd, index: i32, new_long: isize) -> isize;
        fn CallWindowProcW(
            prev_wnd_func: isize,
            hwnd: Hwnd,
            msg: u32,
            wparam: usize,
            lparam: isize,
        ) -> isize;
        fn DefWindowProcW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
        fn ValidateRect(hwnd: Hwnd, rect: *const c_void) -> i32;
        fn GetPropW(hwnd: Hwnd, name: *const u16) -> *mut c_void;
        fn SetPropW(hwnd: Hwnd, name: *const u16, data: *mut c_void) -> i32;
        fn RemovePropW(hwnd: Hwnd, name: *const u16) -> *mut c_void;
    }

    pub fn install(window: &nice_plug_egui::baseview::WindowContext) {
        let Ok(handle) = window.window_handle() else {
            return;
        };
        let RawWindowHandle::Win32(win32) = handle.as_raw() else {
            return;
        };
        let hwnd = win32.hwnd.get() as Hwnd;
        // SAFETY: `hwnd` is a live child window owned by `baseview` on the GUI thread.
        unsafe {
            if !GetPropW(hwnd, PROP_NAME.as_ptr()).is_null() {
                return;
            }
            let self_proc = subclass_proc as *const () as isize;
            let cur_proc = GetWindowLongPtrW(hwnd, GWLP_WNDPROC);
            if cur_proc == 0 || cur_proc == self_proc {
                return;
            }
            if SetPropW(hwnd, PROP_NAME.as_ptr(), cur_proc as *mut c_void) == 0 {
                return;
            }
            if SetWindowLongPtrW(hwnd, GWLP_WNDPROC, self_proc) == 0 {
                let _ = RemovePropW(hwnd, PROP_NAME.as_ptr());
            }
        }
    }

    unsafe extern "system" fn subclass_proc(
        hwnd: Hwnd,
        msg: u32,
        wparam: usize,
        lparam: isize,
    ) -> isize {
        // SAFETY: `PROP_NAME` was populated with the original `WNDPROC` when subclassed.
        let orig_proc = unsafe { GetPropW(hwnd, PROP_NAME.as_ptr()) } as isize;
        if orig_proc == 0 {
            // SAFETY: Fallback when property is missing during teardown.
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        }
        if msg == WM_NCDESTROY {
            // SAFETY: Clean up our window property and restore `orig_proc` if still topmost.
            unsafe {
                let _ = RemovePropW(hwnd, PROP_NAME.as_ptr());
                let self_proc = subclass_proc as *const () as isize;
                if GetWindowLongPtrW(hwnd, GWLP_WNDPROC) == self_proc {
                    let _ = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, orig_proc);
                }
                return CallWindowProcW(orig_proc, hwnd, msg, wparam, lparam);
            }
        }
        // SAFETY: Forward window message to `baseview`'s original window procedure.
        let res = unsafe { CallWindowProcW(orig_proc, hwnd, msg, wparam, lparam) };
        if msg == WM_PAINT {
            // SAFETY: `baseview` only validates `GetUpdateRect()`, which Windows clips to
            // `parent_hwnd` while enlarging before the host grows its container. Clear the
            // remaining invalid child area to prevent a `WM_PAINT` message-pump flood.
            unsafe {
                let _ = ValidateRect(hwnd, ptr::null());
            }
        }
        res
    }
}

struct ModuleUiState {
    macro_knob: KnobState,
    mix_knob: KnobState,
    anim_state: ModuleAnimState,
    bypass_t: f32,
}

impl ModuleUiState {
    fn from_params(
        macro_param: &FloatParam,
        mix_param: &FloatParam,
        bypass_param: &BoolParam,
    ) -> Self {
        Self {
            macro_knob: KnobState::new(macro_param.modulated_normalized_value()),
            mix_knob: KnobState::new(mix_param.modulated_normalized_value()),
            anim_state: ModuleAnimState::default(),
            bypass_t: if bypass_param.value() { 1.0 } else { 0.0 },
        }
    }
}

impl SummertimeEditor {
    /// Creates a persistent editor state wrapper around shared parameters and telemetry.
    pub fn new(params: Arc<SummertimeHostParams>, telemetry: Arc<UiTelemetry>) -> Self {
        let modules = [
            ModuleUiState::from_params(&params.warmth, &params.warmth_mix, &params.warmth_bypass),
            ModuleUiState::from_params(&params.dust, &params.dust_mix, &params.dust_bypass),
            ModuleUiState::from_params(&params.air, &params.air_mix, &params.air_bypass),
            ModuleUiState::from_params(&params.wobble, &params.wobble_mix, &params.wobble_bypass),
            ModuleUiState::from_params(&params.noise, &params.noise_mix, &params.noise_bypass),
            ModuleUiState::from_params(&params.bloom, &params.bloom_mix, &params.bloom_bypass),
        ];
        let out_knob = KnobState::new(params.out_gain.modulated_normalized_value());
        let lock_out = params.is_lock_out();
        let last_preset_idx = find_matching_preset(&params.to_dsp_params(), lock_out);
        let (user_presets, skipped_user_presets) = load_user_presets();
        let scale = params.get_ui_scale();
        let save_btn_alpha = if last_preset_idx == Some(0) { 0.0 } else { 1.0 };

        Self {
            params,
            telemetry,
            open_state: None,
            modules,
            out_knob,
            out_meter: 0.0,
            noise_meter: 0.0,
            last_preset_idx,
            last_user_preset_name: None,
            preset_dropdown_open: false,
            pending_delete_user_preset: None,
            user_presets,
            skipped_user_presets,
            user_presets_dirty: Arc::new(AtomicBool::new(false)),
            current_zoom: scale,
            has_resized: None,
            save_btn_alpha,
            help_hover_t: 0.0,
            size_hover_t: 0.0,
            title_hover_t: 0.0,
            update_modal: None,
            update_worker: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            gesture_start_snapshot: None,
        }
    }

    fn close_update_modal(&mut self) {
        close_update_modal_state(&mut self.update_modal, &mut self.update_worker);
    }

    fn poll_update_worker(&mut self) {
        let Some(worker) = &self.update_worker else {
            return;
        };
        match worker.rx.try_recv() {
            Ok(WorkerResult::Check(res)) => {
                self.update_worker = None;
                self.update_modal = match res {
                    Ok(CheckOutcome::UpToDate) => Some(UpdateModalState::UpToDate),
                    Ok(CheckOutcome::UpdateAvailable(info)) => {
                        Some(UpdateModalState::Available(info))
                    }
                    Err(UpdateError::Cancelled) => None,
                    Err(err) => Some(UpdateModalState::Error {
                        message: err.user_message().to_owned(),
                        release_url: RELEASES_PAGE_URL.to_owned(),
                    }),
                };
            }
            Ok(WorkerResult::DownloadAndLaunch(res)) => {
                self.update_worker = None;
                let fallback_url = match &self.update_modal {
                    Some(UpdateModalState::Downloading { release_url, .. }) => release_url.clone(),
                    Some(UpdateModalState::Available(info)) => info.html_url.clone(),
                    _ => RELEASES_PAGE_URL.to_owned(),
                };
                self.update_modal = match res {
                    Ok(version) => Some(UpdateModalState::InstallerLaunched { version }),
                    Err(UpdateError::Cancelled) => None,
                    Err(err) => Some(UpdateModalState::Error {
                        message: err.user_message().to_owned(),
                        release_url: fallback_url,
                    }),
                };
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.update_worker = None;
                self.update_modal = Some(UpdateModalState::Error {
                    message: "update check failed".to_owned(),
                    release_url: RELEASES_PAGE_URL.to_owned(),
                });
            }
        }
    }

    fn push_undo(&mut self, snapshot: SummertimeParams) {
        if self.undo_stack.last() == Some(&snapshot) {
            return;
        }
        if self.undo_stack.len() >= MAX_UNDO_STEPS {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(snapshot);
        self.redo_stack.clear();
    }
}

impl NiceEguiApp for SummertimeEditor {
    fn build(
        &mut self,
        egui_ctx: egui::Context,
        nice_gui_ctx: GuiContext,
        frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        install_theme(&egui_ctx);
        let scale = self.params.get_ui_scale();
        self.current_zoom = scale;
        if (egui_ctx.zoom_factor() - scale).abs() > 1e-4 {
            egui_ctx.set_zoom_factor(scale);
        }
        #[cfg(target_os = "windows")]
        win32_paint_guard::install(frame.baseview_window());
        frame.set_clear_color(BG_PAPER_RGBA);
        let (user_presets, skipped_user_presets) = load_user_presets();
        self.user_presets = user_presets;
        self.skipped_user_presets = skipped_user_presets;
        self.open_state = Some(OpenEditorState {
            _egui_ctx: egui_ctx,
            gui_ctx: nice_gui_ctx,
            paper_texture: None,
        });
        Ok(())
    }

    fn resized(&mut self, _size: nice_plug_egui::baseview::WindowSize) {
        if let Some(has_resized) = &self.has_resized {
            has_resized.store(true, Ordering::Release);
        }
    }

    fn editor_closed(&mut self) {
        self.open_state = None;
        self.preset_dropdown_open = false;
        self.pending_delete_user_preset = None;
        self.close_update_modal();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut nice_plug_egui::Frame) {
        self.poll_update_worker();
        let Some(state) = self.open_state.as_mut() else {
            return;
        };

        if self.user_presets_dirty.swap(false, Ordering::AcqRel) {
            let (presets, skipped) = load_user_presets();
            self.user_presets = presets;
            self.skipped_user_presets = skipped;
        }

        let setter = state.gui_ctx.param_setter();
        let before_frame = self.params.to_dsp_params();

        let undo_pressed =
            ui.input(|i| i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::Z));
        let redo_pressed = ui.input(|i| {
            (i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::Z))
                || (i.modifiers.command && i.key_pressed(egui::Key::Y))
        });

        if undo_pressed {
            if let Some(prev) = self.undo_stack.pop() {
                self.redo_stack.push(before_frame);
                apply_params_snapshot(&self.params, &setter, &prev, false);
            }
        } else if redo_pressed {
            if let Some(next) = self.redo_stack.pop() {
                self.undo_stack.push(before_frame);
                apply_params_snapshot(&self.params, &setter, &next, false);
            }
        }

        let dt = ui.input(|i| i.unstable_dt).clamp(1.0 / 120.0, 0.05);

        let (raw_out, raw_noise) = self.telemetry.take_peaks();
        let decay = (-dt * METER_DECAY_RATE).exp();
        self.out_meter = decay_meter(self.out_meter, raw_out, decay);
        self.noise_meter = decay_meter(self.noise_meter, raw_noise, decay);

        let signal_active =
            self.out_meter > METER_SILENCE_THRESHOLD || self.noise_meter > METER_SILENCE_THRESHOLD;
        let bypassed = self.params.bypass.value();

        let was_dropdown_open = self.preset_dropdown_open;
        if self.preset_dropdown_open && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.preset_dropdown_open = false;
        }

        let mut interacting = false;
        let mut animating = false;
        let mut any_module_active = false;
        let mut preset_applied = false;

        let lock_out = self.params.is_lock_out();
        let mut discrete_changed = false;

        let panel_frame = egui::Frame::NONE.fill(BG_PAPER).inner_margin(egui::Margin {
            left: 16,
            right: 16,
            top: 10,
            bottom: 0,
        });

        egui::CentralPanel::default()
            .frame(panel_frame)
            .show(ui, |ui| {
                let bg_rect = ui.ctx().content_rect();
                let texture = ensure_paper_texture(ui.ctx(), &mut state.paper_texture);
                paint_paper_background(ui.painter(), bg_rect, texture);

                ui.visuals_mut().override_text_color = Some(INK_PRIMARY);

                let current_dsp = self.params.to_dsp_params();
                let preset_display = resolve_preset_display(
                    &current_dsp,
                    &self.user_presets,
                    &mut self.last_preset_idx,
                    &mut self.last_user_preset_name,
                    lock_out,
                );
                let save_target = if preset_display.exact_match == Some(0) {
                    0.0
                } else {
                    1.0
                };
                self.save_btn_alpha +=
                    (save_target - self.save_btn_alpha) * (1.0 - (-dt * 12.0).exp());
                if (self.save_btn_alpha - save_target).abs() > 1e-3 {
                    animating = true;
                } else {
                    self.save_btn_alpha = save_target;
                }

                let (preset_rect, header_action) = draw_header(
                    ui,
                    self.out_meter,
                    preset_display.label.as_ref(),
                    self.preset_dropdown_open,
                    self.save_btn_alpha,
                    self.update_modal.is_some(),
                    &mut self.title_hover_t,
                    dt,
                );
                if self.title_hover_t > 0.01 && self.title_hover_t < 0.99 {
                    animating = true;
                }

                let mut toggled_dropdown = false;
                match header_action {
                    HeaderAction::None => {}
                    HeaderAction::ToggleUpdateModal => {
                        self.preset_dropdown_open = false;
                        if self.update_modal.is_some() {
                            close_update_modal_state(
                                &mut self.update_modal,
                                &mut self.update_worker,
                            );
                        } else {
                            self.update_modal = Some(UpdateModalState::Prompt);
                        }
                    }
                    HeaderAction::PrevPreset => {
                        let target_idx = next_preset_index(self.last_preset_idx, -1);
                        apply_preset(&self.params, &setter, &PRESETS[target_idx], lock_out);
                        self.last_preset_idx = Some(target_idx);
                        self.last_user_preset_name = None;
                        self.preset_dropdown_open = false;
                        close_update_modal_state(&mut self.update_modal, &mut self.update_worker);
                        preset_applied = true;
                        discrete_changed = true;
                    }
                    HeaderAction::NextPreset => {
                        let target_idx = next_preset_index(self.last_preset_idx, 1);
                        apply_preset(&self.params, &setter, &PRESETS[target_idx], lock_out);
                        self.last_preset_idx = Some(target_idx);
                        self.last_user_preset_name = None;
                        self.preset_dropdown_open = false;
                        close_update_modal_state(&mut self.update_modal, &mut self.update_worker);
                        preset_applied = true;
                        discrete_changed = true;
                    }
                    HeaderAction::ToggleDropdown => {
                        self.preset_dropdown_open = !self.preset_dropdown_open;
                        if self.preset_dropdown_open {
                            close_update_modal_state(
                                &mut self.update_modal,
                                &mut self.update_worker,
                            );
                        }
                        toggled_dropdown = true;
                    }
                    HeaderAction::SavePreset => {
                        spawn_save_preset_dialog(current_dsp, self.user_presets_dirty.clone());
                        self.preset_dropdown_open = false;
                    }
                }

                if self.preset_dropdown_open {
                    let (dropdown_rect, dropdown_action) = draw_preset_dropdown(
                        ui,
                        preset_rect,
                        preset_display.exact_match,
                        self.last_preset_idx,
                        &self.user_presets,
                        self.skipped_user_presets,
                        preset_display.exact_user_idx,
                    );
                    match dropdown_action {
                        DropdownAction::SelectBuiltin(idx) => {
                            apply_preset(&self.params, &setter, &PRESETS[idx], lock_out);
                            self.last_preset_idx = Some(idx);
                            self.last_user_preset_name = None;
                            self.preset_dropdown_open = false;
                            preset_applied = true;
                            discrete_changed = true;
                        }
                        DropdownAction::SelectUser(idx) => {
                            if let Some(up) = self.user_presets.get(idx) {
                                apply_params_snapshot(&self.params, &setter, &up.params, lock_out);
                                self.last_preset_idx = None;
                                self.last_user_preset_name = Some(up.name.clone());
                                self.preset_dropdown_open = false;
                                preset_applied = true;
                                discrete_changed = true;
                            }
                        }
                        DropdownAction::DeleteUser(idx) => {
                            if idx < self.user_presets.len() {
                                self.pending_delete_user_preset = Some(idx);
                                self.preset_dropdown_open = false;
                            }
                        }
                        DropdownAction::OpenFolder => {
                            open_presets_folder();
                            self.preset_dropdown_open = false;
                        }
                        DropdownAction::None => {
                            if was_dropdown_open && !toggled_dropdown {
                                let clicked_outside = ui.input(|i| {
                                    i.pointer.any_pressed()
                                        && i.pointer.interact_pos().is_some_and(|pos| {
                                            !preset_rect.contains(pos)
                                                && !dropdown_rect.contains(pos)
                                        })
                                });
                                if clicked_outside {
                                    self.preset_dropdown_open = false;
                                }
                            }
                        }
                    }
                }

                ui.add_space(6.0);
                draw_subtle_rule(ui);
                ui.add_space(16.0);

                let (hero_interacting, hero_animating, hero_module_active, hero_discrete) =
                    draw_hero(
                        ui,
                        &self.params,
                        &mut self.modules,
                        self.noise_meter,
                        bypassed,
                        &setter,
                        dt,
                    );
                interacting |= hero_interacting;
                animating |= hero_animating;
                any_module_active |= hero_module_active;
                discrete_changed |= hero_discrete;

                if let Some(del_idx) = self.pending_delete_user_preset {
                    if let Some(up) = self.user_presets.get(del_idx) {
                        if let Some(confirmed) = draw_delete_confirm_modal(ui, &up.name) {
                            if confirmed {
                                let _ = delete_user_preset(&up.path);
                                let (presets, skipped) = load_user_presets();
                                self.user_presets = presets;
                                self.skipped_user_presets = skipped;
                            }
                            self.pending_delete_user_preset = None;
                        }
                    } else {
                        self.pending_delete_user_preset = None;
                    }
                }

                if let Some(modal_state) = &self.update_modal {
                    let modal_action = draw_update_modal(ui, modal_state);
                    match modal_action {
                        UpdateModalAction::None => {}
                        UpdateModalAction::Close => close_update_modal_state(
                            &mut self.update_modal,
                            &mut self.update_worker,
                        ),
                        UpdateModalAction::StartCheck => {
                            close_update_modal_state(
                                &mut self.update_modal,
                                &mut self.update_worker,
                            );
                            let cancel = Arc::new(AtomicBool::new(false));
                            let rx = spawn_check_updates(cancel.clone(), ui.ctx().clone());
                            self.update_worker = Some(UpdateWorker { rx, cancel });
                            self.update_modal = Some(UpdateModalState::Checking);
                        }
                        UpdateModalAction::DownloadAndInstall => {
                            if let Some(UpdateModalState::Available(release)) =
                                self.update_modal.take()
                            {
                                let version = release.version.clone();
                                let release_url = release.html_url.clone();
                                let cancel = Arc::new(AtomicBool::new(false));
                                let rx = spawn_download_and_install(
                                    release,
                                    cancel.clone(),
                                    ui.ctx().clone(),
                                );
                                self.update_worker = Some(UpdateWorker { rx, cancel });
                                self.update_modal = Some(UpdateModalState::Downloading {
                                    version,
                                    release_url,
                                });
                            }
                        }
                        UpdateModalAction::OpenReleasePage(url) => {
                            if let Err(err) = open_release_page(&url) {
                                self.update_modal = Some(UpdateModalState::Error {
                                    message: err.user_message().to_owned(),
                                    release_url: url,
                                });
                            } else {
                                close_update_modal_state(
                                    &mut self.update_modal,
                                    &mut self.update_worker,
                                );
                            }
                        }
                    }
                }

                let mut requested_next_size = false;
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.add_space(9.0);
                    let footer = draw_footer(
                        ui,
                        &self.params.out_gain,
                        &mut self.out_knob,
                        lock_out,
                        self.current_zoom,
                        &mut self.help_hover_t,
                        &mut self.size_hover_t,
                        &setter,
                        dt,
                    );
                    if footer.toggled_lock {
                        self.params.set_lock_out(!lock_out);
                    }
                    if footer.clicked_size {
                        requested_next_size = true;
                    }
                    if (self.help_hover_t > 0.01 && self.help_hover_t < 0.99)
                        || (self.size_hover_t > 0.01 && self.size_hover_t < 0.99)
                    {
                        animating = true;
                    }
                    interacting |= footer.out_knob.interacting;
                    animating |= footer.out_knob.animating;
                    ui.add_space(9.0);
                    draw_subtle_rule(ui);
                });

                if requested_next_size {
                    let next = next_ui_scale(self.current_zoom);
                    self.params.set_ui_scale(next);
                    self.current_zoom = next;
                    ui.ctx().set_zoom_factor(next);
                }
            });

        if !undo_pressed && !redo_pressed {
            if interacting {
                if self.gesture_start_snapshot.is_none() {
                    self.gesture_start_snapshot = Some(before_frame);
                }
            } else {
                let after_frame = self.params.to_dsp_params();
                if let Some(start) = self.gesture_start_snapshot.take() {
                    if start != after_frame {
                        self.push_undo(start);
                    }
                } else if discrete_changed && before_frame != after_frame {
                    self.push_undo(before_frame);
                }
            }
        }

        if interacting
            || animating
            || signal_active
            || any_module_active
            || self.preset_dropdown_open
            || preset_applied
        {
            ui.ctx().request_repaint();
        } else if self.update_worker.is_some() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(50));
        }
    }
}

fn decay_meter(prev: f32, raw: f32, decay: f32) -> f32 {
    let next = raw.max(prev * decay);
    if next <= METER_SILENCE_THRESHOLD {
        0.0
    } else {
        next
    }
}

fn draw_subtle_rule(ui: &mut egui::Ui) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    let color = TRACK_BG.gamma_multiply(0.85);
    ui.painter().line_segment(
        [rect.left_center(), rect.right_center()],
        egui::Stroke::new(1.0, color),
    );
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HeaderAction {
    None,
    ToggleUpdateModal,
    PrevPreset,
    NextPreset,
    ToggleDropdown,
    SavePreset,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DropdownAction {
    None,
    SelectBuiltin(usize),
    SelectUser(usize),
    DeleteUser(usize),
    OpenFolder,
}

#[allow(clippy::too_many_arguments)]
fn draw_header(
    ui: &mut egui::Ui,
    out_meter: f32,
    preset_label: &str,
    dropdown_open: bool,
    save_btn_alpha: f32,
    update_open: bool,
    title_hover_t: &mut f32,
    dt: f32,
) -> (egui::Rect, HeaderAction) {
    let (header_rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), egui::Sense::hover());

    let title_font = egui::FontId::proportional(16.5);
    let title_galley =
        ui.painter()
            .layout_no_wrap("summertime".to_owned(), title_font, INK_PRIMARY);
    let title_text_pos = egui::pos2(
        header_rect.left(),
        header_rect.center().y - title_galley.size().y * 0.5,
    );
    let title_hit_rect = egui::Rect::from_min_size(title_text_pos, title_galley.size())
        .expand2(egui::vec2(6.0, 3.0));
    let title_resp = ui
        .interact(
            title_hit_rect,
            ui.make_persistent_id("summertime_title_btn"),
            egui::Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let title_target = if update_open || title_resp.hovered() {
        1.0
    } else {
        0.0
    };
    *title_hover_t += (title_target - *title_hover_t) * (1.0 - (-dt * 14.0).exp());
    if (*title_hover_t - title_target).abs() <= 1e-3 {
        *title_hover_t = title_target;
    }

    let preset_rect = egui::Rect::from_center_size(
        header_rect.center(),
        egui::vec2(PRESET_PILL_WIDTH, PRESET_PILL_HEIGHT),
    );
    let arrow_zone_w = 26.0;
    let left_rect = egui::Rect::from_min_max(
        preset_rect.min,
        egui::pos2(preset_rect.left() + arrow_zone_w, preset_rect.bottom()),
    );
    let right_rect = egui::Rect::from_min_max(
        egui::pos2(preset_rect.right() - arrow_zone_w, preset_rect.top()),
        preset_rect.max,
    );
    let center_rect = egui::Rect::from_min_max(
        egui::pos2(left_rect.right(), preset_rect.top()),
        egui::pos2(right_rect.left(), preset_rect.bottom()),
    );

    let left_resp = ui.interact(
        left_rect,
        ui.make_persistent_id("preset_prev_btn"),
        egui::Sense::click(),
    );
    let center_resp = ui.interact(
        center_rect,
        ui.make_persistent_id("preset_dropdown_btn"),
        egui::Sense::click(),
    );
    let right_resp = ui.interact(
        right_rect,
        ui.make_persistent_id("preset_next_btn"),
        egui::Sense::click(),
    );

    let save_rect = egui::Rect::from_center_size(
        egui::pos2(preset_rect.right() + 18.0, preset_rect.center().y),
        egui::vec2(22.0, 22.0),
    );
    let save_resp = if save_btn_alpha > 0.01 {
        Some(ui.interact(
            save_rect,
            ui.make_persistent_id("preset_save_btn"),
            egui::Sense::click(),
        ))
    } else {
        None
    };

    let action = if title_resp.clicked() {
        HeaderAction::ToggleUpdateModal
    } else if left_resp.clicked() {
        HeaderAction::PrevPreset
    } else if right_resp.clicked() {
        HeaderAction::NextPreset
    } else if center_resp.clicked() {
        HeaderAction::ToggleDropdown
    } else if save_resp.as_ref().is_some_and(egui::Response::clicked) {
        HeaderAction::SavePreset
    } else {
        HeaderAction::None
    };

    let painter = ui.painter();

    if *title_hover_t > 0.01 {
        painter.rect_filled(
            title_hit_rect,
            egui::CornerRadius::same(6),
            BG_CARD.gamma_multiply(*title_hover_t),
        );
        painter.rect_stroke(
            title_hit_rect,
            egui::CornerRadius::same(6),
            egui::Stroke::new(1.0, TRACK_BG.gamma_multiply(*title_hover_t)),
            egui::StrokeKind::Inside,
        );
    }
    painter.galley(title_text_pos, title_galley, INK_PRIMARY);

    let pill_border = if dropdown_open || center_resp.hovered() {
        INK_SECONDARY.gamma_multiply(0.55)
    } else {
        TRACK_BG
    };
    painter.rect_filled(preset_rect, egui::CornerRadius::same(12), BG_CARD);
    painter.rect_stroke(
        preset_rect,
        egui::CornerRadius::same(12),
        egui::Stroke::new(1.0, pill_border),
        egui::StrokeKind::Inside,
    );

    if left_resp.hovered() {
        painter.circle_filled(
            left_rect.center() + egui::vec2(1.0, 0.0),
            8.5,
            TRACK_BG.gamma_multiply(0.7),
        );
    }
    if right_resp.hovered() {
        painter.circle_filled(
            right_rect.center() - egui::vec2(1.0, 0.0),
            8.5,
            TRACK_BG.gamma_multiply(0.7),
        );
    }
    if center_resp.hovered() || dropdown_open {
        painter.rect_filled(
            center_rect.shrink2(egui::vec2(1.0, 3.0)),
            egui::CornerRadius::same(6),
            TRACK_BG.gamma_multiply(0.35),
        );
    }

    let divider_color = TRACK_BG.gamma_multiply(0.8);
    painter.line_segment(
        [
            egui::pos2(left_rect.right(), preset_rect.top() + 5.0),
            egui::pos2(left_rect.right(), preset_rect.bottom() - 5.0),
        ],
        egui::Stroke::new(1.0, divider_color),
    );
    painter.line_segment(
        [
            egui::pos2(right_rect.left(), preset_rect.top() + 5.0),
            egui::pos2(right_rect.left(), preset_rect.bottom() - 5.0),
        ],
        egui::Stroke::new(1.0, divider_color),
    );

    let left_stroke = egui::Stroke::new(
        1.3,
        if left_resp.hovered() {
            INK_PRIMARY
        } else {
            INK_SECONDARY
        },
    );
    let right_stroke = egui::Stroke::new(
        1.3,
        if right_resp.hovered() {
            INK_PRIMARY
        } else {
            INK_SECONDARY
        },
    );
    let left_arrow_center = egui::pos2(preset_rect.left() + 14.0, preset_rect.center().y);
    draw_vector_arrow(painter, left_arrow_center, -1.0, left_stroke);

    let text_center_x = (left_rect.right() + right_rect.left()) * 0.5;
    let display_label = truncate_middle(preset_label, PRESET_PILL_MAX_CHARS);
    painter.text(
        egui::pos2(text_center_x, preset_rect.center().y),
        egui::Align2::CENTER_CENTER,
        &display_label,
        egui::FontId::proportional(11.5),
        INK_PRIMARY,
    );

    let right_arrow_center = egui::pos2(preset_rect.right() - 14.0, preset_rect.center().y);
    draw_vector_arrow(painter, right_arrow_center, 1.0, right_stroke);

    if save_btn_alpha > 0.01 {
        let hovered = save_resp.as_ref().is_some_and(egui::Response::hovered);
        if hovered {
            painter.rect_filled(
                save_rect,
                egui::CornerRadius::same(5),
                BG_CARD.gamma_multiply(save_btn_alpha),
            );
        }
        let icon_color = if hovered { INK_PRIMARY } else { INK_SECONDARY };
        draw_floppy_icon(
            painter,
            save_rect.center(),
            icon_color.gamma_multiply(save_btn_alpha),
        );
    }

    let meter_width = 84.0;
    let meter_height = 6.0;
    let meter_rect = egui::Rect::from_min_size(
        egui::pos2(
            header_rect.right() - meter_width,
            header_rect.center().y - meter_height * 0.5,
        ),
        egui::vec2(meter_width, meter_height),
    );
    painter.text(
        egui::pos2(meter_rect.left() - 8.0, header_rect.center().y),
        egui::Align2::RIGHT_CENTER,
        "out",
        egui::FontId::proportional(10.5),
        INK_SECONDARY,
    );
    painter.rect_filled(meter_rect, egui::CornerRadius::same(3), TRACK_BG);

    let fill_frac = if out_meter <= METER_SILENCE_THRESHOLD {
        0.0
    } else {
        ((20.0 * out_meter.log10() + 60.0) / 60.0).clamp(0.0, 1.0)
    };
    if fill_frac > 0.0 {
        let fill_color = if out_meter > 1.0 { PEACH_CLIP } else { MINT_OK };
        let fill_rect = egui::Rect::from_min_size(
            meter_rect.min,
            egui::vec2(meter_rect.width() * fill_frac, meter_rect.height()),
        );
        painter.rect_filled(fill_rect, egui::CornerRadius::same(3), fill_color);
    }

    (preset_rect, action)
}

#[allow(clippy::too_many_arguments)]
fn draw_preset_dropdown(
    ui: &mut egui::Ui,
    preset_rect: egui::Rect,
    exact_match: Option<usize>,
    last_preset_idx: Option<usize>,
    user_presets: &[UserPreset],
    skipped_user_presets: usize,
    exact_user_idx: Option<usize>,
) -> (egui::Rect, DropdownAction) {
    let dropdown_pos = egui::pos2(
        preset_rect.center().x - PRESET_DROPDOWN_WIDTH * 0.5,
        preset_rect.bottom() + 4.0,
    );
    let dropdown_frame = egui::Frame::NONE
        .fill(BG_PAPER)
        .stroke(egui::Stroke::new(1.0, TRACK_BG))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(8, 6))
        .shadow(egui::Shadow {
            offset: [0, 2],
            blur: 8,
            spread: 0,
            color: egui::Color32::from_rgba_unmultiplied(
                INK_PRIMARY.r(),
                INK_PRIMARY.g(),
                INK_PRIMARY.b(),
                20,
            ),
        });

    let area_resp = egui::Area::new(ui.make_persistent_id("preset_dropdown_area"))
        .order(egui::Order::Foreground)
        .fixed_pos(dropdown_pos)
        .movable(false)
        .constrain_to(ui.ctx().content_rect().shrink(4.0))
        .show(ui.ctx(), |ui| {
            dropdown_frame
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                    let row_width = PRESET_DROPDOWN_WIDTH - 16.0;
                    let mut action = DropdownAction::None;

                    egui::ScrollArea::vertical()
                        .max_height(260.0)
                        .show(ui, |ui| {
                            ui.set_width(row_width);
                            for (cat_idx, &category) in PRESET_CATEGORY_ORDER.iter().enumerate() {
                                if cat_idx > 0 {
                                    ui.add_space(2.0);
                                }
                                let (cat_rect, _) = ui.allocate_exact_size(
                                    egui::vec2(row_width, 13.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().text(
                                    egui::pos2(cat_rect.left() + 6.0, cat_rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    category.label(),
                                    egui::FontId::proportional(9.5),
                                    INK_SECONDARY.gamma_multiply(0.8),
                                );

                                for (idx, preset) in PRESETS
                                    .iter()
                                    .enumerate()
                                    .filter(|(_, preset)| preset.category == category)
                                {
                                    let (row_rect, resp) = ui.allocate_exact_size(
                                        egui::vec2(row_width, 18.0),
                                        egui::Sense::click(),
                                    );
                                    let is_exact = exact_match == Some(idx);
                                    let is_last = last_preset_idx == Some(idx);

                                    if resp.hovered() {
                                        ui.painter().rect_filled(
                                            row_rect,
                                            egui::CornerRadius::same(4),
                                            BG_CARD,
                                        );
                                    } else if is_last {
                                        ui.painter().rect_filled(
                                            row_rect,
                                            egui::CornerRadius::same(4),
                                            BG_CARD.gamma_multiply(0.65),
                                        );
                                    }

                                    ui.painter().text(
                                        egui::pos2(row_rect.left() + 8.0, row_rect.center().y),
                                        egui::Align2::LEFT_CENTER,
                                        preset.name,
                                        egui::FontId::proportional(11.5),
                                        INK_PRIMARY,
                                    );

                                    let dot_center =
                                        egui::pos2(row_rect.right() - 10.0, row_rect.center().y);
                                    if is_exact {
                                        ui.painter().circle_filled(dot_center, 2.5, MINT_OK);
                                    } else if is_last {
                                        ui.painter().circle_stroke(
                                            dot_center,
                                            2.5,
                                            egui::Stroke::new(1.1, INK_SECONDARY),
                                        );
                                    }

                                    if resp.clicked() {
                                        action = DropdownAction::SelectBuiltin(idx);
                                    }
                                }
                            }

                            ui.add_space(4.0);
                            draw_subtle_rule(ui);
                            ui.add_space(3.0);

                            let (user_cat_rect, _) = ui.allocate_exact_size(
                                egui::vec2(row_width, 13.0),
                                egui::Sense::hover(),
                            );
                            ui.painter().text(
                                egui::pos2(user_cat_rect.left() + 6.0, user_cat_rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                "user",
                                egui::FontId::proportional(9.5),
                                INK_SECONDARY.gamma_multiply(0.8),
                            );

                            for (u_idx, up) in user_presets.iter().enumerate() {
                                let (row_rect, _) = ui.allocate_exact_size(
                                    egui::vec2(row_width, 18.0),
                                    egui::Sense::hover(),
                                );
                                let del_rect = egui::Rect::from_min_max(
                                    egui::pos2(row_rect.right() - 18.0, row_rect.top()),
                                    row_rect.max,
                                );
                                let select_rect = egui::Rect::from_min_max(
                                    row_rect.min,
                                    egui::pos2(del_rect.left(), row_rect.bottom()),
                                );

                                let select_resp = ui.interact(
                                    select_rect,
                                    ui.make_persistent_id(("user_preset_row", u_idx)),
                                    egui::Sense::click(),
                                );
                                let del_resp = ui.interact(
                                    del_rect,
                                    ui.make_persistent_id(("user_preset_del", u_idx)),
                                    egui::Sense::click(),
                                );

                                if select_resp.hovered() || del_resp.hovered() {
                                    ui.painter().rect_filled(
                                        row_rect,
                                        egui::CornerRadius::same(4),
                                        BG_CARD,
                                    );
                                }
                                ui.painter().text(
                                    egui::pos2(row_rect.left() + 8.0, row_rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    truncate_middle(&up.name, PRESET_ROW_MAX_CHARS),
                                    egui::FontId::proportional(11.5),
                                    INK_PRIMARY,
                                );
                                if exact_user_idx == Some(u_idx) {
                                    ui.painter().circle_filled(
                                        egui::pos2(del_rect.left() - 6.0, row_rect.center().y),
                                        2.5,
                                        MINT_OK,
                                    );
                                }
                                ui.painter().text(
                                    del_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    "x",
                                    egui::FontId::proportional(10.0),
                                    if del_resp.hovered() {
                                        PEACH_CLIP
                                    } else {
                                        INK_SECONDARY
                                    },
                                );

                                if del_resp.clicked() {
                                    action = DropdownAction::DeleteUser(u_idx);
                                } else if select_resp.clicked() {
                                    action = DropdownAction::SelectUser(u_idx);
                                }
                            }

                            if skipped_user_presets > 0 {
                                let (warn_rect, _) = ui.allocate_exact_size(
                                    egui::vec2(row_width, 14.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().text(
                                    egui::pos2(warn_rect.left() + 8.0, warn_rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    format!("{skipped_user_presets} invalid json skipped"),
                                    egui::FontId::proportional(9.5),
                                    PEACH_CLIP,
                                );
                            }

                            let (folder_rect, folder_resp) = ui.allocate_exact_size(
                                egui::vec2(row_width, 18.0),
                                egui::Sense::click(),
                            );
                            if folder_resp.hovered() {
                                ui.painter().rect_filled(
                                    folder_rect,
                                    egui::CornerRadius::same(4),
                                    BG_CARD,
                                );
                            }
                            ui.painter().text(
                                egui::pos2(folder_rect.left() + 8.0, folder_rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                "open folder",
                                egui::FontId::proportional(10.5),
                                INK_SECONDARY,
                            );
                            if folder_resp.clicked() {
                                action = DropdownAction::OpenFolder;
                            }
                        });

                    action
                })
                .inner
        });

    (area_resp.response.rect, area_resp.inner)
}

fn draw_vector_arrow(painter: &egui::Painter, center: egui::Pos2, dir: f32, stroke: egui::Stroke) {
    let shaft = 4.0 * dir;
    let head = 2.8 * dir;
    let tip = egui::pos2(center.x + shaft, center.y);
    painter.line_segment([egui::pos2(center.x - shaft, center.y), tip], stroke);
    painter.line_segment([tip, egui::pos2(tip.x - head, center.y - 2.8)], stroke);
    painter.line_segment([tip, egui::pos2(tip.x - head, center.y + 2.8)], stroke);
}

fn draw_floppy_icon(painter: &egui::Painter, center: egui::Pos2, color: egui::Color32) {
    let rect = egui::Rect::from_center_size(center, egui::vec2(11.0, 11.0));
    let stroke = egui::Stroke::new(1.1, color);
    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(1),
        stroke,
        egui::StrokeKind::Inside,
    );
    let top_slot = egui::Rect::from_min_size(
        egui::pos2(rect.left() + 2.5, rect.top() + 1.0),
        egui::vec2(6.0, 3.2),
    );
    painter.rect_stroke(
        top_slot,
        egui::CornerRadius::ZERO,
        stroke,
        egui::StrokeKind::Inside,
    );
    let label = egui::Rect::from_min_size(
        egui::pos2(rect.left() + 2.5, rect.bottom() - 4.2),
        egui::vec2(6.0, 3.2),
    );
    painter.rect_filled(label, egui::CornerRadius::ZERO, color.gamma_multiply(0.35));
}

fn draw_hero(
    ui: &mut egui::Ui,
    params: &SummertimeHostParams,
    modules: &mut [ModuleUiState; 6],
    noise_meter: f32,
    bypassed: bool,
    setter: &ParamSetter<'_>,
    dt: f32,
) -> (bool, bool, bool, bool) {
    let mut interacting = false;
    let mut animating = false;
    let mut any_module_active = false;
    let mut discrete_changed = false;

    let [warmth_s, dust_s, air_s, wobble_s, noise_s, bloom_s] = modules;

    ui.columns(6, |cols| {
        let r0 = draw_module_column(
            &mut cols[0],
            "warmth",
            ModuleKind::Warmth,
            ACCENT_WARMTH,
            &params.warmth,
            &params.warmth_mode,
            &[
                (HostWarmthMode::Tape, "tape"),
                (HostWarmthMode::Tube, "tube"),
                (HostWarmthMode::Crunch, "crunch"),
            ],
            &params.warmth_mix,
            &params.warmth_bypass,
            warmth_s,
            0.0,
            bypassed,
            setter,
            dt,
        );
        let r1 = draw_module_column(
            &mut cols[1],
            "dust",
            ModuleKind::Dust,
            ACCENT_DUST,
            &params.dust,
            &params.dust_mode,
            &[
                (HostDustMode::Mpc, "mpc"),
                (HostDustMode::Vinyl, "vinyl"),
                (HostDustMode::Lofi, "lofi"),
            ],
            &params.dust_mix,
            &params.dust_bypass,
            dust_s,
            0.0,
            bypassed,
            setter,
            dt,
        );
        let r2 = draw_module_column(
            &mut cols[2],
            "air",
            ModuleKind::Air,
            ACCENT_AIR,
            &params.air,
            &params.air_mode,
            &[
                (HostAirMode::Fresh, "fresh"),
                (HostAirMode::Silk, "silk"),
                (HostAirMode::Muff, "muff"),
            ],
            &params.air_mix,
            &params.air_bypass,
            air_s,
            0.0,
            bypassed,
            setter,
            dt,
        );
        let r3 = draw_module_column(
            &mut cols[3],
            "wobble",
            ModuleKind::Wobble,
            ACCENT_WOBBLE,
            &params.wobble,
            &params.wobble_mode,
            &[
                (HostWobbleMode::Wow, "wow"),
                (HostWobbleMode::Tape, "tape"),
                (HostWobbleMode::Warped, "warped"),
            ],
            &params.wobble_mix,
            &params.wobble_bypass,
            wobble_s,
            0.0,
            bypassed,
            setter,
            dt,
        );
        let r4 = draw_module_column(
            &mut cols[4],
            "noise",
            ModuleKind::Noise,
            ACCENT_NOISE,
            &params.noise,
            &params.noise_mode,
            &[
                (HostNoiseMode::Tape, "tape"),
                (HostNoiseMode::Vinyl, "vinyl"),
                (HostNoiseMode::Pink, "pink"),
                (HostNoiseMode::Muff, "muff"),
            ],
            &params.noise_mix,
            &params.noise_bypass,
            noise_s,
            noise_meter,
            bypassed,
            setter,
            dt,
        );
        let r5 = draw_module_column(
            &mut cols[5],
            "bloom",
            ModuleKind::Bloom,
            ACCENT_BLOOM,
            &params.bloom,
            &params.bloom_mode,
            &[
                (HostBloomMode::Room, "room"),
                (HostBloomMode::Hall, "hall"),
                (HostBloomMode::Smile, "smile"),
                (HostBloomMode::Shimmer, "shimmer"),
            ],
            &params.bloom_mix,
            &params.bloom_bypass,
            bloom_s,
            0.0,
            bypassed,
            setter,
            dt,
        );

        for (out, active, changed) in [r0, r1, r2, r3, r4, r5] {
            interacting |= out.interacting;
            animating |= out.animating;
            any_module_active |= active;
            discrete_changed |= changed;
        }
    });

    (interacting, animating, any_module_active, discrete_changed)
}

#[allow(clippy::too_many_arguments)]
fn draw_module_column<M>(
    ui: &mut egui::Ui,
    title: &str,
    kind: ModuleKind,
    accent: (egui::Color32, egui::Color32),
    macro_param: &FloatParam,
    mode_param: &EnumParam<M>,
    modes: &[(M, &str)],
    mix_param: &FloatParam,
    bypass_param: &BoolParam,
    state: &mut ModuleUiState,
    audio_env: f32,
    bypassed: bool,
    setter: &ParamSetter<'_>,
    dt: f32,
) -> (KnobOutput, bool, bool)
where
    M: Enum + Copy + PartialEq + Send + Sync + 'static,
{
    let mut interacting = false;
    let mut animating = false;
    let mut discrete_changed = false;
    let col_id = ui.make_persistent_id(title);
    let active_mode = mode_param.value();
    let mode_idx = modes
        .iter()
        .position(|(variant, _)| *variant == active_mode)
        .unwrap_or(0);
    let module_bypassed = bypass_param.value();
    let dimmed = bypassed || module_bypassed;
    let target_bypass = if dimmed { 1.0 } else { 0.0 };
    state.bypass_t += (target_bypass - state.bypass_t) * (1.0 - (-dt * 12.0).exp());
    if (state.bypass_t - target_bypass).abs() > 1e-3 {
        animating = true;
    } else {
        state.bypass_t = target_bypass;
    }
    let module_active = !dimmed
        && macro_param.modulated_normalized_value() > METER_SILENCE_THRESHOLD
        && mix_param.modulated_normalized_value() > METER_SILENCE_THRESHOLD;
    let dim_factor = 1.0 - 0.65 * state.bypass_t;
    let effective_accent = (
        accent.0.gamma_multiply(dim_factor),
        accent.1.gamma_multiply(dim_factor),
    );
    let controls_enabled = !dimmed;

    ui.vertical_centered(|ui| {
        let (title_rect, title_resp) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 20.0), egui::Sense::click());
        if title_resp.clicked() {
            setter.begin_set_parameter(bypass_param);
            setter.set_parameter(bypass_param, !module_bypassed);
            setter.end_set_parameter(bypass_param);
            discrete_changed = true;
        }
        let title_color = if title_resp.hovered() {
            accent.1.gamma_multiply(1.0 - 0.3 * state.bypass_t)
        } else {
            INK_PRIMARY.gamma_multiply(1.0 - 0.55 * state.bypass_t)
        };
        paint_module_title(
            ui,
            title_rect,
            title,
            kind,
            module_active,
            &state.anim_state,
            title_color,
        );

        if kind == ModuleKind::Noise {
            let dot_center = egui::pos2(title_rect.center().x + 25.0, title_rect.center().y);
            draw_noise_breathing_dot(
                ui.painter(),
                dot_center,
                if dimmed { 0.0 } else { audio_env },
            );
        }

        ui.add_space(14.0);

        let macro_center = egui::pos2(
            ui.max_rect().center().x,
            ui.cursor().top() + MACRO_KNOB_DIAMETER * 0.5,
        );
        update_and_paint_module_anim(
            ui.painter(),
            macro_center,
            MACRO_KNOB_DIAMETER,
            kind,
            state.macro_knob.display_norm,
            mode_idx,
            audio_env,
            dt,
            module_active,
            &mut state.anim_state,
        );

        let macro_out = draw_knob(
            ui,
            col_id.with("macro"),
            macro_param,
            setter,
            &mut state.macro_knob,
            MACRO_KNOB_DIAMETER,
            dt,
            effective_accent.0,
            effective_accent.1,
            controls_enabled,
        );
        interacting |= macro_out.interacting;
        animating |= macro_out.animating;

        ui.add_space(14.0);
        if draw_mode_segmented(
            ui,
            col_id.with("mode"),
            mode_param,
            modes,
            effective_accent,
            controls_enabled,
            setter,
        ) {
            discrete_changed = true;
        }

        ui.add_space(12.0);
        let mix_out = draw_knob(
            ui,
            col_id.with("mix"),
            mix_param,
            setter,
            &mut state.mix_knob,
            MIX_KNOB_DIAMETER,
            dt,
            effective_accent.0,
            effective_accent.1,
            controls_enabled,
        );
        interacting |= mix_out.interacting;
        animating |= mix_out.animating;

        ui.add_space(3.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new("mix")
                    .size(10.5)
                    .color(INK_SECONDARY.gamma_multiply(1.0 - 0.5 * state.bypass_t)),
            )
            .selectable(false),
        );
    });

    (
        KnobOutput {
            animating,
            interacting,
        },
        module_active,
        discrete_changed,
    )
}

fn draw_noise_breathing_dot(painter: &egui::Painter, center: egui::Pos2, noise_env: f32) {
    if noise_env > METER_SILENCE_THRESHOLD {
        let level = ((20.0 * noise_env.log10() + 60.0) / 60.0).clamp(0.0, 1.0);
        let halo_radius = 3.2 + level * 2.2;
        painter.circle_filled(center, halo_radius, MINT_OK.gamma_multiply(0.35 * level));
        painter.circle_filled(center, 3.0, MINT_OK.gamma_multiply(0.45 + 0.55 * level));
    } else {
        painter.circle_filled(center, 2.5, TRACK_BG);
    }
}

fn draw_mode_segmented<M>(
    ui: &mut egui::Ui,
    id: egui::Id,
    mode_param: &EnumParam<M>,
    modes: &[(M, &str)],
    accent: (egui::Color32, egui::Color32),
    enabled: bool,
    setter: &ParamSetter<'_>,
) -> bool
where
    M: Enum + Copy + PartialEq + Send + Sync + 'static,
{
    if modes.is_empty() {
        return false;
    }

    let active = mode_param.value();
    let current_idx = modes
        .iter()
        .position(|(variant, _)| *variant == active)
        .unwrap_or(0);

    let count = modes.len() as f32;
    let bar_width = 76.0;
    let bar_height = 16.0;
    let (bar_rect, _) =
        ui.allocate_exact_size(egui::vec2(bar_width, bar_height), egui::Sense::hover());

    ui.painter()
        .rect_filled(bar_rect, egui::CornerRadius::same(8), BG_CARD);
    ui.painter().rect_stroke(
        bar_rect,
        egui::CornerRadius::same(8),
        egui::Stroke::new(1.0, TRACK_BG),
        egui::StrokeKind::Inside,
    );

    let pad_x = 5.0;
    let gap = 4.0;
    let inner_w = bar_rect.width() - pad_x * 2.0 - gap * (count - 1.0);
    let seg_w = (inner_w / count).max(8.0);
    let seg_h = 8.0;
    let seg_y = bar_rect.center().y - seg_h * 0.5;

    let mut hovered_idx: Option<usize> = None;
    let mut clicked_idx: Option<usize> = None;

    for (idx, _) in modes.iter().enumerate() {
        let seg_x = bar_rect.left() + pad_x + idx as f32 * (seg_w + gap);
        let seg_rect =
            egui::Rect::from_min_size(egui::pos2(seg_x, seg_y), egui::vec2(seg_w, seg_h));
        let hit_rect = seg_rect.expand2(egui::vec2(2.0, 4.0));
        let sense = if enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        };
        let resp = ui.interact(hit_rect, id.with(idx), sense);

        if enabled && resp.hovered() {
            hovered_idx = Some(idx);
        }
        if enabled && resp.clicked() {
            clicked_idx = Some(idx);
        }

        let is_active = idx == current_idx;
        let seg_color = if is_active {
            accent.1
        } else if resp.hovered() {
            accent.0.gamma_multiply(0.65)
        } else {
            TRACK_BG
        };
        ui.painter()
            .rect_filled(seg_rect, egui::CornerRadius::same(4), seg_color);
        if is_active {
            ui.painter().rect_stroke(
                seg_rect,
                egui::CornerRadius::same(4),
                egui::Stroke::new(0.8, INK_SECONDARY.gamma_multiply(0.5)),
                egui::StrokeKind::Inside,
            );
        }
    }

    let mut changed = false;
    if let Some(idx) = clicked_idx {
        let next_variant = modes[idx].0;
        if next_variant != active {
            setter.begin_set_parameter(mode_param);
            setter.set_parameter(mode_param, next_variant);
            setter.end_set_parameter(mode_param);
            changed = true;
        }
    }

    ui.add_space(3.0);
    let display_idx = hovered_idx.unwrap_or(current_idx);
    let label_color = if hovered_idx.is_some() && hovered_idx != Some(current_idx) {
        INK_SECONDARY
    } else {
        INK_PRIMARY
    };
    let (label_rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 14.0), egui::Sense::hover());
    ui.painter().text(
        label_rect.center(),
        egui::Align2::CENTER_CENTER,
        modes[display_idx].1,
        egui::FontId::proportional(11.0),
        label_color,
    );
    changed
}

struct FooterOutput {
    out_knob: KnobOutput,
    toggled_lock: bool,
    clicked_size: bool,
}

#[allow(clippy::too_many_arguments)]
fn draw_footer(
    ui: &mut egui::Ui,
    out_param: &FloatParam,
    out_knob: &mut KnobState,
    lock_out: bool,
    current_scale: f32,
    help_hover_t: &mut f32,
    size_hover_t: &mut f32,
    setter: &ParamSetter<'_>,
    dt: f32,
) -> FooterOutput {
    let mut out_result = KnobOutput {
        animating: false,
        interacting: false,
    };
    let mut toggled_lock = false;
    let mut clicked_size = false;

    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), OUT_KNOB_DIAMETER),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            let (lock_rect, lock_resp) =
                ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::click());
            if lock_resp.hovered() || lock_out {
                ui.painter().rect_filled(
                    lock_rect,
                    egui::CornerRadius::same(5),
                    if lock_out {
                        ACCENT_WARMTH.0.gamma_multiply(0.25)
                    } else {
                        BG_CARD
                    },
                );
            }
            let lock_color = if lock_out {
                ACCENT_WARMTH.1
            } else if lock_resp.hovered() {
                INK_PRIMARY
            } else {
                INK_SECONDARY
            };
            draw_lock_icon(ui.painter(), lock_rect.center(), lock_out, lock_color);
            if lock_resp.clicked() {
                toggled_lock = true;
            }

            ui.add_space(6.0);
            ui.add(
                egui::Label::new(egui::RichText::new("out").size(12.0).color(INK_PRIMARY))
                    .selectable(false),
            );
            ui.add_space(6.0);

            out_result = draw_knob(
                ui,
                ui.make_persistent_id("out_gain"),
                out_param,
                setter,
                out_knob,
                OUT_KNOB_DIAMETER,
                dt,
                ACCENT_WARMTH.0,
                ACCENT_AIR.1,
                true,
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                draw_help_button(ui, help_hover_t, dt);
                ui.add_space(6.0);
                clicked_size = draw_size_button(ui, current_scale, size_hover_t, dt);
            });
        },
    );

    FooterOutput {
        out_knob: out_result,
        toggled_lock,
        clicked_size,
    }
}

fn draw_size_button(
    ui: &mut egui::Ui,
    current_scale: f32,
    size_hover_t: &mut f32,
    dt: f32,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::click());
    let target = if resp.hovered() { 1.0 } else { 0.0 };
    *size_hover_t += (target - *size_hover_t) * (1.0 - (-dt * 14.0).exp());
    if (*size_hover_t - target).abs() <= 1e-3 {
        *size_hover_t = target;
    }

    let painter = ui.painter();
    if *size_hover_t > 0.01 {
        painter.rect_filled(
            rect,
            egui::CornerRadius::same(5),
            BG_CARD.gamma_multiply(*size_hover_t),
        );
    }

    let icon_color = lerp_color32(INK_SECONDARY, INK_PRIMARY, *size_hover_t);
    let stroke = egui::Stroke::new(1.15, icon_color);
    let c = rect.center();
    let r = 4.5;
    let arm = 3.2;
    let inner = 1.4;

    // Fixed geometry prevents subpixel jitter during hover animation.
    let tr = egui::pos2(c.x + r, c.y - r);
    painter.line_segment([egui::pos2(tr.x - arm, tr.y), tr], stroke);
    painter.line_segment([tr, egui::pos2(tr.x, tr.y + arm)], stroke);
    painter.line_segment([egui::pos2(c.x + inner, c.y - inner), tr], stroke);

    let bl = egui::pos2(c.x - r, c.y + r);
    painter.line_segment([egui::pos2(bl.x + arm, bl.y), bl], stroke);
    painter.line_segment([bl, egui::pos2(bl.x, bl.y - arm)], stroke);
    painter.line_segment([egui::pos2(c.x - inner, c.y + inner), bl], stroke);

    if *size_hover_t > 0.01 {
        let alpha = *size_hover_t;
        let pct = (current_scale * 100.0).round() as u32;
        let pill_painter = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            ui.make_persistent_id("size_scale_pill"),
        ));
        let text_color = INK_PRIMARY.gamma_multiply(alpha);
        let galley = pill_painter.layout_no_wrap(
            format!("{pct}%"),
            egui::FontId::monospace(11.0),
            text_color,
        );
        let pill_size = galley.size() + egui::vec2(12.0, 6.0);
        let pill_rect = egui::Rect::from_min_size(
            egui::pos2(
                rect.left() - 6.0 - pill_size.x,
                rect.center().y - pill_size.y * 0.5,
            ),
            pill_size,
        );

        pill_painter.rect_filled(
            pill_rect.translate(egui::vec2(0.0, 1.5)),
            5.0,
            egui::Color32::from_rgba_unmultiplied(
                INK_PRIMARY.r(),
                INK_PRIMARY.g(),
                INK_PRIMARY.b(),
                (20.0 * alpha) as u8,
            ),
        );
        pill_painter.rect(
            pill_rect,
            5.0,
            BG_PAPER.gamma_multiply(alpha),
            egui::Stroke::new(1.0, TRACK_BG.gamma_multiply(alpha)),
            egui::StrokeKind::Outside,
        );
        let text_pos = pill_rect.center() - galley.size() * 0.5;
        pill_painter.galley(text_pos, galley, text_color);
    }

    resp.clicked()
}

fn lerp_color32(a: egui::Color32, b: egui::Color32, t: f32) -> egui::Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| -> u8 { (x as f32 + (y as f32 - x as f32) * t).round() as u8 };
    egui::Color32::from_rgba_unmultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

fn next_ui_scale(current: f32) -> f32 {
    let idx = SCALE_STEPS
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| (**a - current).abs().total_cmp(&(**b - current).abs()))
        .map(|(i, _)| i)
        .unwrap_or(0);
    SCALE_STEPS[(idx + 1) % SCALE_STEPS.len()]
}

fn draw_lock_icon(painter: &egui::Painter, center: egui::Pos2, locked: bool, color: egui::Color32) {
    let stroke = egui::Stroke::new(1.15, color);
    let body = egui::Rect::from_center_size(center + egui::vec2(0.0, 2.0), egui::vec2(9.0, 7.0));
    painter.rect_stroke(
        body,
        egui::CornerRadius::same(1),
        stroke,
        egui::StrokeKind::Inside,
    );
    if locked {
        painter.rect_filled(
            body.shrink(1.5),
            egui::CornerRadius::ZERO,
            color.gamma_multiply(0.3),
        );
    }
    let shackle_offset = if locked { 0.0 } else { -1.5 };
    let left_x = center.x - 2.4;
    let right_x = center.x + 2.4;
    let top_y = body.top() - 3.6 + shackle_offset;
    let bot_y = body.top() + if locked { 0.0 } else { shackle_offset };
    painter.line_segment(
        [egui::pos2(left_x, body.top()), egui::pos2(left_x, top_y)],
        stroke,
    );
    painter.line_segment(
        [egui::pos2(left_x, top_y), egui::pos2(right_x, top_y)],
        stroke,
    );
    painter.line_segment(
        [egui::pos2(right_x, top_y), egui::pos2(right_x, bot_y)],
        stroke,
    );
}

fn draw_help_button(ui: &mut egui::Ui, help_hover_t: &mut f32, dt: f32) {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::hover());
    let target = if resp.hovered() { 1.0 } else { 0.0 };
    *help_hover_t += (target - *help_hover_t) * (1.0 - (-dt * 14.0).exp());
    if (*help_hover_t - target).abs() <= 1e-3 {
        *help_hover_t = target;
    }

    let icon_alpha = 1.0 - *help_hover_t;
    if icon_alpha > 0.01 {
        let hover_mix = (*help_hover_t * 2.0).min(1.0);
        let painter = ui.painter();
        if hover_mix > 0.01 {
            painter.rect_filled(
                rect,
                egui::CornerRadius::same(5),
                BG_CARD.gamma_multiply(hover_mix * icon_alpha),
            );
        }
        let icon_color =
            lerp_color32(INK_SECONDARY, INK_PRIMARY, hover_mix).gamma_multiply(icon_alpha);
        draw_help_glyph(painter, rect.center(), icon_color);
    }

    let card_alpha = *help_hover_t;
    if card_alpha > 0.01 {
        let card_frame = egui::Frame::NONE
            .fill(BG_PAPER.gamma_multiply(card_alpha))
            .stroke(egui::Stroke::new(1.0, TRACK_BG.gamma_multiply(card_alpha)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::same(10))
            .shadow(egui::Shadow {
                offset: [0, 2],
                blur: 8,
                spread: 0,
                color: egui::Color32::from_black_alpha((18.0 * card_alpha) as u8),
            });

        egui::Area::new(ui.make_persistent_id("help_card_area"))
            .order(egui::Order::Tooltip)
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-12.0, -12.0))
            .interactable(false)
            .show(ui.ctx(), |ui| {
                card_frame.show(ui, |ui| {
                    ui.set_min_width(166.0);
                    egui::Grid::new("help_hints_grid")
                        .num_columns(2)
                        .spacing([12.0, 3.0])
                        .show(ui, |ui| {
                            for (gesture, action) in [
                                ("drag", "adjust"),
                                ("shift / ctrl", "fine"),
                                ("double-click", "reset"),
                                ("scroll", "nudge"),
                                ("click dot", "mode"),
                                ("click name", "disable"),
                            ] {
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(gesture)
                                            .family(egui::FontFamily::Monospace)
                                            .size(10.5)
                                            .color(INK_PRIMARY.gamma_multiply(card_alpha)),
                                    )
                                    .selectable(false),
                                );
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(action)
                                            .size(10.5)
                                            .color(INK_SECONDARY.gamma_multiply(card_alpha)),
                                    )
                                    .selectable(false),
                                );
                                ui.end_row();
                            }
                        });
                });
            });
    }
}

fn draw_help_glyph(painter: &egui::Painter, center: egui::Pos2, color: egui::Color32) {
    let stroke = egui::Stroke::new(1.2, color);
    let arc_center = egui::pos2(center.x, center.y - 2.3);
    let radius = 2.4;
    let start_angle = 1.05 * std::f32::consts::PI;
    let end_angle = 2.28 * std::f32::consts::PI;
    let steps = 10;
    let mut pts = Vec::with_capacity(steps + 3);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let angle = start_angle + (end_angle - start_angle) * t;
        pts.push(egui::pos2(
            arc_center.x + radius * angle.cos(),
            arc_center.y + radius * angle.sin(),
        ));
    }
    pts.push(egui::pos2(center.x, center.y + 0.3));
    pts.push(egui::pos2(center.x, center.y + 1.8));
    painter.add(egui::epaint::PathShape::line(pts, stroke));
    painter.circle_filled(egui::pos2(center.x, center.y + 4.3), 0.85, color);
}

fn draw_delete_confirm_modal(ui: &mut egui::Ui, preset_name: &str) -> Option<bool> {
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        return Some(false);
    }

    let content_rect = ui.ctx().content_rect();
    ui.painter().rect_filled(
        content_rect,
        0.0,
        egui::Color32::from_rgba_unmultiplied(
            INK_PRIMARY.r(),
            INK_PRIMARY.g(),
            INK_PRIMARY.b(),
            45,
        ),
    );

    let card_size = egui::vec2(236.0, 86.0);
    let card_pos = content_rect.center() - card_size * 0.5;
    let modal_frame = egui::Frame::NONE
        .fill(BG_PAPER)
        .stroke(egui::Stroke::new(1.0, TRACK_BG))
        .corner_radius(egui::CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(14, 12))
        .shadow(egui::Shadow {
            offset: [0, 4],
            blur: 14,
            spread: 0,
            color: egui::Color32::from_black_alpha(32),
        });

    let area_resp = egui::Area::new(ui.make_persistent_id("delete_preset_confirm_modal"))
        .order(egui::Order::Foreground)
        .fixed_pos(card_pos)
        .show(ui.ctx(), |ui| {
            modal_frame
                .show(ui, |ui| {
                    ui.set_width(card_size.x - 28.0);
                    let mut decision = None;
                    let short = truncate_middle(preset_name, 18);
                    ui.vertical_centered(|ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(format!("delete \"{short}\"?"))
                                    .size(12.0)
                                    .color(INK_PRIMARY),
                            )
                            .selectable(false),
                        );
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            ui.add_space(18.0);
                            if draw_modal_pill_btn(ui, "cancel", false) {
                                decision = Some(false);
                            }
                            ui.add_space(12.0);
                            if draw_modal_pill_btn(ui, "delete", true) {
                                decision = Some(true);
                            }
                        });
                    });
                    decision
                })
                .inner
        });

    area_resp.inner
}

fn close_update_modal_state(
    update_modal: &mut Option<UpdateModalState>,
    update_worker: &mut Option<UpdateWorker>,
) {
    if let Some(worker) = update_worker.take() {
        worker.cancel.store(true, Ordering::Release);
    }
    *update_modal = None;
}

enum UpdateModalAction {
    None,
    Close,
    StartCheck,
    DownloadAndInstall,
    OpenReleasePage(String),
}

#[derive(Clone, Copy)]
enum ModalBtnStyle {
    Neutral,
    Accent,
    Danger,
}

fn draw_update_modal(ui: &mut egui::Ui, state: &UpdateModalState) -> UpdateModalAction {
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        return UpdateModalAction::Close;
    }

    let content_rect = ui.ctx().content_rect();
    let backdrop_resp = egui::Area::new(ui.make_persistent_id("update_modal_backdrop"))
        .order(egui::Order::Middle)
        .fixed_pos(content_rect.min)
        .show(ui.ctx(), |ui| {
            let (rect, resp) = ui.allocate_exact_size(content_rect.size(), egui::Sense::click());
            ui.painter().rect_filled(
                rect,
                0.0,
                egui::Color32::from_rgba_unmultiplied(
                    INK_PRIMARY.r(),
                    INK_PRIMARY.g(),
                    INK_PRIMARY.b(),
                    45,
                ),
            );
            resp
        })
        .inner;

    let card_width = 264.0;
    let card_height = match state {
        UpdateModalState::Available(info) if info.can_download_installer() => 118.0,
        UpdateModalState::Downloading { .. } | UpdateModalState::InstallerLaunched { .. } => 114.0,
        _ => 102.0,
    };
    let card_pos = content_rect.center() - egui::vec2(card_width, card_height) * 0.5;
    let modal_frame = egui::Frame::NONE
        .fill(BG_PAPER)
        .stroke(egui::Stroke::new(1.0, TRACK_BG))
        .corner_radius(egui::CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(14, 12))
        .shadow(egui::Shadow {
            offset: [0, 4],
            blur: 14,
            spread: 0,
            color: egui::Color32::from_black_alpha(32),
        });

    let area_resp = egui::Area::new(ui.make_persistent_id("update_checker_modal"))
        .order(egui::Order::Foreground)
        .fixed_pos(card_pos)
        .show(ui.ctx(), |ui| {
            modal_frame
                .show(ui, |ui| {
                    ui.set_width(card_width - 28.0);
                    let mut action = UpdateModalAction::None;
                    ui.vertical_centered(|ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(format!("summertime v{CURRENT_VERSION}"))
                                    .family(egui::FontFamily::Monospace)
                                    .size(10.0)
                                    .color(INK_SECONDARY),
                            )
                            .selectable(false),
                        );
                        ui.add_space(4.0);
                        action = draw_update_modal_body(ui, state);
                    });
                    action
                })
                .inner
        });

    if area_resp.inner != UpdateModalAction::None {
        return area_resp.inner;
    }

    let allow_outside_close = !matches!(
        state,
        UpdateModalState::Checking | UpdateModalState::Downloading { .. }
    );
    if allow_outside_close && backdrop_resp.clicked() {
        return UpdateModalAction::Close;
    }

    UpdateModalAction::None
}

impl PartialEq for UpdateModalAction {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::None, Self::None)
            | (Self::Close, Self::Close)
            | (Self::StartCheck, Self::StartCheck)
            | (Self::DownloadAndInstall, Self::DownloadAndInstall) => true,
            (Self::OpenReleasePage(a), Self::OpenReleasePage(b)) => a == b,
            _ => false,
        }
    }
}

fn draw_update_modal_body(ui: &mut egui::Ui, state: &UpdateModalState) -> UpdateModalAction {
    match state {
        UpdateModalState::Prompt => {
            draw_modal_title(ui, "check for updates?");
            ui.add_space(12.0);
            let mut action = UpdateModalAction::None;
            draw_modal_two_buttons(
                ui,
                ("cancel", 76.0, ModalBtnStyle::Neutral),
                ("check", 76.0, ModalBtnStyle::Accent),
                |clicked_left| {
                    action = if clicked_left {
                        UpdateModalAction::Close
                    } else {
                        UpdateModalAction::StartCheck
                    };
                },
            );
            action
        }
        UpdateModalState::Checking => {
            let dots = loading_dots(ui.input(|i| i.time));
            draw_modal_title(ui, &format!("checking for updates{dots}"));
            ui.add_space(12.0);
            if draw_modal_pill_btn_sized(ui, "cancel", 88.0, ModalBtnStyle::Neutral) {
                UpdateModalAction::Close
            } else {
                UpdateModalAction::None
            }
        }
        UpdateModalState::UpToDate => {
            draw_modal_title(ui, "up to date");
            ui.add_space(12.0);
            if draw_modal_pill_btn_sized(ui, "close", 88.0, ModalBtnStyle::Neutral) {
                UpdateModalAction::Close
            } else {
                UpdateModalAction::None
            }
        }
        UpdateModalState::Available(info) => {
            draw_modal_title(ui, &format!("v{} available", info.version));
            let mut action = UpdateModalAction::None;
            if info.can_download_installer() {
                ui.add_space(4.0);
                draw_modal_note(ui, "close your DAW before installing");
                ui.add_space(10.0);
                draw_modal_two_buttons(
                    ui,
                    ("cancel", 72.0, ModalBtnStyle::Neutral),
                    ("download & install", 128.0, ModalBtnStyle::Accent),
                    |clicked_left| {
                        action = if clicked_left {
                            UpdateModalAction::Close
                        } else {
                            UpdateModalAction::DownloadAndInstall
                        };
                    },
                );
            } else {
                ui.add_space(12.0);
                draw_modal_two_buttons(
                    ui,
                    ("cancel", 72.0, ModalBtnStyle::Neutral),
                    ("open release page", 128.0, ModalBtnStyle::Accent),
                    |clicked_left| {
                        action = if clicked_left {
                            UpdateModalAction::Close
                        } else {
                            UpdateModalAction::OpenReleasePage(info.html_url.clone())
                        };
                    },
                );
            }
            action
        }
        UpdateModalState::Downloading { version, .. } => {
            let dots = loading_dots(ui.input(|i| i.time));
            draw_modal_title(ui, &format!("downloading v{version}{dots}"));
            ui.add_space(4.0);
            draw_modal_note(ui, "verifying sha256");
            ui.add_space(10.0);
            if draw_modal_pill_btn_sized(ui, "cancel", 88.0, ModalBtnStyle::Neutral) {
                UpdateModalAction::Close
            } else {
                UpdateModalAction::None
            }
        }
        UpdateModalState::InstallerLaunched { version } => {
            draw_modal_title(ui, &format!("v{version} installer ready"));
            ui.add_space(4.0);
            draw_modal_note(ui, "close your DAW before installing");
            ui.add_space(10.0);
            if draw_modal_pill_btn_sized(ui, "close", 88.0, ModalBtnStyle::Accent) {
                UpdateModalAction::Close
            } else {
                UpdateModalAction::None
            }
        }
        UpdateModalState::Error {
            message,
            release_url,
        } => {
            draw_modal_title(ui, message);
            ui.add_space(12.0);
            let mut action = UpdateModalAction::None;
            draw_modal_two_buttons(
                ui,
                ("cancel", 72.0, ModalBtnStyle::Neutral),
                ("open release page", 128.0, ModalBtnStyle::Accent),
                |clicked_left| {
                    action = if clicked_left {
                        UpdateModalAction::Close
                    } else {
                        UpdateModalAction::OpenReleasePage(release_url.clone())
                    };
                },
            );
            action
        }
    }
}

fn draw_modal_title(ui: &mut egui::Ui, text: &str) {
    ui.add(
        egui::Label::new(egui::RichText::new(text).size(12.0).color(INK_PRIMARY)).selectable(false),
    );
}

fn draw_modal_note(ui: &mut egui::Ui, text: &str) {
    ui.add(
        egui::Label::new(egui::RichText::new(text).size(10.5).color(INK_SECONDARY))
            .selectable(false),
    );
}

fn draw_modal_two_buttons(
    ui: &mut egui::Ui,
    left: (&str, f32, ModalBtnStyle),
    right: (&str, f32, ModalBtnStyle),
    mut on_click: impl FnMut(bool),
) {
    let gap = 10.0;
    let total_w = left.1 + gap + right.1;
    let pad_left = ((ui.available_width() - total_w) * 0.5).max(0.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        if pad_left > 0.0 {
            ui.add_space(pad_left);
        }
        if draw_modal_pill_btn_sized(ui, left.0, left.1, left.2) {
            on_click(true);
        }
        ui.add_space(gap);
        if draw_modal_pill_btn_sized(ui, right.0, right.1, right.2) {
            on_click(false);
        }
    });
}

fn loading_dots(time_secs: f64) -> &'static str {
    match ((time_secs * 3.0) as usize) % 4 {
        0 => "",
        1 => ".",
        2 => "..",
        _ => "...",
    }
}

fn draw_modal_pill_btn(ui: &mut egui::Ui, label: &str, danger: bool) -> bool {
    let style = if danger {
        ModalBtnStyle::Danger
    } else {
        ModalBtnStyle::Neutral
    };
    draw_modal_pill_btn_sized(ui, label, 76.0, style)
}

fn draw_modal_pill_btn_sized(
    ui: &mut egui::Ui,
    label: &str,
    width: f32,
    style: ModalBtnStyle,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 22.0), egui::Sense::click());
    let fill = match style {
        ModalBtnStyle::Danger => {
            if resp.hovered() {
                PEACH_CLIP
            } else {
                PEACH_CLIP.gamma_multiply(0.8)
            }
        }
        ModalBtnStyle::Accent => {
            if resp.hovered() {
                MINT_OK.gamma_multiply(0.38)
            } else {
                MINT_OK.gamma_multiply(0.24)
            }
        }
        ModalBtnStyle::Neutral => {
            if resp.hovered() {
                TRACK_BG
            } else {
                BG_CARD
            }
        }
    };
    let border = match style {
        ModalBtnStyle::Accent => MINT_OK.gamma_multiply(0.55),
        _ => TRACK_BG,
    };
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(11), fill);
    ui.painter().rect_stroke(
        rect,
        egui::CornerRadius::same(11),
        egui::Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(11.0),
        INK_PRIMARY,
    );
    resp.clicked()
}

fn truncate_middle(s: &str, max_chars: usize) -> String {
    let total = s.chars().count();
    if total <= max_chars || max_chars < 5 {
        return s.to_owned();
    }
    let keep = max_chars - 3;
    let head = keep / 2 + keep % 2;
    let tail = keep / 2;
    let start: String = s.chars().take(head).collect();
    let end: String = s.chars().skip(total - tail).collect();
    format!("{start}...{end}")
}

struct PresetDisplay {
    exact_match: Option<usize>,
    exact_user_idx: Option<usize>,
    label: Cow<'static, str>,
}

fn params_match_preset(
    current: &SummertimeParams,
    target: &SummertimeParams,
    ignore_out_gain: bool,
) -> bool {
    let floats_close = |a: f32, b: f32| (a - b).abs() <= PRESET_MATCH_TOLERANCE;
    floats_close(current.warmth, target.warmth)
        && current.warmth_mode == target.warmth_mode
        && floats_close(current.warmth_mix, target.warmth_mix)
        && current.warmth_bypass == target.warmth_bypass
        && floats_close(current.dust, target.dust)
        && current.dust_mode == target.dust_mode
        && floats_close(current.dust_mix, target.dust_mix)
        && current.dust_bypass == target.dust_bypass
        && floats_close(current.air, target.air)
        && current.air_mode == target.air_mode
        && floats_close(current.air_mix, target.air_mix)
        && current.air_bypass == target.air_bypass
        && floats_close(current.wobble, target.wobble)
        && current.wobble_mode == target.wobble_mode
        && floats_close(current.wobble_mix, target.wobble_mix)
        && current.wobble_bypass == target.wobble_bypass
        && floats_close(current.noise, target.noise)
        && current.noise_mode == target.noise_mode
        && floats_close(current.noise_mix, target.noise_mix)
        && current.noise_bypass == target.noise_bypass
        && floats_close(current.bloom, target.bloom)
        && current.bloom_mode == target.bloom_mode
        && floats_close(current.bloom_mix, target.bloom_mix)
        && current.bloom_bypass == target.bloom_bypass
        && (ignore_out_gain || floats_close(current.out_gain_db, target.out_gain_db))
}

fn find_matching_preset(current: &SummertimeParams, ignore_out_gain: bool) -> Option<usize> {
    PRESETS
        .iter()
        .position(|preset| params_match_preset(current, &preset.params, ignore_out_gain))
}

fn resolve_preset_display(
    current: &SummertimeParams,
    user_presets: &[UserPreset],
    last_preset_idx: &mut Option<usize>,
    last_user_preset_name: &mut Option<String>,
    ignore_out_gain: bool,
) -> PresetDisplay {
    if let Some(u_idx) = user_presets
        .iter()
        .position(|up| params_match_preset(current, &up.params, ignore_out_gain))
    {
        let name = user_presets[u_idx].name.clone();
        *last_preset_idx = None;
        *last_user_preset_name = Some(name.clone());
        return PresetDisplay {
            exact_match: None,
            exact_user_idx: Some(u_idx),
            label: Cow::Owned(name),
        };
    }
    if let Some(idx) = find_matching_preset(current, ignore_out_gain) {
        *last_preset_idx = Some(idx);
        *last_user_preset_name = None;
        PresetDisplay {
            exact_match: Some(idx),
            exact_user_idx: None,
            label: Cow::Borrowed(PRESETS[idx].name),
        }
    } else if let Some(name) = last_user_preset_name.as_ref() {
        PresetDisplay {
            exact_match: None,
            exact_user_idx: None,
            label: Cow::Owned(format!("{name}*")),
        }
    } else if let Some(idx) = last_preset_idx.filter(|&i| i < PRESETS.len()) {
        PresetDisplay {
            exact_match: None,
            exact_user_idx: None,
            label: Cow::Owned(format!("{}*", PRESETS[idx].name)),
        }
    } else {
        PresetDisplay {
            exact_match: None,
            exact_user_idx: None,
            label: Cow::Borrowed("custom"),
        }
    }
}

fn next_preset_index(current_idx: Option<usize>, delta: isize) -> usize {
    let len = PRESETS.len();
    match current_idx {
        Some(idx) if idx < len => (idx as isize + delta).rem_euclid(len as isize) as usize,
        _ if delta >= 0 => 0,
        _ => len - 1,
    }
}

fn apply_preset(
    params: &SummertimeHostParams,
    setter: &ParamSetter<'_>,
    preset: &Preset,
    lock_out: bool,
) {
    apply_params_snapshot(params, setter, &preset.params, lock_out);
}

fn apply_params_snapshot(
    params: &SummertimeHostParams,
    setter: &ParamSetter<'_>,
    target: &SummertimeParams,
    lock_out: bool,
) {
    set_float_if_changed(setter, &params.warmth, target.warmth);
    set_enum_if_changed(
        setter,
        &params.warmth_mode,
        host_warmth_mode(target.warmth_mode),
    );
    set_float_if_changed(setter, &params.warmth_mix, target.warmth_mix);
    set_bool_if_changed(setter, &params.warmth_bypass, target.warmth_bypass);

    set_float_if_changed(setter, &params.dust, target.dust);
    set_enum_if_changed(setter, &params.dust_mode, host_dust_mode(target.dust_mode));
    set_float_if_changed(setter, &params.dust_mix, target.dust_mix);
    set_bool_if_changed(setter, &params.dust_bypass, target.dust_bypass);

    set_float_if_changed(setter, &params.air, target.air);
    set_enum_if_changed(setter, &params.air_mode, host_air_mode(target.air_mode));
    set_float_if_changed(setter, &params.air_mix, target.air_mix);
    set_bool_if_changed(setter, &params.air_bypass, target.air_bypass);

    set_float_if_changed(setter, &params.wobble, target.wobble);
    set_enum_if_changed(
        setter,
        &params.wobble_mode,
        host_wobble_mode(target.wobble_mode),
    );
    set_float_if_changed(setter, &params.wobble_mix, target.wobble_mix);
    set_bool_if_changed(setter, &params.wobble_bypass, target.wobble_bypass);

    set_float_if_changed(setter, &params.noise, target.noise);
    set_enum_if_changed(
        setter,
        &params.noise_mode,
        host_noise_mode(target.noise_mode),
    );
    set_float_if_changed(setter, &params.noise_mix, target.noise_mix);
    set_bool_if_changed(setter, &params.noise_bypass, target.noise_bypass);

    set_float_if_changed(setter, &params.bloom, target.bloom);
    set_enum_if_changed(
        setter,
        &params.bloom_mode,
        host_bloom_mode(target.bloom_mode),
    );
    set_float_if_changed(setter, &params.bloom_mix, target.bloom_mix);
    set_bool_if_changed(setter, &params.bloom_bypass, target.bloom_bypass);

    if !lock_out {
        set_float_if_changed(setter, &params.out_gain, target.out_gain_db);
    }
}

fn set_bool_if_changed(setter: &ParamSetter<'_>, param: &BoolParam, target: bool) {
    if param.unmodulated_plain_value() != target {
        setter.begin_set_parameter(param);
        setter.set_parameter(param, target);
        setter.end_set_parameter(param);
    }
}

fn set_float_if_changed(setter: &ParamSetter<'_>, param: &FloatParam, target_plain: f32) {
    let target_norm = param.preview_normalized(target_plain);
    if (param.unmodulated_normalized_value() - target_norm).abs() > 1e-5 {
        setter.begin_set_parameter(param);
        setter.set_parameter_normalized(param, target_norm);
        setter.end_set_parameter(param);
    }
}

fn set_enum_if_changed<M>(setter: &ParamSetter<'_>, param: &EnumParam<M>, target: M)
where
    M: Enum + Copy + PartialEq + Send + Sync + 'static,
{
    if param.unmodulated_plain_value() != target {
        setter.begin_set_parameter(param);
        setter.set_parameter(param, target);
        setter.end_set_parameter(param);
    }
}

const fn host_warmth_mode(mode: WarmthMode) -> HostWarmthMode {
    match mode {
        WarmthMode::Tape => HostWarmthMode::Tape,
        WarmthMode::Tube => HostWarmthMode::Tube,
        WarmthMode::Crunch => HostWarmthMode::Crunch,
    }
}

const fn host_dust_mode(mode: DustMode) -> HostDustMode {
    match mode {
        DustMode::Mpc => HostDustMode::Mpc,
        DustMode::Vinyl => HostDustMode::Vinyl,
        DustMode::Lofi => HostDustMode::Lofi,
    }
}

const fn host_air_mode(mode: AirMode) -> HostAirMode {
    match mode {
        AirMode::Fresh => HostAirMode::Fresh,
        AirMode::Silk => HostAirMode::Silk,
        AirMode::Muff => HostAirMode::Muff,
    }
}

const fn host_wobble_mode(mode: WobbleMode) -> HostWobbleMode {
    match mode {
        WobbleMode::Wow => HostWobbleMode::Wow,
        WobbleMode::Tape => HostWobbleMode::Tape,
        WobbleMode::Warped => HostWobbleMode::Warped,
    }
}

const fn host_noise_mode(mode: NoiseMode) -> HostNoiseMode {
    match mode {
        NoiseMode::Tape => HostNoiseMode::Tape,
        NoiseMode::Vinyl => HostNoiseMode::Vinyl,
        NoiseMode::Pink => HostNoiseMode::Pink,
        NoiseMode::Muff => HostNoiseMode::Muff,
    }
}

const fn host_bloom_mode(mode: BloomMode) -> HostBloomMode {
    match mode {
        BloomMode::Room => HostBloomMode::Room,
        BloomMode::Hall => HostBloomMode::Hall,
        BloomMode::Smile => HostBloomMode::Smile,
        BloomMode::Shimmer => HostBloomMode::Shimmer,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, HashMap};
    use std::sync::Mutex;

    use nice_plug::{
        context::{gui::GuiContextInner, PluginApi},
        params::internals::ParamPtr,
        plugin::PluginState,
    };

    use super::*;

    #[test]
    fn next_ui_scale_cycles_fixed_steps() {
        let s1 = next_ui_scale(1.0);
        assert!((s1 - 1.15).abs() < 1e-6);
        let s2 = next_ui_scale(s1);
        assert!((s2 - 1.3).abs() < 1e-6);
        let s3 = next_ui_scale(s2);
        assert!((s3 - 1.5).abs() < 1e-6);
        let s4 = next_ui_scale(s3);
        assert!((s4 - 1.0).abs() < 1e-6);
    }

    #[derive(Debug, Clone, PartialEq)]
    enum ParamEvent {
        Begin(String),
        Set(String, f32),
        End(String),
    }

    struct MockGuiContext {
        ptr_to_id: HashMap<ParamPtr, String>,
        events: Mutex<Vec<ParamEvent>>,
    }

    impl MockGuiContext {
        fn new(params: &SummertimeHostParams) -> Self {
            let ptr_to_id = params
                .param_map()
                .into_iter()
                .map(|(id, ptr, _)| (ptr, id))
                .collect();
            Self {
                ptr_to_id,
                events: Mutex::new(Vec::new()),
            }
        }

        fn events(&self) -> Vec<ParamEvent> {
            self.events.lock().expect("mock lock").clone()
        }
    }

    impl GuiContextInner for MockGuiContext {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Standalone
        }

        unsafe fn raw_begin_set_parameter(&self, param: ParamPtr) {
            let id = self.ptr_to_id[&param].clone();
            self.events
                .lock()
                .expect("mock lock")
                .push(ParamEvent::Begin(id));
        }

        unsafe fn raw_set_parameter_normalized(&self, param: ParamPtr, normalized: f32) {
            let id = self.ptr_to_id[&param].clone();
            unsafe {
                param._internal_set_normalized_value(normalized);
            }
            self.events
                .lock()
                .expect("mock lock")
                .push(ParamEvent::Set(id, normalized));
        }

        unsafe fn raw_end_set_parameter(&self, param: ParamPtr) {
            let id = self.ptr_to_id[&param].clone();
            self.events
                .lock()
                .expect("mock lock")
                .push(ParamEvent::End(id));
        }

        fn get_state(&self) -> PluginState {
            PluginState {
                version: String::new(),
                params: BTreeMap::new(),
                fields: BTreeMap::new(),
            }
        }

        fn set_state(&self, _state: PluginState) {}

        fn request_restart(&self) {}
    }

    #[test]
    fn preset_matching_ignores_bypass_and_respects_tolerance() {
        for (expected_idx, preset) in PRESETS.iter().enumerate() {
            let mut snapshot = preset.apply(true);
            assert_eq!(find_matching_preset(&snapshot, false), Some(expected_idx));

            snapshot.warmth = (snapshot.warmth + 0.0005).min(1.0);
            assert_eq!(find_matching_preset(&snapshot, false), Some(expected_idx));

            snapshot.warmth = if preset.params.warmth > 0.5 {
                preset.params.warmth - 0.002
            } else {
                preset.params.warmth + 0.002
            };
            assert_eq!(find_matching_preset(&snapshot, false), None);
        }
    }

    #[test]
    fn preset_display_tracks_exact_asterisk_and_custom_fallback() {
        let mut last = None;
        let mut last_user = None;
        let arbitrary = SummertimeParams {
            warmth: 0.77,
            dust: 0.33,
            ..SummertimeParams::default()
        };
        let custom = resolve_preset_display(&arbitrary, &[], &mut last, &mut last_user, false);
        assert_eq!(custom.exact_match, None);
        assert_eq!(custom.label.as_ref(), "custom");
        assert_eq!(last, None);

        let dusty = PRESETS[1].params;
        let matched = resolve_preset_display(&dusty, &[], &mut last, &mut last_user, false);
        assert_eq!(matched.exact_match, Some(1));
        assert_eq!(matched.label.as_ref(), "dusty break");
        assert_eq!(last, Some(1));

        let mut tweaked = dusty;
        tweaked.bloom = 0.9;
        let dirty = resolve_preset_display(&tweaked, &[], &mut last, &mut last_user, false);
        assert_eq!(dirty.exact_match, None);
        assert_eq!(dirty.label.as_ref(), "dusty break*");
        assert_eq!(last, Some(1));

        let restored = resolve_preset_display(&dusty, &[], &mut last, &mut last_user, false);
        assert_eq!(restored.exact_match, Some(1));
        assert_eq!(restored.label.as_ref(), "dusty break");
    }

    #[test]
    fn preset_index_cycling_wraps_across_all_boundaries() {
        let last = PRESETS.len() - 1;
        assert_eq!(next_preset_index(Some(0), -1), last);
        assert_eq!(next_preset_index(Some(last), 1), 0);
        assert_eq!(next_preset_index(Some(3), 1), 4);
        assert_eq!(next_preset_index(Some(3), -1), 2);
        assert_eq!(next_preset_index(None, 1), 0);
        assert_eq!(next_preset_index(None, -1), last);
    }

    #[test]
    fn apply_preset_updates_only_changed_params_atomically_without_bypass() {
        let params = Arc::new(SummertimeHostParams::default());
        let bypass_ptr = params
            .param_map()
            .into_iter()
            .find(|(id, _, _)| id == "bypass")
            .map(|(_, ptr, _)| ptr)
            .expect("bypass param");
        // SAFETY: `params` outlives `bypass_ptr` within this test.
        unsafe {
            bypass_ptr._internal_set_normalized_value(1.0);
        }

        let mock = Arc::new(MockGuiContext::new(&params));
        let gui_ctx = GuiContext::new(mock.clone());
        let setter = gui_ctx.param_setter();

        // Apply `dusty break` over `default (clean)`: bypass must stay true and untouched.
        apply_preset(&params, &setter, &PRESETS[1], false);
        assert!(params.bypass.value());
        assert_eq!(
            find_matching_preset(&params.to_dsp_params(), false),
            Some(1)
        );

        let events = mock.events();
        assert!(!events.is_empty());
        assert_eq!(events.len() % 3, 0);

        let mut touched_ids = Vec::new();
        for chunk in events.chunks_exact(3) {
            match (&chunk[0], &chunk[1], &chunk[2]) {
                (ParamEvent::Begin(b), ParamEvent::Set(s, _), ParamEvent::End(e)) => {
                    assert_eq!(b, s);
                    assert_eq!(s, e);
                    assert_ne!(b, "bypass");
                    touched_ids.push(b.clone());
                }
                _ => panic!("expected atomic begin -> set -> end sequence"),
            }
        }
        // `dust_mode` (`Mpc`), `wobble_mode` (`Tape`), `wobble_mix` (`1.0`), `bloom_mode` (`Room`), `out_gain` (`0.0`)
        // already match `default (clean)`, so they must not be emitted.
        assert!(!touched_ids.contains(&String::from("dust_mode")));
        assert!(!touched_ids.contains(&String::from("wobble_mode")));
        assert!(!touched_ids.contains(&String::from("wobble_mix")));
        assert!(!touched_ids.contains(&String::from("bloom_mode")));
        assert!(!touched_ids.contains(&String::from("out_gain")));
        assert!(touched_ids.contains(&String::from("warmth")));
        assert!(touched_ids.contains(&String::from("warmth_mode")));

        // Re-applying the already active preset must emit zero parameter events.
        mock.events.lock().expect("mock lock").clear();
        apply_preset(&params, &setter, &PRESETS[1], false);
        assert!(mock.events().is_empty());

        // With lock_out = true, out_gain is preserved on preset change.
        setter.begin_set_parameter(&params.out_gain);
        setter.set_parameter(&params.out_gain, 3.5);
        setter.end_set_parameter(&params.out_gain);
        apply_preset(&params, &setter, &PRESETS[0], true);
        assert!((params.out_gain.value() - 3.5).abs() < 1e-4);
    }
}
