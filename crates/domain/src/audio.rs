use crate::*;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Output {
    pub native_device: Option<String>,
    pub exclusive: bool,
    pub bit_perfect: bool,
    pub dop: bool,
    pub eq_db: [i8; 10],
    pub replay_gain: bool,
}

impl Output {
    pub fn validate(&self, source: Source, caps: Capabilities) -> Result<(), PlaybackError> {
        let eq = self.eq_db != [0; 10];
        if source != Source::Local
            || self.eq_db.iter().any(|v| !(-12..=12).contains(v))
            || ((self.bit_perfect || self.dop) && (!self.exclusive || eq || self.replay_gain))
            || self.native_device.as_ref().is_some_and(|id| id.is_empty())
        {
            return Err(PlaybackError::Unsupported);
        }
        for (needed, support) in [
            (self.native_device.is_some(), caps.device_selection),
            (self.exclusive, caps.exclusive),
            (self.bit_perfect, caps.bit_perfect),
            (self.dop, caps.dop),
            (eq, caps.equalizer),
            (self.replay_gain, caps.normalization),
        ] {
            if needed && support != Capability::Verified {
                return Err(PlaybackError::Unsupported);
            }
        }
        Ok(())
    }
}

impl Quality {
    /// A positive label requires independent device evidence as well as the renderer.
    pub fn bit_perfect(self) -> Option<bool> {
        let rates = [self.decoded_hz, self.output_hz, self.device_hz];
        if self.processing_active == Some(true)
            || self.converting == Some(true)
            || self.engine_bit_perfect == Some(false)
            || self.exclusive == Some(false)
            || rates
                .iter()
                .flatten()
                .any(|hz| rates.iter().flatten().any(|other| hz != other))
            || self
                .decoded_bits
                .zip(self.output_bits)
                .is_some_and(|(input, output)| input > output)
        {
            return Some(false);
        }
        if self.engine_bit_perfect?
            && self.exclusive?
            && !self.processing_active?
            && !self.converting?
            && self.decoded_hz? > 0
            && self.output_hz? > 0
            && self.device_hz? > 0
            && self.decoded_bits? > 0
            && self.output_bits? > 0
        {
            Some(true)
        } else {
            None
        }
    }
}

pub struct Candidate {
    pub edition: TrackId,
    pub source: SourceId,
    /// Result of provider eligibility checks, including device and format support.
    pub eligibility: Result<(), PlaybackError>,
}

pub fn resolve(
    edition: TrackId,
    pin: Option<&SourceId>,
    account: &Account,
    candidates: &[Candidate],
) -> Result<SourceId, PlaybackError> {
    let mut eligible = candidates.iter().filter(|c| c.edition == edition);
    if let Some(pin) = pin {
        let exact = eligible
            .find(|c| &c.source == pin)
            .ok_or(PlaybackError::Unavailable)?;
        exact.source.check_scope(account)?;
        exact.eligibility?;
        return Ok(exact.source.clone());
    }
    eligible
        .filter(|c| c.eligibility.is_ok() && c.source.check_scope(account).is_ok())
        .min_by_key(|c| c.source.provider() != Source::Local)
        .map(|c| c.source.clone())
        .ok_or(PlaybackError::Unavailable)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn output_info_cannot_invent_source_or_sink_evidence() {
        let mut q = Quality {
            output_hz: Some(48000),
            engine_bit_perfect: Some(true),
            ..Default::default()
        };
        assert_eq!(q.bit_perfect(), None);
        q.decoded_hz = Some(96000);
        assert_eq!(q.bit_perfect(), Some(false));
        q.output_hz = Some(96000);
        q.decoded_bits = Some(24);
        q.output_bits = Some(32);
        q.processing_active = Some(false);
        q.converting = Some(false);
        q.exclusive = Some(true);
        assert_eq!(q.bit_perfect(), None);
        q.device_hz = Some(96000);
        assert_eq!(q.bit_perfect(), Some(true));
        q.processing_active = Some(true);
        assert_eq!(q.bit_perfect(), Some(false));
    }

    #[test]
    fn pins_and_editions_never_silently_fall_back() {
        let local = SourceId::Local { content: 1 };
        let apple = SourceId::Catalog {
            storefront: "jp".into(),
            song: "x".into(),
        };
        let candidates = [
            Candidate {
                edition: TrackId(1),
                source: apple.clone(),
                eligibility: Ok(()),
            },
            Candidate {
                edition: TrackId(1),
                source: local.clone(),
                eligibility: Ok(()),
            },
        ];
        let account = Account::Ready {
            id: AccountId(1),
            storefront: "jp".into(),
        };
        assert_eq!(resolve(TrackId(1), None, &account, &candidates), Ok(local));
        assert_eq!(
            resolve(TrackId(1), Some(&apple), &Account::Expired, &candidates),
            Err(PlaybackError::Expired)
        );
        assert_eq!(
            resolve(TrackId(2), None, &account, &candidates),
            Err(PlaybackError::Unavailable)
        );
        assert_eq!(
            resolve(TrackId(1), Some(&apple), &account, &candidates),
            Ok(apple)
        );
    }

    #[test]
    fn processing_and_provider_guards() {
        let caps = Capabilities {
            exclusive: Capability::Verified,
            bit_perfect: Capability::Verified,
            equalizer: Capability::Verified,
            ..Default::default()
        };
        let mut out = Output {
            exclusive: true,
            bit_perfect: true,
            ..Default::default()
        };
        assert!(out.validate(Source::Local, caps).is_ok());
        assert!(out.validate(Source::AppleMusic, caps).is_err());
        out.eq_db[0] = 1;
        assert!(out.validate(Source::Local, caps).is_err());
        out.bit_perfect = false;
        out.eq_db[0] = 0;
        out.dop = true;
        assert!(out.validate(Source::Local, caps).is_err());
    }
}
