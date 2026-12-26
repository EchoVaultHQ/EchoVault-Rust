#![forbid(unsafe_code)]

//! Single-child protocol state. Discard the entire instance when the child exits.
pub mod process;

use serde_json::{Value, json};
use std::{collections::BTreeMap, time::Duration};

pub const VERSION: u64 = 1;
pub const MAX_LINE: usize = 1024 * 1024;
const MAX_PENDING: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    MissingBinary,
    Integrity,
    Io,
    Malformed,
    Incompatible,
    NotReady,
    Busy,
    UnexpectedReply,
    Timeout,
    Closed,
    Rejected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Starting,
    Hello,
    Probing,
    Ready { phase4: bool },
    Closed,
}

pub enum Command<'a> {
    Load(&'a str),
    SetNext(Option<&'a str>),
    SetOutput(&'a echovault_domain::Output),
    SetVolume(u16),
    Equalizer([i8; 10]),
    ReplayGain(bool),
    Play,
    Pause,
    Seek(Duration),
    Stop,
    ListDevices,
    Ping,
    Analyze { path: &'a str, points: u32 },
    Scan(&'a [&'a str]),
}

#[derive(Debug, PartialEq)]
pub struct Request {
    pub id: u64,
    pub line: String,
}

#[derive(Debug, PartialEq)]
pub enum Route {
    Send(Request),
    Connected { phase4: bool },
    Reply { id: u64, data: Value },
    Rejected { id: u64, code: String },
    Notification(Value),
    Ignored,
}

struct Pending {
    expected: &'static str,
    deadline: Duration,
}

pub struct Protocol {
    state: State,
    next: u64,
    pending: BTreeMap<u64, Pending>,
    startup_deadline: Duration,
}

impl Protocol {
    pub fn new(now: Duration) -> Self {
        Self {
            state: State::Starting,
            next: 1,
            pending: BTreeMap::new(),
            startup_deadline: now.saturating_add(Duration::from_secs(5)),
        }
    }

    pub fn state(&self) -> State {
        self.state
    }

    pub fn close(&mut self) {
        self.pending.clear();
        self.state = State::Closed;
    }

    // Retire a timed-out connection. A late id-less pong or devices reply
    // cannot safely be assigned to a subsequent request on the same pipe.
    pub fn check_deadlines(&mut self, now: Duration) -> Result<(), Error> {
        if self.state == State::Closed {
            return Err(Error::Closed);
        }
        if (matches!(self.state, State::Starting | State::Hello) && now >= self.startup_deadline)
            || self.pending.values().any(|p| now >= p.deadline)
        {
            self.close();
            return Err(Error::Timeout);
        }
        Ok(())
    }

    fn send(
        &mut self,
        mut body: Value,
        expected: &'static str,
        now: Duration,
    ) -> Result<Request, Error> {
        if self.pending.len() >= MAX_PENDING {
            return Err(Error::Busy);
        }
        let id = self.next;
        body["id"] = json!(id);
        let mut line = body.to_string();
        if line.len() > MAX_LINE {
            return Err(Error::Malformed);
        }
        line.push('\n');
        self.next += 1;
        let seconds = if matches!(expected, "analysis" | "scan_done") {
            120
        } else {
            10
        };
        self.pending.insert(
            id,
            Pending {
                expected,
                deadline: now.saturating_add(Duration::from_secs(seconds)),
            },
        );
        Ok(Request { id, line })
    }

    pub fn request(&mut self, command: Command<'_>, now: Duration) -> Result<Request, Error> {
        self.check_deadlines(now)?;
        let State::Ready { phase4 } = self.state else {
            return Err(Error::NotReady);
        };
        let body = match command {
            Command::Load(path) => json!({"cmd":"load","path":path}),
            Command::SetNext(path) => json!({"cmd":"set_next","path":path}),
            Command::SetVolume(level) => {
                json!({"cmd":"set_volume","volume":f64::from(level.min(10000))/10000.0})
            }
            Command::Equalizer(gains) => json!({"cmd":"set_eq","gains_db":gains}),
            Command::ReplayGain(enabled) => {
                json!({"cmd":"set_replaygain","mode":if enabled {"track"}else{"off"},"preamp_db":0})
            }
            Command::SetOutput(settings) => {
                let mut request = json!({"cmd":"set_output","device":settings.native_device,
                    "mode":if settings.exclusive {"exclusive"}else{"shared"},"bit_perfect":settings.bit_perfect});
                if settings.dop {
                    if !phase4 {
                        return Err(Error::Rejected);
                    }
                    request["dop"] = json!(true);
                }
                request
            }
            Command::Play => json!({"cmd":"play"}),
            Command::Pause => json!({"cmd":"pause"}),
            Command::Seek(offset) => {
                json!({"cmd":"seek","position_ms":u64::try_from(offset.as_millis()).map_err(|_|Error::Malformed)?})
            }
            Command::Stop => json!({"cmd":"stop"}),
            Command::ListDevices => {
                return self.send(json!({"cmd":"list_devices"}), "devices", now);
            }
            Command::Ping => return self.send(json!({"cmd":"ping"}), "pong", now),
            Command::Analyze { path, points } if phase4 => {
                return self.send(
                    json!({"cmd":"analyze","path":path,"points":points}),
                    "analysis",
                    now,
                );
            }
            Command::Analyze { .. } => return Err(Error::Rejected),
            Command::Scan(paths) => {
                return self.send(json!({"cmd":"scan","paths":paths}), "scan_done", now);
            }
        };
        self.send(body, "ack", now)
    }

    pub fn receive(&mut self, line: &[u8], now: Duration) -> Result<Route, Error> {
        self.check_deadlines(now)?;
        let result = self.route(line, now);
        if result.is_err() {
            self.close();
        }
        result
    }

    fn route(&mut self, line: &[u8], now: Duration) -> Result<Route, Error> {
        if line.len() > MAX_LINE {
            return Err(Error::Malformed);
        }
        let data: Value = serde_json::from_slice(line).map_err(|_| Error::Malformed)?;
        let event = data["event"].as_str().ok_or(Error::Malformed)?;
        if event == "ready" {
            if self.state != State::Starting {
                return Err(Error::UnexpectedReply);
            }
            if data["protocol_version"].as_u64() != Some(VERSION) {
                return Err(Error::Incompatible);
            }
            self.state = State::Hello;
            return self
                .send(
                    json!({"cmd":"hello","protocol_version":VERSION}),
                    "ack",
                    now,
                )
                .map(Route::Send);
        }
        if !matches!(
            event,
            "ack" | "error" | "devices" | "pong" | "analysis" | "scanned" | "scan_done"
        ) {
            return Ok(Route::Notification(data));
        }
        let id = match data.get("id") {
            Some(value) if !value.is_null() => value.as_u64().ok_or(Error::Malformed)?,
            _ if matches!(event, "devices" | "pong") => {
                let Some((&id, _)) = self.pending.iter().find(|(_, p)| p.expected == event) else {
                    return Ok(Route::Notification(data));
                };
                id
            }
            _ if event == "error" => return Ok(Route::Notification(data)),
            _ => return Err(Error::Malformed),
        };
        let Some(p) = self.pending.get_mut(&id) else {
            return Ok(Route::Ignored);
        };
        if event == "scanned" && p.expected == "scan_done" {
            p.deadline = now.saturating_add(Duration::from_secs(120));
            return Ok(Route::Notification(data));
        }
        if event != "error" && event != p.expected {
            return Err(Error::UnexpectedReply);
        }
        self.pending.remove(&id);
        match self.state {
            State::Hello => {
                if event == "error" {
                    return Err(Error::Rejected);
                }
                self.state = State::Probing;
                self.send(json!({"cmd":"set_spectrum","bands":0}), "ack", now)
                    .map(Route::Send)
            }
            State::Probing => {
                let phase4 = event == "ack";
                self.state = State::Ready { phase4 };
                Ok(Route::Connected { phase4 })
            }
            _ if event == "error" => Ok(Route::Rejected {
                id,
                code: data["code"].as_str().unwrap_or("unknown").to_owned(),
            }),
            _ => Ok(Route::Reply { id, data }),
        }
    }
}

pub mod enhancement;
#[cfg(test)]
mod tests;
pub mod transport;
