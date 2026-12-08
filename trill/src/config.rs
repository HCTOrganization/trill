//! This frontend's config: the library's settings model plus the
//! preferences only this frontend has, and the platform locations it all
//! lives in.
//!
//! [`trill_library::config::Config`] holds what both hosts read: paths,
//! service endpoints, and the library's selection memory. Everything
//! else — identity, appearance, window geometry, audio, netplay knobs,
//! and the input mapping — is this frontend's, so it lives here,
//! `flatten`ed into the same JSON object. The on-disk format is the one
//! the single-struct config wrote, and [`Config`] derefs to the
//! library's, so every `config.<library field>` access reads as before.

use serde::{Deserialize, Serialize};

/// The folder a fresh install keeps its data in, under the user's
/// documents directory.
const DATA_DIR_NAME: &str = "Trill";
/// File name of the config within the platform config directory.
const FILE_NAME: &str = "config.json";

const QUALIFIER: &str = "com";
const ORGANIZATION: &str = "hikaricalyx";
const APPLICATION: &str = "trill";

fn default_true() -> bool {
    true
}

fn default_volume() -> f32 {
    1.0
}

fn default_frame_delay() -> u32 {
    crate::session::pvp::DEFAULT_FRAME_DELAY
}

fn default_ui_scale() -> f32 {
    1.0
}

fn default_setup_pane_widths() -> [f32; 2] {
    [420.0; 2]
}

fn default_language() -> unic_langid::LanguageIdentifier {
    trill_library::lang::UI_FALLBACK_LANG
}

fn ser_language<S: serde::Serializer>(lang: &unic_langid::LanguageIdentifier, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&lang.to_string())
}

fn de_language<'de, D: serde::Deserializer<'de>>(d: D) -> Result<unic_langid::LanguageIdentifier, D::Error> {
    let s = String::deserialize(d)?;
    let lang: unic_langid::LanguageIdentifier = s.parse().map_err(serde::de::Error::custom)?;
    Ok(trill_library::lang::normalize(lang))
}

/// Whether a config file's `language` names a locale this build no longer
/// ships. A missing or unparseable value is not a removal: a fresh install
/// has no language yet, and a malformed file is handled by the loader.
fn stored_language_was_removed(raw: &[u8]) -> bool {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(raw) else {
        return false;
    };
    value
        .get("language")
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<unic_langid::LanguageIdentifier>().ok())
        .is_some_and(|lang| !trill_library::lang::SUPPORTED_LANGS.contains(&lang))
}
/// A stored frame delay from outside the supported range (hand-edited,
/// or written when the range was wider) is pulled into it on load, so
/// everything downstream can take `frame_delay` as valid.
fn de_frame_delay<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    Ok(crate::session::pvp::clamp_frame_delay(u32::deserialize(d)?))
}

/// How the second player's screen is presented during modes that render
/// both perspectives (replay playback and training).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum OpponentView {
    /// Do not render the other perspective.
    #[default]
    Off,
    /// Float the other perspective over the main screen.
    PictureInPicture,
    /// Give both perspectives equal left/right panes.
    StackHorizontally,
    /// Give both perspectives equal top/bottom panes.
    StackVertically,
}

/// Read the old `show_opponent_pip: bool` setting as well as the new
/// four-way enum. The field itself carries a serde alias below, so an
/// existing `true` becomes picture-in-picture without invalidating the
/// user's whole config file.
fn de_opponent_view<'de, D: serde::Deserializer<'de>>(d: D) -> Result<OpponentView, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Wire {
        View(OpponentView),
        LegacyPip(bool),
    }

    Ok(match Wire::deserialize(d)? {
        Wire::View(view) => view,
        Wire::LegacyPip(true) => OpponentView::PictureInPicture,
        Wire::LegacyPip(false) => OpponentView::Off,
    })
}

/// What the session screen draws behind the emulator framebuffer.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum BorderPreference {
    /// The game's art from a Battle Network Legacy Collection install,
    /// when there is one.
    #[default]
    Bnlc,
    /// The user's own image or video ([`Config::border_image_path`]).
    Custom,
    /// A plain black backdrop.
    Disabled,
}

/// Read the old `hide_emulator_border: bool` and numeric forms as well as
/// the enum, so an existing config keeps its choice instead of failing to
/// load.
fn de_border_preference<'de, D: serde::Deserializer<'de>>(d: D) -> Result<BorderPreference, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Wire {
        Pref(BorderPreference),
        LegacyHide(bool),
        LegacyIndex(u8),
    }
    Ok(match Wire::deserialize(d)? {
        Wire::Pref(p) => p,
        Wire::LegacyHide(true) | Wire::LegacyIndex(2) => BorderPreference::Disabled,
        Wire::LegacyIndex(1) => BorderPreference::Custom,
        Wire::LegacyHide(false) | Wire::LegacyIndex(_) => BorderPreference::Bnlc,
    })
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum ThemeMode {
    Light,
    #[default]
    Dark,
}

/// Which color the UI chrome runs in — the palette `primary` that
/// paints CTA buttons, panel frames, glows, and the cyberworld
/// backdrop. The structure never changes; only the accent swaps.
/// Colors live in `theme::accent_color` (per dark/light shade),
/// this enum is just the persisted choice.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum AccentColor {
    /// Was `TrillGreen` while the default ran Trill's own green, and
    /// `TangoGreen` before that; the aliases keep existing configs
    /// loading.
    #[serde(alias = "TrillGreen", alias = "TangoGreen")]
    #[default]
    DinosaurOrange,
    MegaManBlue,
    BluesRed,
    RollPink,
    GutsManYellow,
    /// Was `BassGold` before Bass went to his canon violet (the gold
    /// moved to GutsMan); the alias keeps existing configs loading.
    #[serde(alias = "BassGold")]
    BassPurple,
    /// A user-picked color, stored as `#rrggbb` in
    /// [`Config::custom_accent`].
    Custom,
}

/// The custom accent a fresh config starts with — dinosaur orange, so
/// selecting "Custom" before touching the picker doesn't change the
/// theme out from under the user.
pub const DEFAULT_CUSTOM_ACCENT: &str = "#ff5a00";

/// Parse a hex color as `#rgb`, `#rrggbb`, or either without the `#`.
/// Leading/trailing whitespace is ignored. Returns `None` for anything
/// else.
pub fn parse_hex_color(text: &str) -> Option<[u8; 3]> {
    let text = text.trim();
    let digits = text.strip_prefix('#').unwrap_or(text);
    if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |s: &str| u8::from_str_radix(s, 16).ok();
    match digits.len() {
        3 => {
            let [r, g, b] = [byte(&digits[0..1])?, byte(&digits[1..2])?, byte(&digits[2..3])?];
            Some([r * 17, g * 17, b * 17])
        }
        6 => Some([byte(&digits[0..2])?, byte(&digits[2..4])?, byte(&digits[4..6])?]),
        _ => None,
    }
}

/// Format an RGB triple as the lowercase `#rrggbb` string stored in
/// [`Config::custom_accent`].
pub fn hex_color([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// How a two-screen console's screens are arranged in the emulator
/// pane. Pure presentation: the session always composes its frame the
/// same way, and the frontend re-lays it out at draw time — which is
/// what lets this switch take effect mid-session.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum DsScreenStacking {
    /// The console's own arrangement, one screen above the other. The
    /// default: it's the shape players know the games by.
    #[default]
    Vertical,
    /// Side by side.
    Horizontal,
    /// Only the primary screen (see [`DsPrimaryScreen`]), full pane.
    PrimaryOnly,
}

/// Which DS screen leads the arrangement — sits on the left of a
/// horizontal pair, or on top of a vertical stack. Presentation only,
/// like [`DsScreenStacking`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum DsPrimaryScreen {
    /// The console's upper screen — where these games put the battle.
    #[default]
    Upper,
    /// The touch screen.
    Touch,
}

/// Whether matchmaking connections may/must go through the TURN
/// relay. `Auto` lets ICE pick the best route (direct when possible,
/// relay as fallback); `Always` forces every candidate through the
/// relay (`ice_transport_policy = Relay`); `Never` strips the TURN
/// servers from the ICE config entirely, so only direct routes are
/// attempted.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum RelayMode {
    #[default]
    Auto,
    Always,
    Never,
}

impl RelayMode {
    /// The `use_relay` argument `trill_signaling::connect` expects.
    pub fn use_relay(self) -> Option<bool> {
        match self {
            RelayMode::Auto => None,
            RelayMode::Always => Some(true),
            RelayMode::Never => Some(false),
        }
    }
}

impl std::fmt::Display for ThemeMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            ThemeMode::Light => "Light",
            ThemeMode::Dark => "Dark",
        })
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    #[serde(flatten)]
    pub library: trill_library::config::Config,

    pub nickname: Option<String>,
    #[serde(serialize_with = "ser_language", deserialize_with = "de_language")]
    pub language: unic_langid::LanguageIdentifier,
    /// Set on load when the stored language is one this build no longer
    /// ships (it was swapped for the fallback by [`de_language`]), and
    /// cleared once the user acknowledges the notice explaining why.
    /// Persisted so the notice survives a restart until it is dismissed.
    pub removed_language_notice_pending: bool,
    pub streamer_mode: bool,
    pub theme: ThemeMode,
    pub accent: AccentColor,
    /// The user-picked accent, stored as `#rrggbb`. Only sampled when
    /// [`Self::accent`] is [`AccentColor::Custom`].
    pub custom_accent: String,
    /// When `true`, the patch autoupdater (`patch::Autoupdater`)
    /// runs in the background and refreshes the local patch
    /// directory every 15 minutes. Defaults to true; off
    /// disables the background loop but leaves the Update button
    /// in the Patches tab working.
    #[serde(default = "default_true")]
    pub enable_patch_autoupdate: bool,
    /// GPU upscale effect applied to the emulator frame while it's
    /// drawn (the native frame is uploaded once and magnified in the
    /// fragment shader). Empty = nearest-neighbor pass-through
    /// (default). Other values: "hq2x", "hq3x", "hq4x", "mmpx".
    /// See `video::framebuffer::EFFECTS`.
    #[serde(default)]
    pub video_filter: String,
    /// When true, the emulator frame uses the full fractional
    /// scale that fits the window. Default (false) snaps to the
    /// largest whole-integer multiple of the source texture so
    /// every source pixel maps to the same host-pixel count —
    /// no bilinear shimmer at non-integer scales.
    #[serde(default)]
    pub fractional_scaling: bool,
    /// How a DS game's two screens stack in the emulator pane.
    /// Applied at draw time, so switching it mid-session re-lays the
    /// pane out immediately. Ignored for single-screen consoles.
    #[serde(default)]
    pub ds_screen_stacking: DsScreenStacking,
    /// Which DS screen leads the arrangement (left of a horizontal
    /// pair, top of a vertical stack). Applied at draw time like
    /// [`ds_screen_stacking`](Self::ds_screen_stacking).
    #[serde(default)]
    pub ds_primary_screen: DsPrimaryScreen,
    /// What sits behind the framebuffer. `hide_emulator_border` is the
    /// pre-menu field name (a bool) and remains a read alias, as does the
    /// numeric form (0 BNLC, 1 custom, 2 disabled) other builds wrote.
    #[serde(default, alias = "hide_emulator_border", deserialize_with = "de_border_preference")]
    pub border_preference: BorderPreference,
    /// The image or video shown when [`border_preference`](Self::border_preference)
    /// is [`BorderPreference::Custom`]. `None` until one is picked, which
    /// shows the plain black backdrop.
    #[serde(default)]
    pub border_image_path: Option<std::path::PathBuf>,
    /// When true, replay playback shows the input display overlay:
    /// one pad chip per side with the recorded buttons lit at the
    /// playhead. Toggled from the replay transport bar.
    #[serde(default)]
    pub show_replay_inputs: bool,
    /// How replay playback and training present the opponent's screen.
    /// The renderer only runs while this is not [`OpponentView::Off`].
    /// `show_opponent_pip` is the pre-menu field name and remains a read
    /// alias so existing configs migrate in place.
    #[serde(default, alias = "show_opponent_pip", deserialize_with = "de_opponent_view")]
    pub opponent_view: OpponentView,
    /// Width in logical pixels of each PvP setup drawer, `[self,
    /// opponent]`. Dragged from the drawer's inner edge during a match
    /// and persisted on release, so the next one opens the panes where
    /// the user left them.
    #[serde(default = "default_setup_pane_widths")]
    pub pvp_setup_pane_widths: [f32; 2],
    /// When true, the self-updater (`updater::Updater`) runs in
    /// the background and downloads any newer GitHub release.
    /// Toggle takes effect immediately via Settings; downloaded
    /// updates are applied on the next launch (or via the
    /// "Update Now" button in About).
    #[serde(default = "default_true")]
    pub enable_updater: bool,
    /// When true, the updater treats prereleases (semver pre
    /// segment, or GitHub-marked) as upgrade candidates.
    /// Sampled once at start; toggling requires a restart.
    #[serde(default)]
    pub allow_prerelease_upgrades: bool,
    /// Last unmaximized window size (logical pixels). Used as the
    /// `iced::window::Settings::size` at startup so the window comes
    /// back at the size the user left it. Updated on every Resized
    /// event *only* when the window isn't currently maximized — so
    /// maximizing + closing doesn't overwrite the restore size with
    /// the screen dimensions.
    #[serde(default)]
    pub last_window_size: Option<(f32, f32)>,
    /// Whether the window was maximized at last shutdown. Used to set
    /// `iced::window::Settings::maximized` at startup.
    #[serde(default)]
    pub last_window_maximized: bool,
    /// Safe mode for the geometry above: written just before the window
    /// is built with it, cleared as soon as the window opens. Finding it
    /// still set at startup means the previous launch died on the way to
    /// its first frame — which a restored size can cause. The saved size
    /// is *logical*, so the surface it asks for is that size times the
    /// DPI scale of whatever monitor the window lands on: a window sized
    /// on a 4K screen at 100% asks for an 8700×6672 surface when it
    /// reopens on a 300%-scaled panel, past the 8192 px maximum texture
    /// dimension, and `Surface::configure` answers that with a panic
    /// rather than an error. Which monitor that will be is unknowable
    /// before the window exists, so instead we notice the crash after
    /// the fact and drop the geometry instead of looping on it.
    #[serde(default)]
    pub window_geometry_unverified: bool,
    /// Last *fullscreen* window position (logical pixels) — the
    /// monitor origin the window parks at while fullscreen. Updated on
    /// Moved events only while fullscreen, and restored as the startup
    /// position only for a fullscreen relaunch, so it puts a fullscreen
    /// Trill back on the right monitor. Windowed positions are not
    /// persisted: restoring an exact x/y is janky on multi-monitor
    /// setups (saved coords can land off-screen or on the wrong
    /// display).
    #[serde(default)]
    pub last_window_position: Option<(f32, f32)>,
    /// Whether the app should launch (and stay) in fullscreen. The
    /// graphics-settings toggle calls `iced::window::set_mode` live;
    /// this value persists the user's choice across restarts.
    #[serde(default)]
    pub fullscreen: bool,
    /// Global UI scale factor, fed to `iced::application().scale_factor`.
    /// `1.0` = native; higher values enlarge every widget uniformly.
    /// Independent of the OS DPI scale — multiplies on top of it.
    #[serde(default = "default_ui_scale")]
    pub ui_scale: f32,

    /// Master output volume in `[0.0, 1.0]`. Multiplied into each
    /// audio sample by the frontend's audio binder; takes effect on
    /// the next buffer fill.
    #[serde(default = "default_volume")]
    pub volume: f32,
    /// Local frame delay in frames for PvP — how far behind the live
    /// netcode frontier the display core renders. Purely local (not negotiated
    /// with the peer); snapshotted into the match at start.
    #[serde(default = "default_frame_delay", deserialize_with = "de_frame_delay")]
    pub frame_delay: u32,
    /// Relay (TURN) usage policy for matchmaking connections. See
    /// [`RelayMode`]. Sampled at connect time.
    #[serde(default)]
    pub relay_mode: RelayMode,
    /// Last "blind my setup from the opponent" choice made in the
    /// netplay lobby. Seeded into `LobbyState::blind_setup` at connect
    /// time so the checkbox comes back the way the user last left it;
    /// each lobby remains independently toggleable thereafter.
    #[serde(default)]
    pub last_blind_setup: bool,
    /// Slide the opponent's setup drawer open automatically at PvP
    /// match start (when they haven't blinded their setup). Off, the
    /// drawer starts closed and the edge handle is the invitation.
    /// Sampled once when the session is installed; the drawer stays
    /// freely toggleable afterwards.
    #[serde(default)]
    pub show_opponent_setup: bool,

    /// User-editable input bindings (keyboard + gamepad). See
    /// [`crate::platform::input::Mapping::default`] for the
    /// out-of-the-box layout. Each GBA key can have multiple bindings.
    pub input_mapping: crate::platform::input::Mapping,

    /// Replay-viewer preference: temporarily run at least 2× while either
    /// player is in the custom screen.
    pub replay_custom_screen_speedup: bool,

    /// Replay-viewer preference: when a queued replay finishes, start the
    /// next one automatically. Off leaves the finished replay parked on its
    /// last frame; the skip button still advances by hand.
    pub replay_autoplay_queue: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            library: trill_library::config::Config::default(),
            nickname: None,
            language: default_language(),
            removed_language_notice_pending: false,
            streamer_mode: false,
            theme: ThemeMode::default(),
            accent: AccentColor::default(),
            custom_accent: DEFAULT_CUSTOM_ACCENT.to_string(),
            enable_patch_autoupdate: true,
            video_filter: String::new(),
            fractional_scaling: false,
            ds_screen_stacking: DsScreenStacking::default(),
            ds_primary_screen: DsPrimaryScreen::default(),
            border_preference: BorderPreference::default(),
            border_image_path: None,
            show_replay_inputs: false,
            opponent_view: OpponentView::Off,
            pvp_setup_pane_widths: default_setup_pane_widths(),
            enable_updater: true,
            allow_prerelease_upgrades: false,
            last_window_size: None,
            last_window_maximized: false,
            window_geometry_unverified: false,
            last_window_position: None,
            fullscreen: false,
            ui_scale: default_ui_scale(),
            volume: default_volume(),
            frame_delay: default_frame_delay(),
            relay_mode: RelayMode::default(),
            last_blind_setup: false,
            show_opponent_setup: false,
            input_mapping: crate::platform::input::Mapping::default(),
            replay_custom_screen_speedup: false,
            replay_autoplay_queue: true,
        }
    }
}

impl std::ops::Deref for Config {
    type Target = trill_library::config::Config;
    fn deref(&self) -> &Self::Target {
        &self.library
    }
}

impl std::ops::DerefMut for Config {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.library
    }
}

impl Config {
    /// The custom accent as RGB, falling back to the default when the
    /// persisted string isn't a valid hex color.
    pub fn custom_accent_rgb(&self) -> [u8; 3] {
        parse_hex_color(&self.custom_accent).unwrap_or([0xff, 0x5a, 0x00])
    }

    /// Where the crash supervisor rotates its session logs.
    pub fn logs_path(&self) -> std::path::PathBuf {
        self.data_path.join("logs")
    }

    pub fn load_or_create() -> Self {
        let Some(path) = config_path() else {
            log::warn!("could not resolve config dir, using defaults");
            return Self::default();
        };
        // Read before the load: `de_language` swaps a removed language for
        // the fallback, so afterwards the original choice is gone.
        let language_was_removed = trill_library::storage::read_opt(crate::library::storage(), &path)
            .ok()
            .flatten()
            .is_some_and(|raw| stored_language_was_removed(&raw));
        let mut config = trill_library::config::load_json_or_create(crate::library::storage(), &path, Self::defaults);
        if language_was_removed {
            config.removed_language_notice_pending = true;
        }
        // Host locations aren't persisted (see `cache_dir`), so bind
        // them on every load rather than only on a fresh default.
        config.library.cache_dir = cache_dir();
        config
    }

    /// Defaults with this platform's directories filled in.
    fn defaults() -> Self {
        Self {
            library: trill_library::config::Config {
                cache_dir: cache_dir(),
                ..trill_library::config::Config::with_data_path(default_data_path())
            },
            ..Self::default()
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        let Some(path) = config_path() else {
            return Err(std::io::Error::other("no config dir"));
        };
        trill_library::config::save_json(crate::library::storage(), &path, self)
    }
}

/// Debounced background writer for [`Config`]. The UI thread queues a
/// snapshot on every change ([`write`](Self::write)); a dedicated thread
/// coalesces bursts down to the newest snapshot and does the disk write,
/// so rapid selection changes cost one write and the render thread never
/// blocks on I/O. All writes happen on the one thread, so an older
/// snapshot can never land after a newer one.
pub struct Writer {
    tx: Option<std::sync::mpsc::Sender<Config>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Writer {
    pub fn new() -> Self {
        let (tx, rx) = std::sync::mpsc::channel::<Config>();
        let thread = std::thread::Builder::new()
            .name("config-writer".to_string())
            .spawn(move || {
                while let Ok(mut config) = rx.recv() {
                    // Coalesce a burst into its newest snapshot.
                    while let Ok(newer) = rx.try_recv() {
                        config = newer;
                    }
                    if let Err(e) = config.save() {
                        log::error!("failed to save config: {e}");
                    }
                }
            })
            .expect("spawn config writer");
        Self {
            tx: Some(tx),
            thread: Some(thread),
        }
    }

    pub fn write(&self, config: Config) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(config);
        }
    }

    /// Drain the queue and stop the thread — called before exit so the
    /// final write (window geometry, last selection) is on disk before
    /// the process ends. Idempotent; `write` after `flush` is a no-op.
    pub fn flush(&mut self) {
        self.tx = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        self.flush();
    }
}

/// The platform config directory Trill stores `config.json` under.
/// `None` only when the OS user-dirs lookup fails, the same degraded
/// case [`Config::load_or_create`] already tolerates.
pub fn config_dir() -> Option<std::path::PathBuf> {
    directories_next::ProjectDirs::from(QUALIFIER, ORGANIZATION, APPLICATION).map(|d| d.config_dir().to_path_buf())
}

/// The platform cache directory (e.g. `~/Library/Caches/com.hikaricalyx.trill5`
/// on macOS, `~/.cache/trill` on Linux) for derived data the app can
/// always recompute.
fn cache_dir() -> Option<std::path::PathBuf> {
    directories_next::ProjectDirs::from(QUALIFIER, ORGANIZATION, APPLICATION).map(|d| d.cache_dir().to_path_buf())
}

/// Where a fresh install puts its data. Falls back to `./trill-data` if
/// the user-dirs lookup fails, so the app still runs in degraded form
/// rather than panicking.
fn default_data_path() -> std::path::PathBuf {
    directories_next::UserDirs::new()
        .and_then(|u| u.document_dir().map(|d| d.join(DATA_DIR_NAME)))
        .unwrap_or_else(|| std::path::PathBuf::from("./trill-data"))
}

fn config_path() -> Option<std::path::PathBuf> {
    config_dir().map(|d| d.join(FILE_NAME))
}

#[cfg(test)]
mod tests {
    use super::*;
    use trill_library::config::DEFAULT_MATCHMAKING_ENDPOINT;

    /// A `config.json` as the single-struct config wrote it, every key
    /// present and every value off its default, so a key either half
    /// stops reading shows up as a changed value on the way back out.
    fn every_key() -> serde_json::Value {
        serde_json::json!({
            "nickname": "someone",
            "language": "ja-JP",
            "streamer_mode": true,
            "theme": "Light",
            "accent": "RollPink",
            "custom_accent": "#00cc88",
            "data_path": "/home/someone/Trill",
            "matchmaking_endpoint": "wss://example.invalid/mm",
            "patch_repo": "https://example.invalid/patches",
            "enable_patch_autoupdate": false,
            "video_filter": "hq3x",
            "fractional_scaling": true,
            "ds_screen_stacking": "Horizontal",
            "ds_primary_screen": "Touch",
            "border_preference": "Custom",
            "border_image_path": "/home/someone/Pictures/bg.webm",
            "show_replay_inputs": true,
            "opponent_view": "StackVertically",
            "pvp_setup_pane_widths": [300.0, 512.5],
            "enable_updater": false,
            "allow_prerelease_upgrades": true,
            "last_game": ["bn6", 1],
            "last_family": "bn6",
            "last_save_per_family": { "bn6": "saves/falzar.sav" },
            "last_patch_per_save": {
                "saves/falzar.sav": ["exe6_pvp", "1.2.3"],
                "saves/gregar.sav": null,
            },
            "last_match_type_per_family": { "bn6": [1, 0] },
            "favorite_patches": ["exe6_pvp"],
            "last_window_size": [1280.0, 720.0],
            "last_window_maximized": true,
            "window_geometry_unverified": true,
            "last_window_position": [-1920.0, 0.0],
            "fullscreen": true,
            "ui_scale": 1.25,
            "volume": 0.5,
            "frame_delay": 7,
            "relay_mode": "Never",
            "last_blind_setup": true,
            "show_opponent_setup": true,
            "input_mapping": serde_json::to_value(crate::platform::input::Mapping::default()).unwrap(),
            "replay_custom_screen_speedup": true,
            "replay_autoplay_queue": false,
        })
    }

    /// Splitting the settings model into a library half and a frontend
    /// half must not change what lands on disk: a full config loads into
    /// the two halves and writes back out as the same flat object, key
    /// for key and value for value.
    #[test]
    fn a_full_config_round_trips_unchanged() {
        let raw = every_key();
        let config: Config = serde_json::from_value(raw.clone()).unwrap();
        assert_eq!(serde_json::to_value(&config).unwrap(), raw);
    }

    /// A fresh config writes exactly the keys the single-struct config
    /// did: the library half isn't nested under a `library` key, and
    /// `cache_dir` (a host location, resolved per launch) stays out.
    #[test]
    fn a_default_config_writes_the_same_keys() {
        let keys = |v: &serde_json::Value| {
            v.as_object()
                .expect("config serializes as one object")
                .keys()
                .cloned()
                .collect::<std::collections::BTreeSet<_>>()
        };
        assert_eq!(
            keys(&serde_json::to_value(Config::default()).unwrap()),
            keys(&every_key())
        );
    }

    /// A config file from an older build — missing keys added since —
    /// still loads, with unset fields on both halves at their defaults.
    #[test]
    fn an_old_config_missing_keys_still_loads() {
        let raw = r#"{
            "nickname": "someone",
            "streamer_mode": true,
            "patch_repo": "https://example.invalid/patches",
            "frame_delay": 7,
            "input_mapping": { "keyboard": {} }
        }"#;
        let config: Config = serde_json::from_str(raw).unwrap();
        assert_eq!(config.nickname.as_deref(), Some("someone"));
        assert!(config.streamer_mode);
        assert_eq!(config.patch_repo, "https://example.invalid/patches");
        assert_eq!(config.frame_delay, 7);
        assert_eq!(config.matchmaking_endpoint, DEFAULT_MATCHMAKING_ENDPOINT);
        assert!(config.enable_patch_autoupdate);
        assert!(config.enable_updater);
        assert_eq!(config.ui_scale, 1.0);
        assert_eq!(config.volume, 1.0);
        assert_eq!(config.pvp_setup_pane_widths, [420.0; 2]);
        assert_eq!(config.language, trill_library::lang::UI_FALLBACK_LANG);
        assert_eq!(config.opponent_view, OpponentView::Off);
    }

    /// The backdrop choice survives from the old bool and numeric forms.
    #[test]
    fn older_border_settings_are_read_as_a_preference() {
        let load = |v: serde_json::Value| serde_json::from_value::<Config>(v).unwrap().border_preference;
        assert_eq!(load(serde_json::json!({})), BorderPreference::Bnlc);
        assert_eq!(
            load(serde_json::json!({ "hide_emulator_border": true })),
            BorderPreference::Disabled
        );
        assert_eq!(
            load(serde_json::json!({ "hide_emulator_border": false })),
            BorderPreference::Bnlc
        );
        assert_eq!(
            load(serde_json::json!({ "border_preference": 1 })),
            BorderPreference::Custom
        );
        assert_eq!(
            load(serde_json::json!({ "border_preference": "Disabled" })),
            BorderPreference::Disabled
        );
    }

    #[test]
    fn only_a_removed_stored_language_raises_the_notice() {
        assert!(stored_language_was_removed(br#"{"language":"en-US"}"#));
        assert!(stored_language_was_removed(br#"{"language":"de-DE"}"#));
        assert!(!stored_language_was_removed(br#"{"language":"zh-TW"}"#));
        assert!(!stored_language_was_removed(br#"{"language":"ko-KR"}"#));
        assert!(!stored_language_was_removed(br#"{}"#));
        assert!(!stored_language_was_removed(b"not json"));
    }
    /// A config written by a build that offered a since-removed
    /// translation keeps loading, with that language swapped for a
    /// shipped one rather than left pointing at missing strings.
    #[test]
    fn a_removed_language_falls_back_to_zh_cn() {
        let config: Config = serde_json::from_value(serde_json::json!({ "language": "de-DE" })).unwrap();
        assert_eq!(config.language, unic_langid::langid!("zh-CN"));

        let supported: Config = serde_json::from_value(serde_json::json!({ "language": "zh-TW" })).unwrap();
        assert_eq!(supported.language, unic_langid::langid!("zh-TW"));
    }

    #[test]
    fn legacy_names_still_load() {
        let config: Config =
            serde_json::from_value(serde_json::json!({ "show_opponent_pip": true, "accent": "BassGold" })).unwrap();
        assert_eq!(config.opponent_view, OpponentView::PictureInPicture);
        assert_eq!(config.accent, AccentColor::BassPurple);

        let off: Config = serde_json::from_value(serde_json::json!({ "show_opponent_pip": false })).unwrap();
        assert_eq!(off.opponent_view, OpponentView::Off);

        let json = serde_json::to_value(config).unwrap();
        assert_eq!(json.get("opponent_view"), Some(&serde_json::json!("PictureInPicture")));
        assert!(json.get("show_opponent_pip").is_none());
    }

    #[test]
    fn hex_colors_parse_both_lengths_with_or_without_hash() {
        assert_eq!(parse_hex_color("#ff5a00"), Some([0xff, 0x5a, 0x00]));
        assert_eq!(parse_hex_color("FF5A00"), Some([0xff, 0x5a, 0x00]));
        assert_eq!(parse_hex_color("  #f50  "), Some([0xff, 0x55, 0x00]));
        assert_eq!(parse_hex_color("#abc"), Some([0xaa, 0xbb, 0xcc]));
        assert_eq!(parse_hex_color("#12345"), None);
        assert_eq!(parse_hex_color("#gggggg"), None);
        assert_eq!(parse_hex_color("#颜色"), None);
        assert_eq!(hex_color([0x00, 0xcc, 0x88]), "#00cc88");
    }

    #[test]
    fn an_out_of_range_frame_delay_is_clamped_on_load() {
        let config: Config = serde_json::from_value(serde_json::json!({ "frame_delay": 99 })).unwrap();
        assert_eq!(config.frame_delay, crate::session::pvp::MAX_FRAME_DELAY);
    }
}
