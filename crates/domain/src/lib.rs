#![forbid(unsafe_code)]

mod audio;
pub use audio::*;
mod playback;
pub use playback::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Local,
    AppleMusic,
    YouTube,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    MissingRenderer,
    UnsupportedPlatform,
    SessionExpired,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Capability {
    #[default]
    Unknown,
    Unavailable(Reason),
    Simulated,
    Verified,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Capabilities {
    pub catalog: Capability,
    pub authorization: Capability,
    pub playback: Capability,
    pub pause: Capability,
    pub seek: Capability,
    pub stop: Capability,
    pub session_invalidation: Capability,
    pub lossless: Capability,
    pub queue_hint: Capability,
    pub gapless: Capability,
    pub device_selection: Capability,
    pub normalization: Capability,
    pub equalizer: Capability,
    pub exclusive: Capability,
    pub dop: Capability,
    pub bit_perfect: Capability,
}

impl Source {
    /// Initial snapshot on hosts with no installed renderer or signed-in account.
    pub fn initial(self) -> Capabilities {
        let blocked = Capability::Unavailable(match self {
            Self::Local => Reason::MissingRenderer,
            Self::AppleMusic | Self::YouTube => Reason::UnsupportedPlatform,
        });
        Capabilities {
            playback: blocked,
            pause: blocked,
            seek: blocked,
            stop: blocked,
            lossless: blocked,
            ..Capabilities::default()
        }
    }
}

impl Capabilities {
    pub fn invalidate_session(&mut self) {
        let expired = Capability::Unavailable(Reason::SessionExpired);
        self.authorization = expired;
        self.playback = expired;
        self.pause = expired;
        self.seek = expired;
        self.stop = expired;
        self.lossless = expired;
    }

    /// Session-level evidence only. OS distribution and output checks are separate.
    pub fn verified_subscription_transport(&self) -> bool {
        [
            self.authorization,
            self.playback,
            self.pause,
            self.seek,
            self.stop,
            self.session_invalidation,
            self.lossless,
        ]
        .iter()
        .all(|c| *c == Capability::Verified)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Capability::*;

    #[test]
    fn catalog_and_simulation_cannot_prove_subscription_audio() {
        let mut apple = Source::AppleMusic.initial();
        assert_eq!(apple.playback, Unavailable(Reason::UnsupportedPlatform));
        apple.catalog = Verified;
        assert!(!apple.verified_subscription_transport());
        apple = Capabilities {
            catalog: Verified,
            authorization: Verified,
            playback: Verified,
            pause: Verified,
            seek: Verified,
            stop: Verified,
            session_invalidation: Verified,
            lossless: Simulated,
            ..Default::default()
        };
        assert!(!apple.verified_subscription_transport());
        apple.lossless = Verified;
        assert!(apple.verified_subscription_transport());
        apple.invalidate_session();
        assert!(!apple.verified_subscription_transport());
        assert_eq!(apple.seek, Unavailable(Reason::SessionExpired));
        assert_eq!(apple.catalog, Verified);
    }
}
