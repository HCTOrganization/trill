//! Decoding a custom video backdrop (MP4, WebM) with the bundled `ffmpeg`.
//!
//! One shared decoder thread plays the clip on a loop and publishes its most
//! recent frame. The view samples that frame while drawing, which keeps both
//! the decode and the ffmpeg process off the UI thread. The thread stops
//! itself shortly after the view stops asking for frames (the session
//! closed), so no ffmpeg is left running in the background.
use crate::platform::video::border::Frame;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

/// How long the decoder keeps running after the backdrop stops being drawn.
const IDLE: Duration = Duration::from_secs(2);

/// Memory budget for caching a clip's decoded RGBA frames. A clip that fits
/// loops seamlessly from memory; a larger one is re-streamed from ffmpeg on
/// every pass, which leaves a brief gap at the loop point.
const CACHE_BUDGET: usize = 512 * 1024 * 1024;

/// A running decoder, as seen from the view.
struct Decoder {
    path: PathBuf,
    latest: Arc<Mutex<Option<Frame>>>,
    /// Set to stop the thread (the source path changed).
    stop: Arc<AtomicBool>,
    /// Set by the thread once it has exited, so the next lookup restarts it.
    finished: Arc<AtomicBool>,
    /// Refreshed on every lookup; the thread exits when it goes stale.
    last_access: Arc<Mutex<Instant>>,
}

/// The newest decoded frame of the looping clip at `path`, starting (or
/// restarting) the decoder when the path changed or the last one exited.
///
/// The last frame shown for a path is kept, so a restart does not flash
/// black. Only a path never decoded before returns `None` (the view then
/// draws the black backdrop) until its first frame arrives.
pub(super) fn frame(path: &Path) -> Option<Frame> {
    static ACTIVE: LazyLock<Mutex<Option<Decoder>>> = LazyLock::new(Default::default);
    static LAST: LazyLock<Mutex<Option<(PathBuf, Frame)>>> = LazyLock::new(Default::default);

    let mut active = ACTIVE.lock().unwrap();
    let alive = active
        .as_ref()
        .is_some_and(|d| d.path == path && !d.finished.load(Ordering::Relaxed));
    if !alive {
        if let Some(old) = active.as_ref() {
            old.stop.store(true, Ordering::Relaxed);
        }
        *active = start(path);
    }
    let fresh = active.as_ref().and_then(|d| {
        *d.last_access.lock().unwrap() = Instant::now();
        d.latest.lock().unwrap().clone()
    });
    let mut last = LAST.lock().unwrap();
    match fresh {
        Some(frame) => {
            *last = Some((path.to_path_buf(), frame.clone()));
            Some(frame)
        }
        None => last.as_ref().filter(|(p, _)| p == path).map(|(_, f)| f.clone()),
    }
}

/// Spawns the decoder thread. ffmpeg launch and probe failures are handled
/// on the thread, where they leave the backdrop on its black fallback.
fn start(path: &Path) -> Option<Decoder> {
    let latest = Arc::new(Mutex::new(None));
    let stop = Arc::new(AtomicBool::new(false));
    let finished = Arc::new(AtomicBool::new(false));
    let last_access = Arc::new(Mutex::new(Instant::now()));
    let decoder = Decoder {
        path: path.to_path_buf(),
        latest: latest.clone(),
        stop: stop.clone(),
        finished: finished.clone(),
        last_access: last_access.clone(),
    };
    let path = path.to_path_buf();
    let spawned = std::thread::Builder::new().name("backdrop-video".into()).spawn({
        let path = path.clone();
        move || {
            run(&path, &latest, &stop, &last_access);
            finished.store(true, Ordering::Relaxed);
        }
    });
    match spawned {
        Ok(_) => Some(decoder),
        Err(e) => {
            log::warn!("backdrop video {}: thread spawn: {e}", path.display());
            None
        }
    }
}

/// Decoder thread body: probe the size, play the first pass straight from
/// ffmpeg while caching its frames, then loop (from the cache when the clip
/// fits the budget, else by re-running ffmpeg).
fn run(path: &Path, latest: &Mutex<Option<Frame>>, stop: &AtomicBool, last_access: &Mutex<Instant>) {
    // Unique across loops and clips, so the shader skips re-uploading a
    // revision it already holds.
    static NEXT_REVISION: AtomicU64 = AtomicU64::new(0);

    let (width, height) = match probe_dimensions(path) {
        Ok(dims) => dims,
        Err(e) => {
            log::warn!("backdrop video {}: probe: {e}", path.display());
            return;
        }
    };
    let frame_len = width as usize * height as usize * 4;
    if frame_len == 0 {
        return;
    }
    let stopped = || stop.load(Ordering::Relaxed) || last_access.lock().unwrap().elapsed() > IDLE;
    let publish = |pixels: Arc<Vec<u8>>| {
        *latest.lock().unwrap() = Some(Frame {
            pixels,
            width,
            height,
            revision: NEXT_REVISION.fetch_add(1, Ordering::Relaxed),
        });
    };

    // First pass: play from ffmpeg (paced by `-re`), caching the frames.
    let mut cache: Vec<Arc<Vec<u8>>> = Vec::new();
    let mut cache_ok = true;
    let mut first_frame: Option<Instant> = None;
    let mut last_frame = Instant::now();
    let (_, eof) = stream_pass(path, frame_len, &stopped, |px| {
        let now = Instant::now();
        first_frame.get_or_insert(now);
        last_frame = now;
        publish(px.clone());
        if cache_ok {
            if (cache.len() + 1) * frame_len > CACHE_BUDGET {
                cache_ok = false;
                cache = Vec::new();
            } else {
                cache.push(px);
            }
        }
    });
    if stopped() {
        return;
    }

    // The whole clip fits: loop it from memory at its own frame rate.
    if cache_ok && eof && cache.len() > 1 {
        let span = last_frame.saturating_duration_since(first_frame.unwrap_or(last_frame));
        let interval = span
            .checked_div(cache.len() as u32 - 1)
            .filter(|d| !d.is_zero())
            .unwrap_or(Duration::from_millis(33));
        loop {
            for px in &cache {
                if stopped() {
                    return;
                }
                publish(px.clone());
                std::thread::sleep(interval);
            }
        }
    }

    // Too large to cache (or a single frame): re-run the pass each time.
    let mut dry_passes = 0u32;
    while !stopped() {
        let (got_frame, _) = stream_pass(path, frame_len, &stopped, &publish);
        if got_frame {
            dry_passes = 0;
        } else {
            // Two empty passes in a row means ffmpeg cannot decode the file.
            dry_passes += 1;
            if dry_passes >= 2 {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}

/// Runs one ffmpeg pass over `path`, handing each raw RGBA frame to
/// `on_frame`. Returns `(got_any_frame, reached_eof)`; ends early, without
/// `eof`, when `stopped` turns true.
fn stream_pass(
    path: &Path,
    frame_len: usize,
    stopped: &dyn Fn() -> bool,
    mut on_frame: impl FnMut(Arc<Vec<u8>>),
) -> (bool, bool) {
    let mut child = match spawn_stream(path) {
        Ok(c) => c,
        Err(e) => {
            log::warn!("backdrop video {}: ffmpeg spawn: {e}", path.display());
            return (false, false);
        }
    };
    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return (false, false);
    };
    let mut reader = std::io::BufReader::new(stdout);
    let (mut got, mut eof) = (false, false);
    loop {
        if stopped() {
            break;
        }
        // A fixed-size read keeps frame boundaries aligned. Failing means
        // end of stream (or a short final read), which ends the pass.
        let mut buf = vec![0u8; frame_len];
        if reader.read_exact(&mut buf).is_err() {
            eof = true;
            break;
        }
        on_frame(Arc::new(buf));
        got = true;
    }
    let _ = child.kill();
    let _ = child.wait();
    (got, eof)
}

/// A muted, native-rate ffmpeg pass writing fixed-size raw RGBA frames to
/// stdout. Looping is left to the caller.
fn spawn_stream(path: &Path) -> std::io::Result<std::process::Child> {
    let mut cmd = std::process::Command::new(resolve_ffmpeg());
    cmd.args(["-hide_banner", "-loglevel", "error", "-re", "-i"])
        .arg(path)
        .args(["-an", "-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    no_window(&mut cmd);
    cmd.spawn()
}

/// The clip's pixel size, read off its first frame decoded to a BMP.
fn probe_dimensions(path: &Path) -> anyhow::Result<(u32, u32)> {
    let mut cmd = std::process::Command::new(resolve_ffmpeg());
    cmd.args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(path)
        .args(["-an", "-frames:v", "1", "-f", "image2pipe", "-vcodec", "bmp", "pipe:1"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    no_window(&mut cmd);
    let out = cmd.output()?;
    anyhow::ensure!(out.status.success(), "ffmpeg probe exited {:?}", out.status);
    let img = image::load_from_memory_with_format(&out.stdout, image::ImageFormat::Bmp)?;
    Ok((img.width(), img.height()))
}

/// Keeps ffmpeg from flashing a console window on Windows.
fn no_window(cmd: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

/// `ffmpeg` beside the running executable if it is there, else whatever
/// `PATH` finds. The same lookup replay export uses.
fn resolve_ffmpeg() -> PathBuf {
    let mut beside = std::env::current_exe()
        .ok()
        .as_ref()
        .and_then(|p| p.parent())
        .map(|p| p.join("ffmpeg"))
        .unwrap_or_else(|| "ffmpeg".into());
    beside.set_extension(std::env::consts::EXE_EXTENSION);
    if beside.exists() {
        beside
    } else {
        "ffmpeg".into()
    }
}
