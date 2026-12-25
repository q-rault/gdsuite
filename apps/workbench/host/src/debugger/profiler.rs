//! The profiler of the running game: the time of each frame, the functions
//! that take it, and Godot's own counters, which come once a second.

use super::Debugger;
use super::variant::Value;
use std::collections::{HashMap, VecDeque};

/// The frames kept: ten seconds at 60 frames per second.
pub(super) const KEPT: usize = 600;
/// The functions Godot sends for each frame, the slowest ones.
const FUNCTIONS: i64 = 64;

/// The times of a frame, in the order Godot sends them.
pub(super) const TIMES: [&str; 5] = ["Image", "Traitement", "Physique", "Pas de physique", "Scripts"];

struct Function {
    id: i64,
    calls: i64,
    /// In seconds, as every time here.
    own: f64,
    total: f64,
}

pub(super) struct Frame {
    pub number: i64,
    pub times: [f64; 5],
    /// The work of the servers, such as `physics_3d`.
    servers: Vec<(String, f64)>,
    functions: Vec<Function>,
}

impl Frame {
    /// From `servers:profile_frame`, a flat list.
    fn read(data: &[Value]) -> Option<Self> {
        let mut data = data.iter();
        let mut next = || data.next();
        let number = next()?.int()?;
        let mut times = [0.; 5];
        for time in &mut times {
            *time = next()?.number()?;
        }
        let mut servers = Vec::new();
        for _ in 0..next()?.int()? {
            let server = next()?.text()?.to_owned();
            for _ in 0..next()?.int()? / 2 {
                let name = format!("{server} · {}", next()?.text()?);
                servers.push((name, next()?.number()?));
            }
        }
        let mut functions = Vec::new();
        for _ in 0..next()?.int()? / 5 {
            let (id, calls) = (next()?.int()?, next()?.int()?);
            let (own, total) = (next()?.number()?, next()?.number()?);
            next()?;
            functions.push(Function { id, calls, own, total });
        }
        Some(Self { number, times, servers, functions })
    }
}

/// A line of the table, by frame.
#[derive(Debug, PartialEq)]
pub(super) struct Line {
    pub name: String,
    /// The script and its line, from 1.
    pub place: Option<(String, usize)>,
    /// Nothing for the work of a server.
    pub calls: Option<f64>,
    pub own: f64,
    pub total: f64,
}

#[derive(Default)]
pub(super) struct Profiler {
    pub on: bool,
    pub frames: VecDeque<Frame>,
    /// A frame picked in the graph. Without one, the table gives the average.
    pub picked: Option<i64>,
    names: HashMap<i64, String>,
    /// `Performance.Monitor`, by its number.
    monitors: Vec<f64>,
    pub scroll: gpui::UniformListScrollHandle,
    /// Where the graph is, to find the clicked frame.
    pub graph: gpui::Bounds<gpui::Pixels>,
}

impl Profiler {
    /// A new game: nothing of the last one stays, except its frames to read.
    pub fn stop(&mut self) {
        self.on = false;
        self.monitors.clear();
    }

    pub fn receive(&mut self, name: &str, data: &[Value]) {
        match name {
            "servers:function_signature" => {
                if let [Value::Text(_, signature), Value::Int(id)] = data {
                    self.names.insert(*id, signature.clone());
                }
            }
            // The frames sent before Godot heard the stop would move the graph.
            "servers:profile_frame" if self.on => {
                if let Some(frame) = Frame::read(data) {
                    if self.frames.len() == KEPT {
                        self.frames.pop_front();
                    }
                    self.frames.push_back(frame);
                }
            }
            "performance:profile_frame" => self.monitors = data.iter().map(|value| value.number().unwrap_or_default()).collect(),
            _ => {}
        }
    }

    /// The frames the table is about: the picked one, or all of them.
    fn chosen(&self) -> impl Iterator<Item = &Frame> {
        let picked = self.picked.filter(|picked| self.frames.iter().any(|frame| frame.number == *picked));
        self.frames.iter().filter(move |frame| picked.is_none_or(|picked| picked == frame.number))
    }

    /// The times of `TIMES`, by frame.
    pub fn times(&self) -> Option<[f64; 5]> {
        let count = self.chosen().count();
        (count > 0).then(|| {
            let mut times = [0.; 5];
            for frame in self.chosen() {
                for (sum, time) in times.iter_mut().zip(frame.times) {
                    *sum += time / count as f64;
                }
            }
            times
        })
    }

    /// The functions, the slowest first, then the servers.
    pub fn lines(&self) -> Vec<Line> {
        let count = self.chosen().count().max(1) as f64;
        let (mut functions, mut servers) = (HashMap::<i64, [f64; 3]>::new(), HashMap::<&str, f64>::new());
        for frame in self.chosen() {
            for function in &frame.functions {
                let sums = functions.entry(function.id).or_default();
                for (sum, value) in sums.iter_mut().zip([function.calls as f64, function.own, function.total]) {
                    *sum += value / count;
                }
            }
            for (name, time) in &frame.servers {
                *servers.entry(name).or_default() += time / count;
            }
        }
        let slowest = |a: &Line, b: &Line| b.own.total_cmp(&a.own).then_with(|| a.name.cmp(&b.name));
        let mut lines: Vec<_> = functions
            .into_iter()
            .map(|(id, [calls, own, total])| {
                let (name, place) = self.names.get(&id).map(|name| signature(name)).unwrap_or_default();
                Line { name, place, calls: Some(calls), own, total }
            })
            .collect();
        lines.sort_by(slowest);
        let mut others: Vec<_> =
            servers.into_iter().map(|(name, time)| Line { name: name.into(), place: None, calls: None, own: time, total: time }).collect();
        others.sort_by(slowest);
        lines.append(&mut others);
        lines
    }

    /// Godot's counters, in words.
    pub fn counters(&self) -> Vec<(&'static str, String)> {
        // Their numbers in `Performance.Monitor`.
        let counter = |index: usize| self.monitors.get(index).copied();
        let whole = |value: f64| format!("{value:.0}");
        let size = |value: f64| format!("{:.1} Mio", value / f64::from(1 << 20));
        [
            ("Images par seconde", 0, whole as fn(f64) -> String),
            ("Mémoire", 4, size),
            ("Mémoire vidéo", 14, size),
            ("Objets", 7, whole),
            ("Nœuds", 9, whole),
            ("Nœuds orphelins", 10, whole),
            ("Appels de dessin", 13, whole),
        ]
        .into_iter()
        .filter_map(|(name, index, shown)| Some((name, shown(counter(index)?))))
        .collect()
    }
}

/// `res://player.gd::12::Player.tick` as a name, and the script with its line.
fn signature(signature: &str) -> (String, Option<(String, usize)>) {
    let mut parts = signature.splitn(3, "::");
    match (parts.next(), parts.next().and_then(|line| line.parse().ok()), parts.next()) {
        (Some(script), Some(line), Some(name)) if script.starts_with("res://") => (name.into(), Some((script.into(), line))),
        _ => (signature.into(), None),
    }
}

impl Debugger {
    pub(super) fn profile(&mut self, on: bool) {
        // Godot reads the second list as the options: how many functions, and the native calls.
        let options = vec![Value::Int(FUNCTIONS), Value::Bool(false)];
        let data = if on { vec![Value::Bool(true), options.into()] } else { vec![Value::Bool(false)] };
        if self.send("profiler:servers", data) {
            self.profiler.on = on;
            if on {
                self.profiler.frames.clear();
                self.profiler.names.clear();
                self.profiler.picked = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(number: i64, own: f64) -> Vec<Value> {
        let (int, float) = (Value::Int, Value::Float);
        vec![
            int(number), float(0.016), float(0.004), float(0.001), float(0.016), float(own),
            int(2), "physics_3d".into(), int(4), "integrate_forces".into(), float(0.0002), "step".into(), float(0.0001), "audio".into(), int(0),
            int(10), int(0), int(2), float(own), float(own), float(0.), int(1), int(1), float(0.0001), float(own), float(0.),
        ]
    }

    #[test]
    fn averages_the_frames_and_follows_the_picked_one() {
        let mut profiler = Profiler { on: true, ..Profiler::default() };
        profiler.receive("servers:function_signature", &["res://player.gd::12::Player.tick".into(), Value::Int(0)]);
        profiler.receive("servers:function_signature", &["Node::add_child".into(), Value::Int(1)]);
        for (number, own) in [(7, 0.001), (8, 0.003)] {
            profiler.receive("servers:profile_frame", &frame(number, own));
        }
        let lines = profiler.lines();
        assert_eq!(lines.iter().map(|line| line.name.as_str()).collect::<Vec<_>>(), ["Player.tick", "Node::add_child", "physics_3d · integrate_forces", "physics_3d · step"]);
        assert_eq!(lines[0].place, Some(("res://player.gd".into(), 12)));
        assert!((lines[0].own - 0.002).abs() < 1e-9 && lines[0].calls == Some(2.) && lines[2].calls.is_none());
        profiler.picked = Some(8);
        assert!((profiler.lines()[0].own - 0.003).abs() < 1e-9 && (profiler.times().unwrap()[4] - 0.003).abs() < 1e-9);
        // Cut short, or after the stop: left out.
        profiler.receive("servers:profile_frame", &frame(9, 1.)[..20]);
        profiler.on = false;
        profiler.receive("servers:profile_frame", &frame(9, 1.));
        assert_eq!(profiler.frames.len(), 2);
    }

    #[test]
    fn keeps_the_last_frames_and_names_the_counters() {
        let mut profiler = Profiler { on: true, ..Profiler::default() };
        for number in 0..KEPT as i64 + 5 {
            profiler.receive("servers:profile_frame", &frame(number, 0.001));
        }
        assert_eq!((profiler.frames.len(), profiler.frames[0].number), (KEPT, 5));
        assert!(profiler.counters().is_empty());
        let mut monitors = vec![Value::Int(0); 20];
        (monitors[0], monitors[4]) = (Value::Float(60.), Value::Int(3 << 20));
        profiler.receive("performance:profile_frame", &monitors);
        assert_eq!(profiler.counters()[..2], [("Images par seconde", "60".into()), ("Mémoire", "3.0 Mio".into())]);
    }
}
