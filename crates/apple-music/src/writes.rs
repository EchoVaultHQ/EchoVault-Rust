//! A remote edit requires an explicit request. Unknown outcomes block duplicate submissions.
use super::*;
#[derive(Default)]
pub struct Writes {
    pending: Option<(Account, String, SourceId)>,
}
impl Writes {
    pub fn begin(
        &mut self,
        account: &Account,
        playlist: &str,
        item: SourceId,
        allowed: bool,
    ) -> Result<(), Problem> {
        if !allowed || playlist.is_empty() || item.provider() != Source::AppleMusic {
            return Err(Problem::Denied);
        }
        item.check_scope(account).map_err(|_| Problem::Denied)?;
        if self.pending.is_some() {
            return Err(Problem::Stale);
        }
        self.pending = Some((account.clone(), playlist.into(), item));
        Ok(())
    }
    pub fn reconcile(
        &mut self,
        account: &Account,
        playlist: &str,
        observed: Result<&[SourceId], Problem>,
    ) -> Result<bool, Problem> {
        let (owner, list, item) = self.pending.as_ref().ok_or(Problem::Stale)?;
        if owner != account || list != playlist {
            return Err(Problem::Denied);
        }
        let present = observed?.contains(item);
        self.pending = None;
        Ok(present)
    }
    pub fn logout(&mut self) {
        self.pending = None;
    }
}
#[test]
fn no_blind_retry() {
    let a = Account::Ready {
        id: AccountId(3),
        storefront: "jp".into(),
    };
    let s = SourceId::Catalog {
        storefront: "jp".into(),
        song: "fixture".into(),
    };
    let mut w = Writes::default();
    assert_eq!(w.begin(&a, "list", s.clone(), false), Err(Problem::Denied));
    w.begin(&a, "list", s.clone(), true).unwrap();
    assert_eq!(
        w.reconcile(&a, "list", Err(Problem::Offline)),
        Err(Problem::Offline)
    );
    assert_eq!(w.begin(&a, "list", s.clone(), true), Err(Problem::Stale));
    assert_eq!(
        w.reconcile(&Account::SignedOut, "list", Ok(&[])),
        Err(Problem::Denied)
    );
    assert_eq!(w.reconcile(&a, "list", Ok(&[s])), Ok(true));
}
