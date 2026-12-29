#![forbid(unsafe_code)]

//! Policy for an authorized provider boundary. No tokens, URLs or credentials
//! cross the account interface. The platform owns login and cursor storage.
//! The separate public chart client only handles public Apple Music links.
pub mod charts;
pub mod library;
use echovault_domain::*;
use echovault_providers::{Operation, Transport};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    SignedOut,
    Denied,
    Expired,
    Offline,
    Region,
    Stale,
    Finished,
    InvalidPage,
    RateLimited { retry_at: Duration },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthAttempt(u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Request {
    generation: u64,
    pub cursor: Option<Cursor>,
}

pub struct Results {
    pub items: Vec<SourceId>,
    pub next: Option<Cursor>,
}

#[derive(Default)]
pub struct Catalog {
    account: Account,
    generation: u64,
    current: Option<Request>,
    blocked_until: Duration,
    expired_id: Option<AccountId>,
}

impl Catalog {
    pub fn account(&self) -> &Account {
        &self.account
    }

    pub fn cancel(&mut self) {
        self.generation += 1;
        self.current = None;
    }

    pub fn logout(&mut self) {
        self.cancel();
        self.account = Account::SignedOut;
        self.expired_id = None;
        self.blocked_until = Duration::ZERO;
    }

    pub fn authorize(&mut self) -> AuthAttempt {
        self.logout();
        self.account = Account::Authorizing;
        AuthAttempt(self.generation)
    }

    pub fn refresh(&mut self) -> Result<AuthAttempt, Problem> {
        if self.account != Account::Expired || self.expired_id.is_none() {
            return Err(Problem::SignedOut);
        }
        self.cancel();
        self.account = Account::Authorizing;
        Ok(AuthAttempt(self.generation))
    }

    pub fn complete(
        &mut self,
        attempt: AuthAttempt,
        identity: Result<(AccountId, String), Problem>,
    ) -> Result<(), Problem> {
        if self.account != Account::Authorizing || attempt != AuthAttempt(self.generation) {
            return Err(Problem::Stale);
        }
        match identity {
            Ok((id, storefront))
                if self.expired_id.is_none_or(|expected| id == expected)
                    && !storefront.is_empty() =>
            {
                self.account = Account::Ready { id, storefront };
                self.expired_id = None;
                Ok(())
            }
            other => {
                self.logout();
                Err(other.err().unwrap_or(Problem::Denied))
            }
        }
    }

    fn available(&self, now: Duration) -> Result<(), Problem> {
        match self.account {
            Account::Expired => Err(Problem::Expired),
            Account::Ready { .. } if now < self.blocked_until => Err(Problem::RateLimited {
                retry_at: self.blocked_until,
            }),
            Account::Ready { .. } => Ok(()),
            _ => Err(Problem::SignedOut),
        }
    }

    pub fn begin(&mut self, now: Duration) -> Result<Request, Problem> {
        self.available(now)?;
        self.cancel();
        let request = Request {
            generation: self.generation,
            cursor: None,
        };
        self.current = Some(request);
        Ok(request)
    }

    pub fn next(&self, now: Duration) -> Result<Request, Problem> {
        self.available(now)?;
        self.current.ok_or(Problem::Finished)
    }

    pub fn receive(
        &mut self,
        request: Request,
        reply: Result<Results, Problem>,
    ) -> Result<Vec<SourceId>, Problem> {
        if self.current != Some(request) {
            return Err(Problem::Stale);
        }
        self.cancel();
        let page = match reply {
            Ok(page) => page,
            Err(problem) => {
                match problem {
                    Problem::Expired => {
                        if let Account::Ready { id, .. } = self.account {
                            self.expired_id = Some(id);
                        }
                        self.account = Account::Expired;
                    }
                    Problem::Denied | Problem::SignedOut => self.logout(),
                    Problem::RateLimited { retry_at } => {
                        self.blocked_until = retry_at;
                        self.current = Some(Request {
                            generation: self.generation,
                            ..request
                        });
                    }
                    _ => {}
                }
                return Err(problem);
            }
        };
        if page.next.is_some() && page.next == request.cursor {
            return Err(Problem::InvalidPage);
        }
        for source in &page.items {
            if source.provider() != Source::AppleMusic {
                return Err(Problem::InvalidPage);
            }
            source.check_scope(&self.account).map_err(|e| {
                if e == PlaybackError::Region {
                    Problem::Region
                } else {
                    Problem::Denied
                }
            })?;
        }
        self.current = page.next.map(|cursor| Request {
            generation: self.generation,
            cursor: Some(cursor),
        });
        Ok(page.items)
    }
}

/// No approved native renderer on either target. Never fall back to a preview.
pub struct UnsupportedTransport;
impl Transport for UnsupportedTransport {
    fn capabilities(&self) -> Capabilities {
        Source::AppleMusic.initial()
    }
    fn start(&mut self, _: Start) -> Result<(), PlaybackError> {
        Err(PlaybackError::Unsupported)
    }
    fn control(&mut self, _: Session, _: Operation) -> Result<(), PlaybackError> {
        Err(PlaybackError::Unsupported)
    }
    fn stop(&mut self, _: Session) -> Result<(), PlaybackError> {
        Ok(())
    }
}

pub mod search;
#[cfg(test)]
mod tests;
pub mod writes;
