use super::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::Path,
};

const LIMIT: u64 = 64 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    version: u8,
    queue: Queue,
    volume: u16,
    offset: Duration,
    resume: bool,
    scrobbled: bool,
    generation: u64,
}

impl Saved {
    fn validate(&self) -> io::Result<()> {
        let ids: HashSet<_> = self
            .queue
            .items
            .iter()
            .map(|item| item.occurrence)
            .collect();
        let valid_order = self.queue.original.as_ref().is_none_or(|order| {
            order.len() == ids.len() && order.iter().copied().collect::<HashSet<_>>() == ids
        });
        if self.version != 1
            || self.volume > 10000
            || self.generation > u64::MAX / 2
            || self.offset > Duration::from_secs(7 * 24 * 3600)
            || !valid_order
            || ids.len() != self.queue.items.len()
            || ((self.resume || self.queue.cursor.is_some()) && self.queue.selected().is_none())
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(())
    }
}

impl<C: Clock, L: Transport, A: Transport> Player<C, L, A> {
    /// Reserve at most one submission per occurrence after opt-in and session checks.
    pub fn claim_listen(
        &mut self,
        session: Session,
        enabled: bool,
        authorized: bool,
        artist: &str,
        title: &str,
        duration: std::time::Duration,
    ) -> bool {
        enabled
            && authorized
            && !artist.trim().is_empty()
            && !title.trim().is_empty()
            && duration.as_secs_f64() > 30.0
            && self.state.position.elapsed
                >= (duration / 2).min(std::time::Duration::from_secs(240))
            && self.claim_scrobble(session)
    }
    /// The reporting service calls this only after the listening threshold.
    pub fn claim_scrobble(&mut self, session: Session) -> bool {
        if self.state.session != Some(session)
            || self.state.phase != Phase::Playing
            || self.scrobbled
        {
            return false;
        }
        self.scrobbled = true;
        true
    }

    /// Only durable IDs and confirmed position cross the restart boundary.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let saved = Saved {
            version: 1,
            queue: (*self.state.queue).clone(),
            volume: self.state.volume,
            offset: self.state.position.elapsed,
            resume: self.state.entry.is_some() && self.state.queue.selected().is_some(),
            scrobbled: self.scrobbled,
            generation: self.generation,
        };
        saved.validate()?;
        let bytes = serde_json::to_vec(&saved)?;
        if bytes.len() as u64 > LIMIT {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut temp = path.as_os_str().to_owned();
        temp.push(format!(".{}.tmp", std::process::id()));
        let mut out = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        let result = (|| {
            out.write_all(&bytes)?;
            out.sync_all()?;
            drop(out);
            fs::rename(&temp, path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        result
    }

    pub fn restore(&mut self, path: &Path) -> io::Result<()> {
        if self.state.revision != 0 || self.output.is_some() {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        let mut bytes = Vec::new();
        File::open(path)?.take(LIMIT + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > LIMIT {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let saved: Saved = serde_json::from_slice(&bytes)?;
        saved.validate()?;
        self.generation = saved.generation;
        self.state.queue = Arc::new(saved.queue);
        self.state.volume = saved.volume;
        self.scrobbled = saved.scrobbled;
        self.account = Account::SignedOut;
        self.search.cancel();
        if saved.resume {
            self.state.entry = self.state.queue.selected().cloned();
            self.state.phase = Phase::Paused;
            self.paused = true;
            self.anchor(saved.offset);
        }
        self.state.revision += 1;
        self.publish();
        Ok(())
    }
}
