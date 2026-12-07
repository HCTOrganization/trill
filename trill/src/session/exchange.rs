//! The results screen's post-match save exchange: the model behind the
//! "exchange save files?" panel, and what happens to the opponent's save
//! when it arrives.
//!
//! The wire protocol and its ordering rules live in
//! [`trill_session::pvp::exchange`]. This is the host's half: it turns that
//! module's events into panel states, validates what comes in, and writes
//! it into the saves folder.
use std::path::{Path, PathBuf};
use std::sync::Arc;
use trill_session::pvp::exchange::{Event, SaveExchange};

/// Where the panel stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    /// The question is up, waiting for the local player's answer.
    Asking,
    /// The local player said yes. Waiting for the opponent, or for the
    /// files to cross.
    Exchanging,
    /// Over. The panel reports how it went until the player closes it.
    Done(Outcome),
}

/// How a finished exchange went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The opponent's save was written here.
    Saved(PathBuf),
    Failed(String),
}

/// A live post-match exchange, held by the results screen.
pub struct Exchange {
    /// Cancels the exchange when dropped, so closing or dismissing the
    /// results screen lets go of the connection.
    handle: Handle,
    /// The opponent's game: what their save is checked against.
    game: &'static trill_gamesupport::Game,
    opponent: String,
    pub phase: Phase,
    /// The opponent said yes before we answered, or at all.
    pub peer_offered: bool,
    /// Our save has been sent in full.
    sent: bool,
    /// The opponent's save has arrived and been dealt with.
    received: Option<Outcome>,
    /// The event stream, until [`start`](Self::start) hands it to the
    /// runtime.
    events: Option<tokio::sync::mpsc::UnboundedReceiver<Event>>,
}

struct Handle(Arc<SaveExchange>);

impl Drop for Handle {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

impl Exchange {
    pub fn new(
        exchange: Arc<SaveExchange>,
        events: tokio::sync::mpsc::UnboundedReceiver<Event>,
        game: &'static trill_gamesupport::Game,
        opponent: String,
    ) -> Self {
        Self {
            handle: Handle(exchange),
            game,
            opponent,
            phase: Phase::Asking,
            peer_offered: false,
            sent: false,
            received: None,
            events: Some(events),
        }
    }

    /// The work that makes the exchange run: one task reading the
    /// opponent, one forwarding what happens to the app as
    /// [`super::Message::Exchange`]. `None` once started.
    pub fn start(&mut self) -> Option<iced::Task<super::Message>> {
        let events = self.events.take()?;
        let run = self.handle.0.clone();
        let stream = futures::stream::unfold(events, |mut events| async move {
            events.recv().await.map(|event| (event, events))
        });
        Some(iced::Task::batch([
            iced::Task::stream(stream).map(super::Message::Exchange),
            iced::Task::future(async move {
                run.run().await;
                super::Message::NoOp
            }),
        ]))
    }

    /// The local player's answer. A yes moves on to waiting; a no is the
    /// caller's cue to drop the whole exchange. Either way the answer
    /// still has to reach the opponent.
    pub fn answer(&mut self, yes: bool) -> iced::Task<super::Message> {
        if yes {
            self.phase = Phase::Exchanging;
        }
        let exchange = self.handle.0.clone();
        iced::Task::future(async move {
            exchange.answer(yes).await;
            super::Message::NoOp
        })
    }

    /// Fold in something that happened on the wire. `false` means the
    /// exchange is over without a result and the panel should go away:
    /// the opponent said no, or left.
    pub fn apply(&mut self, event: Event, saves: &Path) -> bool {
        // A finished panel stays up until it is closed, whatever else
        // trickles in.
        if matches!(self.phase, Phase::Done(_)) {
            return true;
        }
        match event {
            Event::PeerOffered => self.peer_offered = true,
            Event::PeerDeclined | Event::Closed => return false,
            Event::Sent => self.sent = true,
            Event::Received(bytes) => {
                self.received = Some(match self.store(&bytes, saves) {
                    Ok(path) => Outcome::Saved(path),
                    Err(e) => Outcome::Failed(e),
                });
            }
            Event::Failed(e) => self.phase = Phase::Done(Outcome::Failed(e)),
        }
        // Both directions are done, or the received save was unusable.
        if matches!(self.phase, Phase::Exchanging) {
            match &self.received {
                Some(Outcome::Failed(e)) => self.phase = Phase::Done(Outcome::Failed(e.clone())),
                Some(saved) if self.sent => self.phase = Phase::Done(saved.clone()),
                _ => {}
            }
        }
        true
    }

    /// Check the opponent's save and write it into `saves`.
    fn store(&self, bytes: &[u8], saves: &Path) -> Result<PathBuf, String> {
        // Whatever the opponent's build committed to, what we file is
        // only worth keeping if it is a save for the game they played.
        self.game
            .parse_save(bytes)
            .map_err(|e| format!("not a valid save for this game: {e}"))?;
        let storage = crate::library::storage();
        storage.create_dir_all(saves).map_err(|e| e.to_string())?;
        let name = file_name(self.game.rom_code, &self.opponent, chrono::Local::now().naive_local());
        let path = unused_path(storage, saves, &name);
        trill_library::storage::write_atomic(storage, &path, bytes).map_err(|e| e.to_string())?;
        log::info!("save exchange: wrote {}", path.display());
        Ok(path)
    }
}

/// `<gameid>_<opponent>_<yyyyMMdd_HHmmss>.sav`, where the game id is the
/// four-character ROM code of the opponent's game.
fn file_name(rom_code: &[u8; 4], opponent: &str, at: chrono::NaiveDateTime) -> String {
    let game_id: String = rom_code
        .iter()
        .map(|&b| char::from(b))
        .filter(char::is_ascii_alphanumeric)
        .collect();
    // The opponent picks their own nickname: keep it from naming anything
    // but a file, and from running on.
    let opponent: String = opponent
        .chars()
        .filter(|c| !c.is_control() && !"/\\?%*:|\"<>. ".contains(*c))
        .take(32)
        .collect();
    let opponent = if opponent.is_empty() { "opponent" } else { &opponent };
    format!("{game_id}_{opponent}_{}.sav", at.format("%Y%m%d_%H%M%S"))
}

/// `name` in `dir`, or the first `name (n)` that is free: two exchanges
/// with the same opponent inside a second must not overwrite each other.
fn unused_path(storage: &dyn trill_library::storage::Storage, dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    if !storage.is_file(&path) {
        return path;
    }
    let stem = name.strip_suffix(".sav").unwrap_or(name);
    (2..)
        .map(|n| dir.join(format!("{stem}_{n}.sav")))
        .find(|p| !storage.is_file(p))
        .expect("an unbounded range has a free name")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at() -> chrono::NaiveDateTime {
        chrono::NaiveDate::from_ymd_opt(2025, 3, 9)
            .unwrap()
            .and_hms_opt(7, 5, 3)
            .unwrap()
    }

    #[test]
    fn file_name_follows_the_requested_pattern() {
        assert_eq!(file_name(b"BR5E", "Lan", at()), "BR5E_Lan_20250309_070503.sav");
    }

    #[test]
    fn file_name_strips_what_a_nickname_must_not_inject() {
        assert_eq!(
            file_name(b"BR5E", "..\\..\\evil/na:me*?\"<>|", at()),
            "BR5E_evilname_20250309_070503.sav"
        );
        assert_eq!(file_name(b"BR5E", "a\nb\u{7}c", at()), "BR5E_abc_20250309_070503.sav");
    }

    #[test]
    fn file_name_keeps_non_ascii_nicknames_and_caps_their_length() {
        assert_eq!(file_name(b"BR5E", "洛克人", at()), "BR5E_洛克人_20250309_070503.sav");
        let long = "x".repeat(100);
        assert_eq!(
            file_name(b"BR5E", &long, at()),
            format!("BR5E_{}_20250309_070503.sav", "x".repeat(32))
        );
    }

    #[test]
    fn file_name_falls_back_when_the_nickname_is_all_stripped() {
        assert_eq!(file_name(b"BR5E", "./ .", at()), "BR5E_opponent_20250309_070503.sav");
    }
}
