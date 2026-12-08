//! Settings and first-run actions.

use super::desktop::open_url;
use super::{App, Message, RescanFollowup};
use crate::config;
use crate::platform::input;
use crate::tabs;

impl App {
    pub(super) fn update_settings(&mut self, msg: tabs::settings::Message) -> iced::Task<Message> {
        use tabs::settings::Effect as E;
        let change = match self.settings.update(msg, &self.config.input_mapping) {
            None => return iced::Task::none(),
            Some(E::Change(change)) => change,
            Some(E::OpenUrl(url)) => return open_url(&url),
            // Kicks the installer and exits the process on success.
            Some(E::InstallUpdate) => {
                self.updater.finish_update();
                return iced::Task::none();
            }
            // The welcome screen's on-screen keyboard, reached from the
            // profile group: seeded with the current name and committed
            // when its Done key lands (see `update_welcome`).
            Some(E::EditNicknameWithPad) => {
                self.welcome.nickname_draft = self.config.nickname.clone().unwrap_or_default();
                self.welcome
                    .open_pad(&self.config.language, tabs::welcome::PadTarget::Nickname);
                crate::ui::focus::clear(&mut self.focus);
                return iced::Task::none();
            }
            // Another text field's gamepad button: the keyboard starts from
            // the field's text, and its Done sends the field's own change
            // message (see `tabs::settings::field_changed`).
            Some(E::EditWithPad(target, text)) => {
                self.welcome.nickname_draft = text;
                self.welcome.open_pad(&self.config.language, target);
                crate::ui::focus::clear(&mut self.focus);
                return iced::Task::none();
            }
            // The data-folder "Change…" button opens a native folder
            // picker, which answers asynchronously as DataFolderPicked.
            Some(E::PickDataFolder) => {
                let initial = self.config.data_path.clone();
                return iced::Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_directory(&initial)
                            .pick_folder()
                            .await
                            .map(|h| h.path().to_path_buf())
                    },
                    |path| Message::Settings(tabs::settings::Message::DataFolderPicked(path)),
                );
            }
            // The "Locate" button for a custom session backdrop opens a
            // native file picker, which answers asynchronously as
            // BorderMediaPicked.
            Some(E::PickBorderMedia) => {
                let initial = self
                    .config
                    .border_image_path
                    .as_deref()
                    .and_then(|p| p.parent())
                    .map(|d| d.to_path_buf())
                    .unwrap_or_else(|| self.config.data_path.clone());
                return iced::Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_directory(&initial)
                            .add_filter("Image or video", crate::session::backdrop::PICKER_EXTENSIONS)
                            .pick_file()
                            .await
                            .map(|h| h.path().to_path_buf())
                    },
                    |path| Message::Settings(tabs::settings::Message::BorderMediaPicked(path)),
                );
            }
        };
        use tabs::settings::ConfigChange as C;
        match change {
            C::Language(l) => self.config.language = l,
            C::Nickname(s) => self.config.nickname = if s.is_empty() { None } else { Some(s) },
            C::StreamerMode(b) => self.config.streamer_mode = b,
            C::MatchmakingEndpoint(s) => self.config.matchmaking_endpoint = s,
            C::RelayMode(m) => self.config.relay_mode = m,
            C::PatchRepo(s) => self.config.patch_repo = s,
            C::DataPath(path) => {
                self.config.data_path = path;
                // Make sure the standard subfolders exist in the new location
                // so scanners and writers have somewhere to go.
                for dir in [
                    self.config.roms_path(),
                    self.config.saves_path(),
                    self.config.patches_path(),
                    self.config.replays_path(),
                    self.config.logs_path(),
                ] {
                    let _ = std::fs::create_dir_all(&dir);
                }
                // Re-point the patch autoupdater at the new patches folder
                // (it captured the old path at construction), and re-scan
                // off the UI thread so the new folder's contents show up.
                // The self-updater cache and log file follow the new path
                // on next launch.
                self.patch_autoupdater = crate::library::autoupdate::Autoupdater::new(
                    self.config.patches_path(),
                    self.config.patch_repo.clone(),
                    self.scanners.patches.clone(),
                );
                if self.config.enable_patch_autoupdate {
                    self.patch_autoupdater.start();
                }
                self.persist_config();
                return self.rescan_off_thread(RescanFollowup::Refresh);
            }
            C::PatchAutoupdate(b) => {
                self.config.enable_patch_autoupdate = b;
                if b {
                    self.patch_autoupdater.start();
                } else {
                    self.patch_autoupdater.stop();
                }
            }
            C::VideoFilter(s) => self.config.video_filter = s,
            C::FractionalScaling(b) => self.config.fractional_scaling = b,
            C::DsScreenStacking(s) => self.config.ds_screen_stacking = s,
            C::DsPrimaryScreen(s) => self.config.ds_primary_screen = s,
            C::BorderPreference(p) => self.config.border_preference = p,
            C::BorderImagePath(path) => self.config.border_image_path = Some(path),
            C::Fullscreen(b) => {
                self.config.fullscreen = b;
                self.persist_config();
                let mode = if b {
                    iced::window::Mode::Fullscreen
                } else {
                    iced::window::Mode::Windowed
                };
                return iced::window::latest().and_then(move |id| iced::window::set_mode(id, mode));
            }
            C::UiScale(s) => self.config.ui_scale = s,
            C::Resolution(w, h) => {
                // Picking a windowed resolution implies leaving
                // fullscreen — iced's Mode::Fullscreen is
                // borderless and always covers the monitor, so a
                // sub-monitor resize has no visible effect until
                // we drop back to Windowed. Do both atomically.
                let was_fullscreen = self.config.fullscreen;
                self.config.fullscreen = false;
                self.config.last_window_size = Some((w, h));
                self.persist_config();
                let size = iced::Size::new(w, h);
                return iced::window::latest().and_then(move |id| {
                    let resize = iced::window::resize(id, size);
                    if was_fullscreen {
                        iced::window::set_mode(id, iced::window::Mode::Windowed).chain(resize)
                    } else {
                        resize
                    }
                });
            }
            C::EnableUpdater(b) => {
                self.config.enable_updater = b;
                self.updater.set_enabled(b);
            }
            C::AllowPrereleaseUpgrades(b) => {
                // Sampled by Updater at start; takes effect on
                // next launch. Config change still gets
                // persisted so it survives the restart.
                self.config.allow_prerelease_upgrades = b;
            }
            C::Volume(v) => {
                let v = v.clamp(0.0, 1.0);
                self.config.volume = v;
                self.audio_binder.set_volume(v);
            }
            // Sampled by spawn_pvp at match start; nothing live to poke.
            // Sampled when the next PvP session is installed
            // (Message::PvpSessionBuilt); nothing live to poke.
            C::ShowOpponentSetup(b) => self.config.show_opponent_setup = b,
            C::Theme(t) => self.config.theme = t,
            C::Accent(a) => {
                // Selecting Custom for the first time seeds the picker
                // from the preset the chrome was wearing, so the theme
                // doesn't jump to the stored default.
                if a == config::AccentColor::Custom && self.config.accent != config::AccentColor::Custom {
                    let dark = matches!(self.config.theme, config::ThemeMode::Dark);
                    let rgb = crate::ui::theme::accent_rgb(self.config.accent, self.config.custom_accent_rgb(), dark);
                    self.config.custom_accent = config::hex_color(rgb);
                }
                self.config.accent = a;
            }
            C::CustomAccent(rgb) => {
                self.config.accent = config::AccentColor::Custom;
                self.config.custom_accent = config::hex_color(rgb);
            }
            C::AddInputBinding(slot, binding) => {
                let bindings = self.config.input_mapping.slot_mut(slot);
                // Avoid dupes — a single binding could be added
                // twice if the user hits the same key fast.
                if !bindings.contains(&binding) {
                    bindings.push(binding);
                }
            }
            C::RemoveInputBinding(slot, idx) => {
                let bindings = self.config.input_mapping.slot_mut(slot);
                if idx < bindings.len() {
                    bindings.remove(idx);
                }
            }
            C::YAsBLeft(b) => self.config.input_mapping.y_as_b_left = b,
            C::SaveMacro(index, value) => {
                let macros = &mut self.config.input_mapping.macros;
                match index {
                    Some(i) if i < macros.len() => macros[i] = value,
                    _ => macros.push(value),
                }
            }
            C::RemoveMacro(i) => {
                let macros = &mut self.config.input_mapping.macros;
                if i < macros.len() {
                    macros.remove(i);
                }
            }
            C::ResetInputBindings => {
                // Macros are the user's own work, not a binding default.
                let macros = std::mem::take(&mut self.config.input_mapping.macros);
                self.config.input_mapping = input::Mapping {
                    macros,
                    ..input::Mapping::default()
                };
            }
        }
        self.persist_config();
        // A lobby's announced settings follow the config: a macro saved or
        // removed while connected reaches the opponent straight away.
        self.resend_settings_if_lobby()
    }

    pub(super) fn update_welcome(&mut self, msg: tabs::welcome::Message) -> iced::Task<Message> {
        use tabs::welcome::Message as M;
        match msg {
            M::NicknameChanged(s) => {
                self.welcome.nickname_draft = s;
                iced::Task::none()
            }
            M::Continue => {
                if let Some(nickname) = self.welcome.finalize_nickname() {
                    self.config.nickname = Some(nickname);
                    self.persist_config();
                }
                iced::Task::none()
            }
            M::LanguageSelected(l) => {
                self.config.language = l;
                self.persist_config();
                iced::Task::none()
            }
            M::OpenRomsFolder => {
                let p = self.config.roms_path();
                let _ = std::fs::create_dir_all(&p);
                if let Err(e) = open::that(&p) {
                    log::error!("open roms folder: {e}");
                }
                iced::Task::none()
            }
            M::RescanRoms => self.rescan_off_thread(RescanFollowup::Refresh),
            M::OpenPadKeyboard => {
                self.welcome
                    .open_pad(&self.config.language, tabs::welcome::PadTarget::Nickname);
                // The keyboard draws its own cursor; the ring's index
                // belonged to the controls it replaced.
                crate::ui::focus::clear(&mut self.focus);
                iced::Task::none()
            }
            M::PadKey(key) => {
                use tabs::welcome::{PadOutcome, PadTarget};
                let target = self.welcome.pad.map(|pad| pad.target());
                let outcome = self.welcome.press_pad_key(&self.config.language, key);
                if self.welcome.pad.is_some() {
                    return iced::Task::none();
                }
                crate::ui::focus::clear(&mut self.focus);
                match (target, outcome) {
                    // Closed from Settings (a nickname already exists):
                    // Done saves the new name; Leave drops the edit. An
                    // emptied draft keeps the old name, as the welcome
                    // screen's Continue does.
                    (Some(PadTarget::Nickname), PadOutcome::Done) if self.config.nickname.is_some() => {
                        if let Some(nickname) = self.welcome.finalize_nickname() {
                            self.config.nickname = Some(nickname);
                            self.persist_config();
                            // A lobby's announced settings carry the name.
                            return self.resend_settings_if_lobby();
                        }
                        iced::Task::none()
                    }
                    // Closed from the Play tab's rename form: Done hands the
                    // typed name to the form and confirms it (an empty one
                    // just closes the form); Leave abandons the rename.
                    (Some(PadTarget::SaveName), PadOutcome::Done) => {
                        let draft = self.welcome.nickname_draft.clone();
                        iced::Task::done(Message::Play(tabs::play::Message::SaveRenameDraftChanged(draft)))
                            .chain(iced::Task::done(Message::Play(tabs::play::Message::SaveRenameConfirm)))
                    }
                    (Some(PadTarget::SaveName), PadOutcome::Leave) => {
                        iced::Task::done(Message::Play(tabs::play::Message::SaveActionCancel))
                    }
                    // Any other Settings field: Done delivers the typed text
                    // exactly as if it had been typed into the field; Leave
                    // leaves the field as it was.
                    (Some(field), PadOutcome::Done) => {
                        let text = self.welcome.nickname_draft.clone();
                        match tabs::settings::field_changed(field, text) {
                            Some(msg) => iced::Task::done(Message::Settings(msg)),
                            None => iced::Task::none(),
                        }
                    }
                    _ => iced::Task::none(),
                }
            }
        }
    }
}
