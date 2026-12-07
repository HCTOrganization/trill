//! The post-match save exchange: after a match ran to its end, either
//! player may offer to swap save files with the other.
//!
//! It rides the match's own control channel, which the host keeps open
//! past the session's teardown (see
//! [`PvpSession::start_save_exchange`](super::PvpSession::start_save_exchange)).
//!
//! The protocol is two offers and a transfer. Each player answers yes or
//! no; a no (or a closed connection) ends it for both. A yes sends a
//! [`SaveOffer`](trill_net_protocol::control::SaveOffer), and nothing else
//! leaves either machine until both offers have crossed: a player who
//! said no, or who has not answered yet, never has their file sent. Then
//! each side streams its own save, zstd-compressed, in chunks.
//!
//! The host drives it with two futures over one [`SaveExchange`]: [`run`]
//! reads the peer, and [`answer`] carries the local player's choice. What
//! happens is reported as [`Event`]s on the channel [`SaveExchange::new`]
//! returns.
//!
//! [`run`]: SaveExchange::run
//! [`answer`]: SaveExchange::answer
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use trill_net_protocol::control::{Packet, MAX_EXCHANGED_SAVE_LEN};

/// zstd level for the outgoing save. Saves are small and compress well,
/// so the default's speed is worth more than a few extra percent.
const ZSTD_LEVEL: i32 = 3;

/// What the exchange reports to the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The peer said yes first (or at all). Shown to the local player as
    /// "your opponent wants to exchange".
    PeerOffered,
    /// The peer said no. The exchange is over.
    PeerDeclined,
    /// The peer's connection closed before the exchange finished, which
    /// ends it the same way a no does.
    Closed,
    /// Our save has been sent in full.
    Sent,
    /// The peer's save arrived, decompressed. Untrusted: the host should
    /// validate it before it touches a file.
    Received(Vec<u8>),
    /// The exchange broke: a transport error, or the peer broke protocol.
    Failed(String),
}

/// A post-match save exchange over a kept-open [`Link`](trill_net::link::Link).
pub struct SaveExchange {
    link: Arc<trill_net::link::Link>,
    /// Our save file, as committed for the match (uncompressed).
    save: Vec<u8>,
    events: mpsc::UnboundedSender<Event>,
    cancel: CancellationToken,
    progress: Mutex<Progress>,
}

impl SaveExchange {
    /// Wrap `link` for an exchange offering `save`. The receiver yields
    /// the exchange's [`Event`]s.
    pub fn new(link: Arc<trill_net::link::Link>, save: Vec<u8>) -> (Arc<Self>, mpsc::UnboundedReceiver<Event>) {
        let (events, rx) = mpsc::unbounded_channel();
        let exchange = Arc::new(Self {
            link,
            save,
            events,
            cancel: CancellationToken::new(),
            progress: Mutex::new(Progress::default()),
        });
        (exchange, rx)
    }

    /// Stop [`run`](Self::run) and let go of the link. The connection
    /// closes once the last handle is gone, which the peer sees as the
    /// end of the exchange.
    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    fn emit(&self, event: Event) {
        // A closed channel means the host stopped listening.
        let _ = self.events.send(event);
    }

    /// The local player's answer. Yes offers the swap, and sends our save
    /// once the peer has offered too (immediately, if it already has). No
    /// tells the peer to stop waiting.
    pub async fn answer(&self, yes: bool) {
        if !yes {
            if let Err(e) = self.link.send_save_decline().await {
                log::debug!("save exchange: decline not delivered: {e}");
            }
            return;
        }
        if !self.progress.lock().unwrap().say_yes() {
            return;
        }
        if let Err(e) = self.link.send_save_offer().await {
            self.emit(Event::Failed(e.to_string()));
            return;
        }
        if self.progress.lock().unwrap().offer_delivered() {
            self.transfer().await;
        }
    }

    /// Read the peer until the exchange is over: its save arrived, it
    /// declined or left, it broke protocol, or [`cancel`](Self::cancel).
    pub async fn run(&self) {
        let mut incoming: Option<Incoming> = None;
        loop {
            let packet = tokio::select! {
                biased;
                _ = self.cancel.cancelled() => return,
                packet = self.link.next_exchange_packet() => packet,
            };
            let Some(packet) = packet else {
                self.emit(Event::Closed);
                return;
            };
            match packet {
                Packet::SaveOffer(_) => {
                    let (first, go) = self.progress.lock().unwrap().peer_offered();
                    if first {
                        self.emit(Event::PeerOffered);
                    }
                    if go {
                        self.transfer().await;
                    }
                }
                Packet::SaveDecline(_) => {
                    self.emit(Event::PeerDeclined);
                    return;
                }
                Packet::SaveStart(start) => {
                    // A save is only welcome after both sides said yes.
                    if incoming.is_some() || !self.progress.lock().unwrap().may_receive() {
                        self.emit(Event::Failed("unexpected save transfer".to_owned()));
                        return;
                    }
                    match Incoming::new(start.len) {
                        Ok(i) => incoming = Some(i),
                        Err(e) => {
                            self.emit(Event::Failed(e));
                            return;
                        }
                    }
                }
                Packet::SaveChunk(chunk) => {
                    let Some(receiving) = incoming.as_mut() else {
                        self.emit(Event::Failed("save data without a start".to_owned()));
                        return;
                    };
                    match receiving.feed(&chunk.chunk) {
                        Ok(None) => {}
                        Ok(Some(save)) => {
                            self.emit(Event::Received(save));
                            return;
                        }
                        Err(e) => {
                            self.emit(Event::Failed(e));
                            return;
                        }
                    }
                }
                // `next_exchange_packet` only yields the four above.
                _ => {}
            }
        }
    }

    /// Compress and send our save.
    async fn transfer(&self) {
        let compressed = match zstd::bulk::compress(&self.save, ZSTD_LEVEL) {
            Ok(c) => c,
            Err(e) => {
                self.emit(Event::Failed(format!("compress: {e}")));
                return;
            }
        };
        log::info!(
            "save exchange: sending {} bytes ({} compressed)",
            self.save.len(),
            compressed.len()
        );
        match self.link.send_save(&compressed).await {
            Ok(()) => self.emit(Event::Sent),
            Err(e) => self.emit(Event::Failed(e.to_string())),
        }
    }
}

/// Who has offered what, and whether our save is on its way. All the
/// ordering rules live here, apart from any I/O.
#[derive(Default)]
struct Progress {
    /// The local player said yes. Set before the offer is written, so a
    /// reply that races the write is never mistaken for an unsolicited one.
    local_yes: bool,
    /// Our offer has been written to the channel. The save must not
    /// overtake it: the peer only accepts a save after it has seen our offer.
    offer_sent: bool,
    peer_yes: bool,
    /// Our save has been (or is being) sent. Only ever flips once.
    sending: bool,
}

impl Progress {
    /// Our yes. `false` if we had already said it.
    fn say_yes(&mut self) -> bool {
        !std::mem::replace(&mut self.local_yes, true)
    }

    /// Our offer reached the channel. Whether our save is due now.
    fn offer_delivered(&mut self) -> bool {
        self.offer_sent = true;
        self.take_turn()
    }

    /// The peer's offer: whether it is the first one, and whether our save
    /// is due now.
    fn peer_offered(&mut self) -> (bool, bool) {
        let first = !std::mem::replace(&mut self.peer_yes, true);
        (first, self.take_turn())
    }

    /// Whether the peer's save may arrive.
    fn may_receive(&self) -> bool {
        self.local_yes && self.peer_yes
    }

    /// Our save is due once both offers are out, and goes out once.
    fn take_turn(&mut self) -> bool {
        let due = self.local_yes && self.offer_sent && self.peer_yes && !self.sending;
        self.sending |= due;
        due
    }
}

/// A peer's save being reassembled from its chunks.
struct Incoming {
    expected: usize,
    compressed: Vec<u8>,
}

impl Incoming {
    fn new(len: u64) -> Result<Self, String> {
        let expected = usize::try_from(len).unwrap_or(usize::MAX);
        if expected == 0 || expected > MAX_EXCHANGED_SAVE_LEN {
            return Err(format!("save transfer of {len} bytes refused"));
        }
        Ok(Self {
            expected,
            compressed: Vec::new(),
        })
    }

    /// Take the next chunk. Yields the decompressed save when the last
    /// byte of the announced length has arrived.
    fn feed(&mut self, chunk: &[u8]) -> Result<Option<Vec<u8>>, String> {
        if self.compressed.len() + chunk.len() > self.expected {
            return Err("save transfer overran its announced length".to_owned());
        }
        self.compressed.extend_from_slice(chunk);
        if self.compressed.len() < self.expected {
            return Ok(None);
        }
        // Bounded: a stream that inflates past the cap is an error, not an
        // allocation.
        zstd::bulk::decompress(&self.compressed, MAX_EXCHANGED_SAVE_LEN)
            .map(Some)
            .map_err(|e| format!("decompress: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_goes_out_once_when_the_peer_offers_second() {
        let mut p = Progress::default();
        assert!(p.say_yes());
        assert!(!p.offer_delivered());
        assert_eq!(p.peer_offered(), (true, true));
        // The same peer offer again changes nothing.
        assert_eq!(p.peer_offered(), (false, false));
    }

    #[test]
    fn save_goes_out_once_when_the_peer_offered_first() {
        let mut p = Progress::default();
        assert_eq!(p.peer_offered(), (true, false));
        assert!(p.say_yes());
        assert!(p.offer_delivered());
        assert!(!p.take_turn());
    }

    #[test]
    fn save_waits_for_our_offer_to_be_written() {
        // The peer's offer lands while our own is still being written:
        // our save must not go ahead of it.
        let mut p = Progress::default();
        assert!(p.say_yes());
        assert_eq!(p.peer_offered(), (true, false));
        assert!(p.offer_delivered());
    }

    #[test]
    fn nothing_is_sent_without_our_yes() {
        let mut p = Progress::default();
        assert_eq!(p.peer_offered(), (true, false));
        assert!(!p.may_receive());
        assert!(p.say_yes());
        assert!(p.may_receive());
    }

    #[test]
    fn saying_yes_twice_is_a_no_op() {
        let mut p = Progress::default();
        assert!(p.say_yes());
        assert!(!p.say_yes());
    }

    fn compressed(save: &[u8]) -> Vec<u8> {
        zstd::bulk::compress(save, ZSTD_LEVEL).unwrap()
    }

    #[test]
    fn incoming_reassembles_and_decompresses() {
        let save: Vec<u8> = (0..200_000u32).map(|i| (i / 7) as u8).collect();
        let wire = compressed(&save);
        assert!(wire.len() < save.len());
        let mut incoming = Incoming::new(wire.len() as u64).unwrap();
        let mut chunks = wire.chunks(trill_net_protocol::control::REVEAL_CHUNK_SIZE).peekable();
        let mut out = None;
        while let Some(chunk) = chunks.next() {
            let fed = incoming.feed(chunk).unwrap();
            if chunks.peek().is_some() {
                assert!(fed.is_none());
            } else {
                out = fed;
            }
        }
        assert_eq!(out.unwrap(), save);
    }

    #[test]
    fn incoming_refuses_bad_lengths() {
        assert!(Incoming::new(0).is_err());
        assert!(Incoming::new(MAX_EXCHANGED_SAVE_LEN as u64 + 1).is_err());
        assert!(Incoming::new(u64::MAX).is_err());
    }

    #[test]
    fn incoming_refuses_overrun() {
        let mut incoming = Incoming::new(4).unwrap();
        assert!(incoming.feed(&[0; 5]).is_err());
    }

    #[test]
    fn incoming_refuses_garbage() {
        let mut incoming = Incoming::new(8).unwrap();
        assert!(incoming.feed(&[0xde; 8]).is_err());
    }

    #[test]
    fn incoming_refuses_a_decompression_bomb() {
        let bomb = compressed(&vec![0u8; MAX_EXCHANGED_SAVE_LEN + 1]);
        assert!(bomb.len() < MAX_EXCHANGED_SAVE_LEN);
        let mut incoming = Incoming::new(bomb.len() as u64).unwrap();
        assert!(incoming.feed(&bomb).is_err());
    }
}
