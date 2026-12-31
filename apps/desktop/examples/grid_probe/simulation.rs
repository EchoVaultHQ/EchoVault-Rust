// The feasibility window uses only synthetic provider confirmations.
use super::{album, source_name};
use echovault_core::{Command, Phase, Player, Port};
use echovault_domain::*;
use echovault_providers::{
    Event, Operation,
    fixtures::{FakeClock, FakeTransport},
};

pub struct Simulation {
    port: Port,
    view: echovault_core::PlaybackView,
    owner: Player<FakeClock, FakeTransport, FakeTransport>,
    occurrence: u64,
}

impl Default for Simulation {
    fn default() -> Self {
        let (port, owner) = Player::new(
            FakeClock::default(),
            FakeTransport::new(Source::Local),
            FakeTransport::new(Source::AppleMusic),
        );
        let mut bridge = Self {
            port,
            view: owner.view(),
            owner,
            occurrence: 0,
        };
        bridge.send(Command::Account(Account::Ready {
            id: AccountId(1),
            storefront: "jp".into(),
        }));
        bridge
    }
}

impl Simulation {
    fn send(&mut self, cmd: Command) {
        // One synchronous turn per input is safe only for these in-memory doubles.
        self.port
            .try_send(cmd)
            .expect("fixture inbox must drain between inputs");
        self.owner.drain();
    }

    pub fn play(&mut self, id: usize) {
        self.occurrence += 1;
        let source = match album(id).1 {
            Source::Local => SourceId::Local { content: id as u64 },
            Source::YouTube => SourceId::YouTube {
                video: format!("{id:011}"),
            },
            Source::AppleMusic => SourceId::Catalog {
                storefront: "jp".into(),
                song: id.to_string(),
            },
        };
        self.send(Command::Play(Entry {
            occurrence: QueueEntryId(self.occurrence),
            recording: RecordingId(id as u64),
            edition: TrackId(id as u64),
            source,
        }));
        self.confirm();
    }

    fn confirm(&mut self) {
        if let Some(s) = self.owner.snapshot().session {
            self.send(Command::Report(s, Event::Buffering));
            self.send(Command::Report(s, Event::Playing(Quality::default())));
        }
    }

    pub fn toggle(&mut self) {
        match self.owner.snapshot().phase {
            Phase::Playing => self.send(Command::Control(Operation::Pause)),
            Phase::Paused => {
                self.send(Command::Control(Operation::Resume));
                self.confirm();
            }
            _ => {}
        }
    }

    pub fn status(&self) -> String {
        let state = self.view.latest();
        match &state.entry {
            None => "Simulation idle".into(),
            Some(entry) => format!(
                "Simulation · {} · {} · {:?}",
                album(entry.edition.0 as usize).0,
                source_name(entry.source.provider()),
                state.phase
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_bar_reads_the_same_snapshot_after_source_changes() {
        let mut simulation = Simulation::default();
        for id in [0, 1, 0] {
            simulation.play(id);
            assert!(simulation.status().contains(source_name(album(id).1)));
            simulation.toggle();
            assert_eq!(simulation.owner.snapshot().phase, Phase::Paused);
            simulation.toggle();
            assert_eq!(simulation.owner.snapshot().phase, Phase::Playing);
            assert_eq!(
                simulation.owner.snapshot().capabilities.playback,
                Capability::Simulated
            );
        }
    }
}
