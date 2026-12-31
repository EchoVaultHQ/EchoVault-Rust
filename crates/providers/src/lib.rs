#![forbid(unsafe_code)]

pub mod countries;
pub mod youtube;
use echovault_domain::*;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub request: Generation,
    pub items: Vec<SourceId>,
    pub next: Option<String>,
}

#[derive(Default)]
pub struct Search {
    generation: u64,
    current: Option<(Source, Account)>,
}

impl Search {
    pub fn cancel(&mut self) {
        self.generation += 1;
        self.current = None;
    }

    pub fn begin(&mut self, source: Source, account: Account) -> Generation {
        self.cancel();
        self.current = Some((source, account));
        Generation(self.generation)
    }

    pub fn accepts(&self, page: &Page, account: &Account) -> bool {
        let Some((source, scope)) = &self.current else {
            return false;
        };
        scope == account
            && page.request == Generation(self.generation)
            && page
                .items
                .iter()
                .all(|item| item.provider() == *source && item.check_scope(scope).is_ok())
    }
}

pub trait Clock {
    fn now(&self) -> Duration;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Buffering,
    Paused,
    Playing(Quality),
    OutputChanged(Quality),
    Position(Duration),
    Seeked(Duration),
    Ended,
    Failed(PlaybackError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Pause,
    Resume,
    Seek(Duration),
}

pub trait Transport {
    fn capabilities(&self) -> Capabilities;
    fn configure(&mut self, _: &Output) -> Result<(), PlaybackError> {
        Err(PlaybackError::Unsupported)
    }
    fn volume(&mut self, _: u16) -> Result<(), PlaybackError> {
        Err(PlaybackError::Unsupported)
    }
    /// Nonblocking on the playback worker. Push-based adapters may use the inbox instead.
    fn poll_event(&mut self) -> Option<(Session, Event)> {
        None
    }
    fn start(&mut self, request: Start) -> Result<(), PlaybackError>;
    fn control(&mut self, session: Session, op: Operation) -> Result<(), PlaybackError>;
    /// Success confirms cancellation of preparation and release of output.
    fn stop(&mut self, session: Session) -> Result<(), PlaybackError>;
}

#[cfg(any(test, feature = "fixtures"))]
pub mod fixtures;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn canceled_query_and_changed_accounts_cannot_publish() {
        let mut search = Search::default();
        let account = Account::Ready {
            id: AccountId(5),
            storefront: "jp".into(),
        };
        let mut page = Page {
            request: search.begin(Source::AppleMusic, account.clone()),
            items: vec![SourceId::Library {
                account: AccountId(5),
                item: "fixture".into(),
            }],
            next: None,
        };
        assert!(search.accepts(&page, &account));
        assert!(!search.accepts(&page, &Account::SignedOut));
        let current = search.begin(Source::AppleMusic, account.clone());
        assert!(!search.accepts(&page, &account));
        page.request = current;
        search.cancel();
        assert!(!search.accepts(&page, &account));
        page.request = search.begin(Source::Local, account.clone());
        assert!(!search.accepts(&page, &account));
    }
}
