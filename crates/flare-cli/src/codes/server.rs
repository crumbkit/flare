//! The recovery of `flare serve`'s failure when another program holds its
//! port.

use super::Failed;
use crumbkit::{Call, Recovery, Then};

/// Which port another program holds when `flare serve` cannot listen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeldPort {
    /// The port of the address that `hosted.listen` in the config names.
    Hosted,
}

/// The recovery of `server::port_in_use`: free the port, then run
/// `again`, the failed `flare serve`, or a bare `flare serve` when it is
/// not known.
pub(super) fn port_in_use(port: u16, held: HeldPort, again: Option<Call>) -> Recovery {
    let again = again.unwrap_or_else(|| Call::new(&["serve"]));
    match held {
        HeldPort::Hosted => Recovery::after(
            format!(
                "stop the program that holds port {port}, which hosted.listen in the config names"
            ),
            Then::Run(again),
        ),
    }
}

impl Failed {
    /// The same failure naming `again`, the failed `flare serve` with its
    /// arguments, when a port was held.
    pub(crate) fn serving_again(mut self, again: Call) -> Self {
        if let Self::PortInUse { again: slot, .. } = &mut self {
            *slot = Some(again);
        }
        self
    }
}

#[cfg(test)]
mod tests;
