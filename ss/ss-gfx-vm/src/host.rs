use std::fmt::Write;

/// Typed value exchanged with the engine (calls into the movie and external functions).
#[derive(Debug, Clone, PartialEq)]
pub enum Arg {
    Undefined,
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
}

impl Arg {
    pub fn str(s: &str) -> Arg {
        Arg::Str(s.into())
    }
}

/// Calls from the movie to the engine. Every method has a no-op default.
pub trait Host {
    /// Called at the start of every [`crate::Vm::tick`] with the tick number (1 for the first).
    fn begin_frame(&mut self, _n: u32) {}
    /// `FSCommand:<command>` with its argument (`getURL("FSCommand:cmd", arg)` or `fscommand(cmd, arg)`),
    /// except `PlaySound` which goes to [`Host::play_sound`].
    fn fs_command(&mut self, _command: &str, _args: &str) {}
    /// `FSCommand:PlaySound` with an FMOD event path.
    fn play_sound(&mut self, _event: &str) {}
    fn get_url(&mut self, _url: &str, _target: &str) {}
    fn trace(&mut self, _msg: &str) {}
    /// A call to a global function the movie does not define and the VM does not provide.
    fn call_external(&mut self, _name: &str, _args: &[Arg]) -> Option<Arg> {
        None
    }
    /// Size in pixels of `text` set in font character `font_id` at `size_px` (`TextField.textWidth` / `textHeight`).
    fn text_metrics(&self, _font_id: u16, _size_px: f64, _text: &str) -> Option<(f64, f64)> {
        None
    }
}

/// Text measuring callback of [`Recorder`]: `(font_id, size_px, text)` to `(width, height)`.
#[derive(Clone, Default)]
pub struct Metrics(pub Option<std::rc::Rc<dyn Fn(u16, f64, &str) -> (f64, f64)>>);

impl std::fmt::Debug for Metrics {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_some() { "Metrics(set)" } else { "Metrics(none)" })
    }
}

/// One host call, in the order made.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    FsCommand(String, String),
    PlaySound(String),
    GetUrl(String, String),
    Trace(String),
    External(String, Vec<Arg>),
}

impl Event {
    pub fn line(&self) -> String {
        match self {
            Event::FsCommand(c, a) => format!("fscommand {c} {a:?}"),
            Event::PlaySound(e) => format!("playsound {e}"),
            Event::GetUrl(u, t) => format!("geturl {u:?} {t:?}"),
            Event::Trace(m) => format!("trace {m:?}"),
            Event::External(n, a) => {
                let mut s = format!("external {n}(");
                for (i, x) in a.iter().enumerate() {
                    if i > 0 {
                        s.push_str(", ");
                    }
                    let _ = write!(s, "{x:?}");
                }
                s + ")"
            }
        }
    }
}

/// Host that records every call, with the frame number of the VM at the time.
#[derive(Debug, Default)]
pub struct Recorder {
    pub frame: u32,
    pub events: Vec<(u32, Event)>,
    pub metrics: Metrics,
}

impl Host for Recorder {
    fn text_metrics(&self, font_id: u16, size_px: f64, text: &str) -> Option<(f64, f64)> {
        self.metrics.0.as_ref().map(|f| f(font_id, size_px, text))
    }
    fn begin_frame(&mut self, n: u32) {
        self.frame = n;
    }
    fn fs_command(&mut self, c: &str, a: &str) {
        self.events.push((self.frame, Event::FsCommand(c.into(), a.into())));
    }
    fn play_sound(&mut self, e: &str) {
        self.events.push((self.frame, Event::PlaySound(e.into())));
    }
    fn get_url(&mut self, u: &str, t: &str) {
        self.events.push((self.frame, Event::GetUrl(u.into(), t.into())));
    }
    fn trace(&mut self, m: &str) {
        self.events.push((self.frame, Event::Trace(m.into())));
    }
    fn call_external(&mut self, n: &str, a: &[Arg]) -> Option<Arg> {
        self.events.push((self.frame, Event::External(n.into(), a.to_vec())));
        None
    }
}
