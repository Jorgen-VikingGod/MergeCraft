//! A benchmark probe, on only when `MERGECRAFT_BENCH` names a file. It appends lines to it:
//!
//! - `mark <step> <unix ms> cpu=<ticks>` at steps of the launch (`main`, `window`,
//!   `first-frame`), with the process's CPU time so far (Linux), so a runner can time a phase
//!   without catching the line at once.
//! - `ready <unix ms>` on the first frame that draws a repository's commits. A runner that noted
//!   when it started the app gets the launch time from it.
//! - With `MERGECRAFT_BENCH_SCROLL=<frames>`, the history is then scrolled by that many wheel
//!   events, one a frame, drawn without waiting for the display (vsync off), and the result is
//!   written between `mark scroll-start` and `mark scroll-end`:
//!   `scroll frames=… mean=… p50=… p95=… max=…` (ms of CPU per frame, as eframe measures it),
//!   `ui mean=… p95=…` (ms building the frame) and `interval mean=…` (ms between frames).
//!
//! The app stays open: the runner measures its memory and closes it.

use std::io::Write;
use std::path::PathBuf;
use std::sync::LazyLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Frames left alone once the history shows, before scrolling, for the rest to settle.
const SETTLE: usize = 60;
/// Wheel events in one direction before turning round.
const LEG: usize = 400;

static FILE: LazyLock<Option<PathBuf>> =
    LazyLock::new(|| std::env::var_os("MERGECRAFT_BENCH").map(PathBuf::from));

fn scroll_frames() -> usize {
    std::env::var("MERGECRAFT_BENCH_SCROLL")
        .ok()
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(0)
}

/// Whether the scroll benchmark runs, which draws without waiting for the display.
pub fn scrolling() -> bool {
    FILE.is_some() && scroll_frames() > 0
}

fn unix_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis())
}

fn append(line: &str) {
    let Some(file) = FILE.as_ref() else {
        return;
    };
    if let Ok(mut out) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
    {
        let _ = writeln!(out, "{line}");
    }
}

/// Notes that a step of the launch happened, when the probe is on.
pub fn mark(step: &str) {
    if FILE.is_none() {
        return;
    }
    let cpu = cpu_ticks().map_or_else(String::new, |ticks| format!(" cpu={ticks}"));
    append(&format!("mark {step} {}{cpu}", unix_ms()));
}

/// User and system CPU time of this process and the children it waited for, in clock ticks.
fn cpu_ticks() -> Option<u64> {
    let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
    let fields: Vec<&str> = stat.rsplit_once(')')?.1.split_whitespace().collect();
    (11..=14)
        .map(|at| fields.get(at)?.parse::<u64>().ok())
        .sum()
}

/// Where the history list was drawn last, for the wheel events. Kept only with the probe on.
pub fn note_list(ctx: &egui::Context, rect: egui::Rect) {
    if FILE.is_some() {
        ctx.data_mut(|data| data.insert_temp(list_id(), rect));
    }
}

fn list_id() -> egui::Id {
    egui::Id::unique("bench-history-list")
}

pub struct Bench {
    scroll: usize,
    ready: bool,
    settled: usize,
    sent: usize,
    down: bool,
    last: Option<Instant>,
    frames: Vec<f64>,
    ui: Vec<f64>,
    intervals: Vec<f64>,
    done: bool,
}

impl Bench {
    pub fn from_env() -> Option<Self> {
        FILE.as_ref()?;
        Some(Self {
            scroll: scroll_frames(),
            ready: false,
            settled: 0,
            sent: 0,
            down: true,
            last: None,
            frames: Vec::new(),
            ui: Vec::new(),
            intervals: Vec::new(),
            done: false,
        })
    }

    fn scrolling_now(&self) -> bool {
        self.ready && self.scroll > 0 && self.settled >= SETTLE && !self.done
    }

    /// Adds this frame's wheel event over the history list while the scroll test runs.
    pub fn input(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if !self.scrolling_now() || self.sent >= self.scroll {
            return;
        }
        let Some(list) = ctx.data(|data| data.get_temp::<egui::Rect>(list_id())) else {
            return;
        };
        if self.last.is_none() {
            mark("scroll-start");
            self.last = Some(Instant::now());
        }
        if self.sent > 0 && self.sent.is_multiple_of(LEG) {
            self.down = !self.down;
        }
        self.sent += 1;
        let delta = if self.down { -120.0 } else { 120.0 };
        raw.events.push(egui::Event::PointerMoved(list.center()));
        raw.events.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, delta),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: egui::Modifiers::NONE,
        });
    }

    /// After a frame was built. `history` says whether it drew commits, `built` is when the
    /// frame began, and `cpu` is eframe's CPU time of the frame before.
    pub fn frame(&mut self, ctx: &egui::Context, history: bool, built: Instant, cpu: Option<f32>) {
        if self.done {
            return;
        }
        if !self.ready {
            if history {
                self.ready = true;
                append(&format!("ready {}", unix_ms()));
            }
            if self.scroll > 0 {
                ctx.request_repaint();
            }
            return;
        }
        if self.scroll == 0 {
            self.done = true;
            return;
        }
        ctx.request_repaint();
        if self.settled < SETTLE {
            self.settled += 1;
            return;
        }
        let Some(last) = self.last else {
            return;
        };
        let now = Instant::now();
        // `cpu` belongs to the frame before, so the one before the first wheel event is left out
        // and the frame after the last one still counts the last.
        if !self.intervals.is_empty()
            && let Some(cpu) = cpu
        {
            self.frames.push(f64::from(cpu) * 1000.0);
        }
        if self.intervals.len() < self.scroll {
            self.intervals.push((now - last).as_secs_f64() * 1000.0);
            self.ui.push((now - built).as_secs_f64() * 1000.0);
            self.last = Some(now);
            return;
        }
        self.done = true;
        let (frames, ui, intervals) = (
            stats(&mut self.frames),
            stats(&mut self.ui),
            stats(&mut self.intervals),
        );
        append(&format!(
            "scroll frames={} mean={:.3} p50={:.3} p95={:.3} max={:.3}",
            self.frames.len(),
            frames.0,
            frames.1,
            frames.2,
            frames.3
        ));
        append(&format!("ui mean={:.3} p95={:.3}", ui.0, ui.2));
        append(&format!("interval mean={:.3}", intervals.0));
        mark("scroll-end");
    }
}

/// Mean, median, 95th percentile and maximum.
fn stats(values: &mut [f64]) -> (f64, f64, f64, f64) {
    if values.is_empty() {
        return (0.0, 0.0, 0.0, 0.0);
    }
    values.sort_by(f64::total_cmp);
    let at = |q: f64| values[((values.len() - 1) as f64 * q).round() as usize];
    (
        values.iter().sum::<f64>() / values.len() as f64,
        at(0.5),
        at(0.95),
        values[values.len() - 1],
    )
}

#[cfg(test)]
mod tests {
    use super::stats;

    #[test]
    fn stats_give_mean_median_p95_and_max() {
        let mut values: Vec<f64> = (1..=100).map(f64::from).rev().collect();
        assert_eq!(stats(&mut values), (50.5, 51.0, 95.0, 100.0));
        assert_eq!(stats(&mut []), (0.0, 0.0, 0.0, 0.0));
    }
}
