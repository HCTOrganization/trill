//! The art a session's emulator surface sits on: the game's background
//! from a Battle Network Legacy Collection install, when there is one.
//! Loaded once per game by a session launch, never while drawing.
//!
//! The user may replace that art with their own image or a looping video
//! (see [`view`]), or turn it off.
mod video;

/// Texture handle for `game`'s background art. Pulls the TGA out of the
/// appropriate BNLC volume's shared `exe.dat` and caches the decoded
/// handle per game. `None` whenever Steam / BNLC / the target entry
/// can't be read — the view drops the background widget instead of
/// degrading to a placeholder.
pub(super) fn load(game: &'static crate::library::game::Game) -> Option<iced::widget::image::Handle> {
    use std::collections::HashMap;
    use std::sync::LazyLock;
    static CACHE: LazyLock<std::sync::Mutex<HashMap<usize, Option<iced::widget::image::Handle>>>> =
        LazyLock::new(Default::default);
    let key = game as *const _ as usize;
    if let Some(cached) = CACHE.lock().unwrap().get(&key).cloned() {
        return cached;
    }
    // No BNLC release to borrow art from — the pane falls back to no
    // background, which it already does when BNLC is not installed.
    let bg = game.background?;
    let path = format!("exe/data/bg/{}", bg.tga);
    let handle = crate::library::bnlc::get(bg.volume)
        .and_then(|b| b.read_shared_file(&path))
        .and_then(|bytes| {
            // TGA has no magic prefix, so the image crate's
            // auto-detect refuses to guess it. Pass the format
            // explicitly — every shared-archive background is TGA.
            image::load_from_memory_with_format(&bytes, image::ImageFormat::Tga)
                .inspect_err(|e| log::warn!("bnlc bg {:?}/{}: decode: {e}", bg.volume, bg.tga))
                .ok()
        })
        .map(|img| {
            let rgba = img.into_rgba8();
            let (w, h) = rgba.dimensions();
            iced::widget::image::Handle::from_rgba(w, h, rgba.into_raw())
        });
    CACHE.lock().unwrap().insert(key, handle.clone());
    handle
}

/// File types the "Locate" picker offers for a custom backdrop: stills,
/// then the videos ffmpeg plays on a loop.
pub const PICKER_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "bmp", "webp", "mp4", "webm"];

/// Whether `path` names a video (played by ffmpeg) rather than a still.
/// Judged by extension, case-insensitively.
pub fn is_video(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("mp4") || e.eq_ignore_ascii_case("webm"))
}

/// Whether the backdrop for these settings animates, so the session needs
/// redraws even while the emulator itself is not producing frames.
pub fn is_animated(preference: crate::config::BorderPreference, custom: Option<&std::path::Path>) -> bool {
    preference == crate::config::BorderPreference::Custom && custom.is_some_and(is_video)
}

/// The decoded still at `path`, cached per path and re-read when the file's
/// modification time changes. `None` when it can't be read or decoded; the
/// view then falls back to black.
fn custom_image(path: &std::path::Path) -> Option<iced::widget::image::Handle> {
    use std::collections::HashMap;
    use std::sync::LazyLock;
    type Stamp = Option<std::time::SystemTime>;
    type Entry = (Stamp, Option<iced::widget::image::Handle>);
    static CACHE: LazyLock<std::sync::Mutex<HashMap<std::path::PathBuf, Entry>>> = LazyLock::new(Default::default);
    let modified: Stamp = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    if let Some((stamp, cached)) = CACHE.lock().unwrap().get(path).cloned() {
        if stamp == modified {
            return cached;
        }
    }
    let handle = image::open(path)
        .inspect_err(|e| log::warn!("custom backdrop {}: decode: {e}", path.display()))
        .ok()
        .map(|img| {
            let rgba = img.into_rgba8();
            let (w, h) = rgba.dimensions();
            iced::widget::image::Handle::from_rgba(w, h, rgba.into_raw())
        });
    CACHE
        .lock()
        .unwrap()
        .insert(path.to_path_buf(), (modified, handle.clone()));
    handle
}

/// The layer behind the emulator surface for the configured preference.
/// `bnlc` is the session's own BNLC art, loaded when it launched. A custom
/// video goes through the [`crate::platform::video::border`] shader (the
/// `image` widget flickers when handed a new handle every frame); stills and
/// BNLC art use `image`; everything else, including a custom file that can't
/// be read, is plain black.
pub fn view<'a, M: 'a>(
    bnlc: Option<iced::widget::image::Handle>,
    preference: crate::config::BorderPreference,
    custom: Option<&std::path::Path>,
) -> iced::Element<'a, M> {
    use crate::config::BorderPreference;
    use iced::Length::Fill;
    let still = match preference {
        BorderPreference::Bnlc => bnlc,
        BorderPreference::Custom => match custom {
            Some(path) if is_video(path) => {
                return match video::frame(path) {
                    Some(frame) => {
                        iced::widget::shader::Shader::new(crate::platform::video::border::Program::new(frame))
                            .width(Fill)
                            .height(Fill)
                            .into()
                    }
                    // No frame decoded yet, or ffmpeg can't play it.
                    None => black(),
                };
            }
            Some(path) => custom_image(path),
            None => None,
        },
        BorderPreference::Disabled => None,
    };
    match still {
        Some(handle) => iced::widget::image(handle)
            .width(Fill)
            .height(Fill)
            .content_fit(iced::ContentFit::Cover)
            .into(),
        None => black(),
    }
}

fn black<'a, M: 'a>() -> iced::Element<'a, M> {
    iced::widget::container(
        iced::widget::Space::new()
            .width(iced::Length::Fill)
            .height(iced::Length::Fill),
    )
    .style(|_: &iced::Theme| iced::widget::container::Style {
        background: Some(iced::Background::Color(iced::Color::BLACK)),
        ..Default::default()
    })
    .into()
}
