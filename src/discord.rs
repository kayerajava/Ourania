//! Shows on the user's Discord profile what Ourania is doing. The Discord app
//! on the same computer takes this over a pipe, nothing goes to the web here.

use std::io::{self, Read, Write};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use serde_json::{Value, json};

/// Ourania in Discord's developer portal, which has the name and the logo.
const APP: &str = "1586305563955040358";

const HELLO: u32 = 0;
const FRAME: u32 = 1;
const CLOSE: u32 = 2;
const PING: u32 = 3;
const PONG: u32 = 4;

#[derive(Clone, Debug, PartialEq)]
pub struct Activity {
    pub about: String,
    pub folder: Option<String>,
    /// Seconds since 1970.
    pub since: Option<u64>,
}

trait Pipe: Read + Write {}
impl<T: Read + Write> Pipe for T {}

/// Starts the part that talks to Discord. It shows the last activity that it
/// was sent, and nothing after `None`.
pub fn start() -> Sender<Option<Activity>> {
    let (to, from) = channel();
    std::thread::spawn(move || run(from));
    to
}

fn run(from: Receiver<Option<Activity>>) {
    let (mut pipe, mut want) = (None, None);
    loop {
        // Discord may start later than Ourania, or start again.
        let next = match (&want, &pipe) {
            (None, _) => from.recv().map_err(|_| RecvTimeoutError::Disconnected),
            (_, None) => from.recv_timeout(Duration::from_secs(15)),
            _ => from.recv_timeout(Duration::from_secs(60)),
        };
        match next {
            Ok(new) => want = from.try_iter().last().unwrap_or(new),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if pipe.is_none() && want.is_some() {
            pipe = connect();
        }
        if let Some(open) = &mut pipe
            && (show(open, want.as_ref()).is_err() || want.is_none())
        {
            pipe = None;
        }
        // Discord takes five changes in twenty seconds.
        std::thread::sleep(Duration::from_secs(4));
    }
}

#[cfg(windows)]
fn pipes() -> impl Iterator<Item = Box<dyn Pipe>> {
    let open = |i| std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{i}"));
    (0..10).filter_map(move |i| Some(Box::new(open(i).ok()?) as Box<dyn Pipe>))
}

#[cfg(unix)]
fn pipes() -> impl Iterator<Item = Box<dyn Pipe>> {
    let dir = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"].iter().find_map(std::env::var_os).unwrap_or("/tmp".into());
    let dir = std::path::PathBuf::from(dir);
    let dirs = ["", "app/com.discordapp.Discord", "snap.discord"].map(|sub| dir.join(sub));
    let names = dirs.into_iter().flat_map(|dir| (0..10).map(move |i| dir.join(format!("discord-ipc-{i}"))));
    names.filter_map(|name| Some(Box::new(std::os::unix::net::UnixStream::connect(name).ok()?) as Box<dyn Pipe>))
}

fn connect() -> Option<Box<dyn Pipe>> {
    pipes().find_map(|mut pipe| {
        ask(&mut pipe, HELLO, &json!({ "v": 1, "client_id": APP })).ok()?;
        Some(pipe)
    })
}

fn write(pipe: &mut dyn Pipe, kind: u32, body: &[u8]) -> io::Result<()> {
    let mut out = [kind.to_le_bytes(), (body.len() as u32).to_le_bytes()].concat();
    out.extend(body);
    pipe.write_all(&out)?;
    pipe.flush()
}

/// Sends one message and waits for the answer to it.
fn ask(pipe: &mut dyn Pipe, kind: u32, message: &Value) -> io::Result<Value> {
    write(pipe, kind, message.to_string().as_bytes())?;
    loop {
        let mut head = [0; 8];
        pipe.read_exact(&mut head)?;
        let part = |i: usize| u32::from_le_bytes(head[i..i + 4].try_into().unwrap());
        if part(4) > 1 << 20 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut body = vec![0; part(4) as usize];
        pipe.read_exact(&mut body)?;
        match part(0) {
            PING => write(pipe, PONG, &body)?,
            CLOSE => return Err(io::ErrorKind::ConnectionAborted.into()),
            _ => return Ok(serde_json::from_slice(&body)?),
        }
    }
}

fn message(activity: Option<&Activity>) -> Value {
    // Discord refuses a text with fewer than 2 or more than 128 characters.
    let fit = |text: &str| format!("{:<2}", text.chars().take(128).collect::<String>());
    let activity = activity.map(|a| {
        let mut out = json!({ "details": fit(&a.about) });
        if let Some(folder) = &a.folder {
            out["state"] = fit(folder).into();
        }
        if let Some(since) = a.since {
            out["timestamps"] = json!({ "start": since });
        }
        out
    });
    json!({ "cmd": "SET_ACTIVITY", "args": { "pid": std::process::id(), "activity": activity }, "nonce": "ourania" })
}

fn show(pipe: &mut dyn Pipe, activity: Option<&Activity>) -> io::Result<()> {
    ask(pipe, FRAME, &message(activity)).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        input: io::Cursor<Vec<u8>>,
        output: Vec<u8>,
    }
    impl Read for Fake {
        fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
            self.input.read(to)
        }
    }
    impl Write for Fake {
        fn write(&mut self, from: &[u8]) -> io::Result<usize> {
            self.output.write(from)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    fn frame(kind: u32, body: &str) -> Vec<u8> {
        [&kind.to_le_bytes()[..], &(body.len() as u32).to_le_bytes(), body.as_bytes()].concat()
    }

    #[test]
    fn a_ping_is_answered_and_a_close_ends_it() {
        let input = [frame(PING, "7"), frame(FRAME, r#"{"evt":null}"#), frame(CLOSE, "{}")].concat();
        let mut pipe = Fake { input: io::Cursor::new(input), output: Vec::new() };
        show(&mut pipe, None).unwrap();
        assert!(pipe.output.ends_with(&frame(PONG, "7")));
        assert!(show(&mut pipe, None).is_err());
        assert!(show(&mut pipe, None).is_err());
    }

    #[test]
    fn only_what_the_user_wants_is_sent() {
        let all = Activity { about: "ş".repeat(200), folder: Some("a".into()), since: Some(5) };
        let sent = &message(Some(&all))["args"]["activity"];
        assert_eq!((sent["details"].as_str().unwrap().chars().count(), sent["state"].as_str(), sent["timestamps"]["start"].as_u64()), (128, Some("a "), Some(5)));
        let little = message(Some(&Activity { about: "Editing".into(), folder: None, since: None }));
        assert_eq!(little["args"]["activity"], json!({ "details": "Editing" }));
        assert!(message(None)["args"]["activity"].is_null());
    }

    /// Needs the Discord app. It only says hello, the profile stays as it is.
    #[test]
    #[ignore]
    fn discord_knows_ourania() {
        assert!(connect().is_some());
    }
}
