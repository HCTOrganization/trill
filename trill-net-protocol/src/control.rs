//! Wire protocol for the reliable control/lobby channel: the `Packet`
//! enum + bincode framing (moved verbatim from the Trill bin crate's
//! `net/control/protocol.rs`), the commit/reveal `NegotiatedState` and
//! its commitment construction, and the reveal's chunking constant.
//!
//! `VERSION` is [`crate::PROTOCOL_VERSION`] itself, so the signaling
//! server's reject path and the per-peer Hello can't disagree. The Hello
//! carries it as a full u32 (varint-encoded): it used to be a u8, which
//! capped the version at 0xff.

use bincode::Options;
use std::sync::LazyLock;

pub const VERSION: u32 = crate::PROTOCOL_VERSION;

/// The reveal stream's chunking: the zstd'd [`NegotiatedState`] travels
/// as [`Chunk`] packets of at most this many payload bytes (the last
/// one smaller), inside the control channel's 64 KiB packet limit.
pub const REVEAL_CHUNK_SIZE: usize = 32 * 1024;

static BINCODE_OPTIONS: LazyLock<
    bincode::config::WithOtherLimit<
        bincode::config::WithOtherIntEncoding<bincode::config::DefaultOptions, bincode::config::VarintEncoding>,
        bincode::config::Bounded,
    >,
> = LazyLock::new(|| {
    bincode::DefaultOptions::new()
        .with_varint_encoding()
        .with_limit(64 * 1024)
});

static STATE_BINCODE_OPTIONS: LazyLock<
    bincode::config::WithOtherIntEncoding<bincode::config::DefaultOptions, bincode::config::VarintEncoding>,
> = LazyLock::new(|| bincode::DefaultOptions::new().with_varint_encoding());

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub enum Packet {
    // Handshake.
    Hello(Hello),

    // Ping.
    Ping(Ping),
    Pong(Pong),

    // Lobby.
    Settings(Settings),
    Commit(Commit),
    Uncommit(Uncommit),
    ChunkStart(ChunkStart),
    Chunk(Chunk),
    StartMatch(StartMatch),

    /// Sent once the sender's pair has finished priming to its link
    /// battle. Neither side advances a tick until it has both primed
    /// itself and seen this, so the two start within a round trip of
    /// each other however far apart their prime times land. See
    /// [`Primed`].
    Primed(Primed),

    // The live match's per-frame Input / EndOfRound / EndOfMatch traffic no
    // longer rides this reliable channel — it's the data plane's job, carried
    // as `data::wire` frames/markers over a separate unreliable channel (see
    // [`crate::data`]). Only lobby/handshake packets remain here, plus:
    /// Deliberate mid-match quit, sent just before teardown. The teardown's
    /// close_notify alone is ambiguous to the peer — its own reconnect
    /// produces the same clean EOF — so without this it burns the short
    /// reconnect path on us; the goodbye lets it end at once.
    /// A peer that predates this variant fails to decode it, which its
    /// mid-match watch ignores as stray traffic (hence no version bump) —
    /// it just falls back to that window.
    Goodbye(Goodbye),
    // Post-match save exchange, on this same channel once the match is
    // over (see [`SaveOffer`]). Appended last so every earlier variant
    // keeps its discriminant.
    SaveOffer(SaveOffer),
    SaveDecline(SaveDecline),
    SaveStart(SaveStart),
    SaveChunk(SaveChunk),
}

impl Packet {
    pub fn serialize(&self) -> bincode::Result<Vec<u8>> {
        BINCODE_OPTIONS.serialize(self)
    }

    pub fn deserialize(d: &[u8]) -> bincode::Result<Self> {
        BINCODE_OPTIONS.deserialize(d)
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct Hello {
    /// Widened from u8 at 0xCB20. Under varint encoding a value below 251
    /// is still the one byte an old peer sent, so an old peer's Hello
    /// decodes here as its (lower) version and is turned away as too old.
    /// Ours is three bytes, which an old peer can't decode as its u8
    /// field (trailing bytes), so it fails the handshake on its side too.
    pub protocol_version: u32,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct Commit {
    pub commitment: [u8; 16],
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct Uncommit {}

/// Opens a reveal stream: the total byte length of the zstd'd
/// NegotiatedState the Chunk packets that follow will carry. The
/// receiver counts arriving bytes against this — there is no
/// end-of-stream sentinel.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct ChunkStart {
    pub len: u64,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct Chunk {
    pub chunk: Vec<u8>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct Ping {
    pub ts: u16,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct Pong {
    pub ts: u16,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct PatchInfo {
    pub name: String,
    pub version: semver::Version,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct GameInfo {
    pub family_and_variant: (String, u8),
    pub patch: Option<PatchInfo>,
    /// How the sender's build simulates this game
    /// (`trill_match::Backend::sim_version`, the same number its
    /// replays are stamped with). Two builds that disagree here would
    /// simulate the same inputs into different matches, so the lobby
    /// refuses the pairing before either side commits.
    ///
    /// This is what keeps a change to one game's netplay from costing
    /// every game a [`crate::PROTOCOL_VERSION`] bump: the protocol
    /// version gates the wire, this gates the simulation, and only the
    /// games that actually changed are turned away.
    pub sim_version: u32,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    pub nickname: String,
    pub match_type: (u8, u8),
    pub game_info: Option<GameInfo>,
    pub blind_setup: bool,
    /// The sender has input macros (or the Y-as-B+Left remap) that will
    /// play in the game it has picked. Shown to both players in the lobby;
    /// the session plays macros in the match only if this was announced.
    pub macros_enabled: bool,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct StartMatch {}

/// "My pair is primed and I am ready to tick."
///
/// Priming is a pure function of ROM/save/rtc, so both peers walk to the
/// same state — but they take as long as their own hardware takes, and
/// nothing else on the wire marks the boundary. Without this the peer
/// that finishes first starts advancing alone, piling its own inputs up
/// with nothing to match them against, and trips the input-queue stall
/// watchdog into a spurious mid-match reconnect while the other side is
/// still walking menus.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct Primed {}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct Goodbye {}
/// Largest save file the post-match exchange accepts, both as the zstd
/// stream on the wire and once decompressed. Real saves are under 1 MiB;
/// the cap only stops a hostile peer from making us buffer or inflate
/// without bound.
pub const MAX_EXCHANGED_SAVE_LEN: usize = 8 * 1024 * 1024;
/// "I want to swap save files." Sent once the sender has said yes after a
/// match. Nothing is transferred until both sides have sent one: each
/// peer starts sending its own save on the second offer it sees (its own
/// or the peer's), so a "no" never leaks a file.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct SaveOffer {}
/// "No, thanks." Ends the exchange for both sides.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct SaveDecline {}
/// Opens a save transfer: the total byte length of the zstd stream the
/// [`SaveChunk`] packets that follow carry (chunked at
/// [`REVEAL_CHUNK_SIZE`]). There is no end-of-stream sentinel.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct SaveStart {
    pub len: u64,
}
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct SaveChunk {
    pub chunk: Vec<u8>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct NegotiatedState {
    pub nonce: [u8; 16],
    /// Sender's wall clock at commit time, milliseconds since the unix epoch.
    /// The offerer's value becomes the match clock: the fixed time every core
    /// on both sides pins its cart RTC to, and the `ts` recorded in the replay
    /// metadata — so RTC-reading games (exe45) run deterministically in PvP
    /// and on playback.
    pub ts: u64,
    pub save_data: Vec<u8>,
}

impl NegotiatedState {
    pub fn serialize(&self) -> bincode::Result<Vec<u8>> {
        STATE_BINCODE_OPTIONS.serialize(self)
    }

    pub fn deserialize(d: &[u8]) -> bincode::Result<Self> {
        STATE_BINCODE_OPTIONS.deserialize(d)
    }
}

/// `Shake128("tango:lobby:" || buf)` truncated to 16 bytes — the commitment
/// hash over the compressed reveal. Shared by the lobby challenge flow and the
/// peer-to-peer reveal verification so both ends agree on the construction.
///
/// The `tango:lobby:` label is a wire constant, deliberately not renamed with
/// the application: changing it would silently break the commitment match with
/// peers on an older build instead of failing the version check first.
pub fn make_commitment(buf: &[u8]) -> [u8; 16] {
    use sha3::digest::{ExtendableOutput, Update, XofReader};
    let mut h = sha3::Shake128::default();
    h.update(b"tango:lobby:");
    h.update(buf);
    let mut out = [0u8; 16];
    h.finalize_xof().read(&mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_exchange_packets_roundtrip() {
        for packet in [
            Packet::SaveOffer(SaveOffer {}),
            Packet::SaveDecline(SaveDecline {}),
            Packet::SaveStart(SaveStart { len: 123_456 }),
            Packet::SaveChunk(SaveChunk {
                chunk: vec![0x5a; REVEAL_CHUNK_SIZE],
            }),
        ] {
            let bytes = packet.serialize().unwrap();
            let back = Packet::deserialize(&bytes).unwrap();
            assert_eq!(format!("{packet:?}"), format!("{back:?}"));
        }
    }

    #[test]
    fn save_exchange_variants_leave_earlier_discriminants_alone() {
        // Variant index is the first varint byte; an old peer's Goodbye
        // must still decode as one.
        assert_eq!(Packet::Goodbye(Goodbye {}).serialize().unwrap(), vec![10]);
        assert_eq!(Packet::SaveOffer(SaveOffer {}).serialize().unwrap(), vec![11]);
    }
}
