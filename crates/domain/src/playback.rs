use crate::Source;
use std::time::Duration;

macro_rules! id {
    ($($name:ident),+) => { $(
        #[derive(Debug, Copy, Clone, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
        pub struct $name(pub u64);
    )+ };
}
id!(RecordingId, TrackId, QueueEntryId, AccountId, Generation);

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum SourceId {
    Local { content: u64 },
    YouTube { video: String },
    Catalog { storefront: String, song: String },
    Library { account: AccountId, item: String },
}

impl SourceId {
    pub fn provider(&self) -> Source {
        match self {
            Self::Local { .. } => Source::Local,
            Self::YouTube { .. } => Source::YouTube,
            Self::Catalog { .. } | Self::Library { .. } => Source::AppleMusic,
        }
    }

    pub fn label(&self) -> &'static str {
        match self.provider() {
            Source::Local => "Local",
            Source::AppleMusic => "Apple Music",
            Source::YouTube => "YouTube Music",
        }
    }

    pub fn check_scope(&self, account: &Account) -> Result<(), PlaybackError> {
        if let Self::YouTube { video } = self {
            return if video.len() == 11
                && video
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            {
                Ok(())
            } else {
                Err(PlaybackError::Unavailable)
            };
        }
        if self.provider() == Source::Local {
            return Ok(());
        }
        match account {
            Account::Expired => Err(PlaybackError::Expired),
            Account::Ready { id, storefront } => match self {
                Self::Library { account, .. } if id != account => Err(PlaybackError::WrongAccount),
                Self::Catalog {
                    storefront: market, ..
                } if market != storefront => Err(PlaybackError::Region),
                _ => Ok(()),
            },
            _ => Err(PlaybackError::Unavailable),
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub enum Account {
    #[default]
    SignedOut,
    Authorizing,
    Ready {
        id: AccountId,
        storefront: String,
    },
    Expired,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Entry {
    pub occurrence: QueueEntryId,
    pub recording: RecordingId,
    pub edition: TrackId,
    pub source: SourceId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackError {
    Unavailable,
    Offline,
    Expired,
    WrongAccount,
    Region,
    MissingFile,
    DeviceLost,
    Unsupported,
    Timeout,
    Crashed,
    StopUnconfirmed,
    NotEntitled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    Aac,
    Alac,
    Flac,
    Pcm,
}

/// No field implies another. In particular a catalog label cannot identify the stream.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Quality {
    pub catalog_lossless: Option<bool>,
    pub stream: Option<Codec>,
    pub decoded_hz: Option<u32>,
    pub decoded_bits: Option<u8>,
    pub processing_active: Option<bool>,
    pub output_hz: Option<u32>,
    pub output_bits: Option<u8>,
    pub converting: Option<bool>,
    pub engine_bit_perfect: Option<bool>,
    pub exclusive: Option<bool>,
    pub dop: Option<bool>,
    pub device_hz: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Session {
    pub occurrence: QueueEntryId,
    pub generation: Generation,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Start {
    pub session: Session,
    pub source: SourceId,
    pub offset: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub elapsed: Duration,
    pub confirmed_at: Duration,
}

impl Position {
    pub fn at(self, now: Duration, playing: bool) -> Duration {
        if playing {
            self.elapsed
                .saturating_add(now.saturating_sub(self.confirmed_at))
        } else {
            self.elapsed
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn identifiers_are_scoped_and_local_does_not_need_auth() {
        let account = Account::Ready {
            id: AccountId(1),
            storefront: "jp".into(),
        };
        let us = SourceId::Catalog {
            storefront: "us".into(),
            song: "1".into(),
        };
        let library = SourceId::Library {
            account: AccountId(2),
            item: "1".into(),
        };
        assert_ne!(us, library);
        assert_eq!(us.check_scope(&account), Err(PlaybackError::Region));
        assert_eq!(
            library.check_scope(&account),
            Err(PlaybackError::WrongAccount)
        );
        assert!(
            SourceId::Local { content: 1 }
                .check_scope(&Account::Expired)
                .is_ok()
        );
    }

    #[test]
    fn timestamps_never_underflow_or_advance_an_inactive_source() {
        let p = Position {
            elapsed: Duration::from_secs(4),
            confirmed_at: Duration::from_secs(3),
        };
        assert_eq!(p.at(Duration::ZERO, true), p.elapsed);
        assert_eq!(p.at(Duration::from_secs(7), false), p.elapsed);
        assert_eq!(p.at(Duration::from_secs(7), true), Duration::from_secs(8));
    }
}
