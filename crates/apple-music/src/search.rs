use super::*;
use std::collections::HashMap;

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key(AccountId, String, String);
#[derive(Default)]
pub struct Search {
    catalog: Catalog,
    key: Option<Key>,
    cache: HashMap<Key, Vec<SourceId>>,
    pub offline: bool,
}

impl Search {
    pub fn authorize(&mut self) -> AuthAttempt {
        self.cache.clear();
        self.key = None;
        self.offline = false;
        self.catalog.authorize()
    }
    pub fn complete(
        &mut self,
        attempt: AuthAttempt,
        account: AccountId,
        market: String,
    ) -> Result<(), Problem> {
        self.catalog.complete(attempt, Ok((account, market)))
    }
    pub fn begin(&mut self, query: &str, now: Duration) -> Result<Request, Problem> {
        self.cancel();
        let Account::Ready { id, storefront } = self.catalog.account() else {
            return Err(Problem::SignedOut);
        };
        self.key = Some(Key(*id, storefront.clone(), query.trim().to_lowercase()));
        self.catalog.begin(now)
    }
    pub fn next(&self, now: Duration) -> Result<Request, Problem> {
        self.catalog.next(now)
    }
    pub fn cancel(&mut self) {
        self.catalog.cancel();
        self.key = None;
    }
    pub fn logout(&mut self) {
        self.cancel();
        self.cache.clear();
        self.catalog.logout();
        self.offline = false;
    }
    pub fn results(&self) -> &[SourceId] {
        self.key
            .as_ref()
            .and_then(|k| self.cache.get(k))
            .map(Vec::as_slice)
            .unwrap_or_default()
    }
    pub fn receive(
        &mut self,
        request: Request,
        reply: Result<Results, Problem>,
    ) -> Result<(), Problem> {
        let items = match self.catalog.receive(request, reply) {
            Ok(items) => items,
            Err(e) => {
                if e == Problem::Offline {
                    self.offline = true;
                }
                if matches!(e, Problem::SignedOut | Problem::Expired | Problem::Denied) {
                    self.cache.clear();
                    self.key = None;
                }
                return Err(e);
            }
        };
        self.offline = false;
        let key = self.key.clone().ok_or(Problem::Stale)?;
        if self.cache.len() >= 32 && !self.cache.contains_key(&key) {
            self.cache.clear();
        }
        let rows = self.cache.entry(key).or_default();
        if request.cursor.is_none() {
            rows.clear();
        }
        for item in items {
            if rows.len() >= 1000 {
                break;
            }
            if !rows.contains(&item) {
                rows.push(item);
            }
        }
        Ok(())
    }
}

#[test]
fn pages_are_scoped_and_cancellable() {
    let mut s = Search::default();
    let now = Duration::ZERO;
    let login = s.authorize();
    s.complete(login, AccountId(1), "jp".into()).unwrap();
    let stale = s.begin("old", now).unwrap();
    let first = s.begin("rain", now).unwrap();
    assert_eq!(s.receive(stale, Err(Problem::Offline)), Err(Problem::Stale));
    assert!(!s.offline);
    let item = |n: u8| SourceId::Catalog {
        storefront: "jp".into(),
        song: n.to_string(),
    };
    s.receive(
        first,
        Ok(Results {
            items: vec![item(1)],
            next: Some(Cursor(2)),
        }),
    )
    .unwrap();
    s.receive(
        s.next(now).unwrap(),
        Ok(Results {
            items: vec![item(1), item(2)],
            next: None,
        }),
    )
    .unwrap();
    assert_eq!(s.results().len(), 2);
    let retry = s.begin("RAIN", now).unwrap();
    assert_eq!(
        s.receive(retry, Err(Problem::Offline)),
        Err(Problem::Offline)
    );
    assert!(s.offline);
    assert_eq!(s.results().len(), 2);
    s.logout();
    let login = s.authorize();
    s.complete(login, AccountId(2), "us".into()).unwrap();
    s.begin("rain", now).unwrap();
    assert!(s.results().is_empty());
}
