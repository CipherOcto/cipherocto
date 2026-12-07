//! Onion Relay Routing — the substrate's private transport (RFC-0858).
//!
//! An onion is a message encrypted in layers, one layer per relay hop, with
//! the payload sealed to the **destination** rather than to the exit relay.
//! A relay opens exactly one layer and forwards what it finds; it never sees
//! the payload, and the exit relay is not the destination.
//!
//! **What the protocol provides.** The payload's confidentiality against the
//! relays on the path, and the destination's identity isolation from them.
//!
//! **What it does not provide.** It provides **no forward secrecy** against a
//! relay's key compromise: §3.3's hop agreement is ephemeral-**static**, so
//! a relay's static key compromise exposes that relay's past **and** future
//! hop layers. It provides **no** resistance to traffic analysis (§6.3): the
//! cover traffic is a rate that is off by default, and §6.3 says plainly
//! that the cover traffic is **not** indistinguishable from live traffic.
//! Neither this header nor any module in it says otherwise.
//!
//! The modules divide by the RFC's own structure:
//!
//! | Module       | RFC section | What it holds                                            |
//! | ------------ | ----------- | -------------------------------------------------------- |
//! | [`session`]  | §4.1, §4.2, §10 | The labelled derivation family, the keyed MAC, the replay state, the duplicate set and the source's counter store. |
//! | [`types`]    | §2.1, §2.2, §2.6, §2.7 | The wire structures and the local records, the layered route root, the inclusion paths and the route commitment. |
//! | [`onion`]    | §3.1, §3.2  | Construction at the source and peeling at each relay.   |
//! | [`route`]    | §2.7.7, §5, §8, §9 | The carrier ceiling and the maximum plaintext, multi-transport paths and route rotation. |
//! | [`cover_traffic`] | §6   | The cover rate, the cover payload and the cover route's constraints. |
//! | [`error`]    | §2.4, §2.7.6 | The twenty-three variants and the eighteen reason names. The **version gate** itself is not here: it is [`types::OuterHeader::peek_version`] plus the check in [`onion`]'s peel and open procedures (§3.2 step 2). |

pub mod cover_traffic;
pub mod epoch;
pub mod error;
pub mod onion;
pub mod route;
pub mod session;
pub mod types;

pub use error::OrrError;
pub use types::{
    DestinationDescriptor, HopRecord, NextHopInstructions, OuterHeader, PROTOCOL_VERSION,
};
