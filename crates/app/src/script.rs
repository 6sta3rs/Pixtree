//! Sterowanie oknem z pliku (PIXTREE_SCRIPT): klika, pisze i robi zrzuty. Służy tylko do testów.
//! wait 500 | click x y [ctrl|shift] | rclick x y | dbl x y | move x y | drag x1 y1 x2 y2 | drop x y | down x y | up x y | wheel x y dy
//! key Nazwa [ctrl] [shift] [alt] | type tekst | shot plik.png | idle (czeka na koniec skanu) | size w h | perf etykieta (czasy klatek od poprzedniego perf) | quit
use eframe::egui::{self, pos2, Event, Key, Modifiers, PointerButton, Pos2, RawInput};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub struct Script {
    steps: VecDeque<String>,
    until: Instant,
    queue: VecDeque<Vec<Event>>,
    at: Pos2,
    shot: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub busy: bool,
    pub mods: Modifiers,
    wait_idle: bool,
    /// czasy klatek w ms od ostatniego `perf`
    pub frames: Vec<f32>,
}
impl Script {
    pub fn load() -> Option<Self> {
        let s = std::fs::read_to_string(std::env::var_os("PIXTREE_SCRIPT")?).ok()?;
        Some(Script {
            steps: s.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty() && !l.starts_with('#')).collect(),
            until: Instant::now() + Duration::from_millis(600),
            queue: VecDeque::new(),
            at: pos2(0.0, 0.0),
            shot: Default::default(),
            busy: false,
            mods: Modifiers::NONE,
            wait_idle: false,
            frames: vec![],
        })
    }
    pub fn input(&mut self, ctx: &egui::Context, raw: &mut RawInput) {
        // prawdziwa mysz nie może przeszkadzać w teście
        raw.events.retain(|e| {
            !matches!(
                e,
                Event::PointerMoved(_)
                    | Event::PointerButton { .. }
                    | Event::PointerGone
                    | Event::MouseWheel { .. }
                    | Event::Key { .. }
                    | Event::Text(_)
                    | Event::WindowFocused(_)
                    | Event::ModifiersChanged(_)
            )
        });
        raw.focused = true;
        raw.events.push(Event::ModifiersChanged(self.mods));
        ctx.request_repaint();
        if let Some(e) = self.queue.pop_front() {
            raw.events.extend(e);
            if self.queue.is_empty() {
                self.until = self.until.max(Instant::now() + Duration::from_millis(60))
            }
            return;
        }
        self.mods = Modifiers::NONE;

        if Instant::now() < self.until
            || self.shot.load(std::sync::atomic::Ordering::SeqCst)
            || self.wait_idle && self.busy
        {
            return;
        }
        self.wait_idle = false;
        let Some(l) = self.steps.pop_front() else { return };
        let w: Vec<&str> = l.split_whitespace().collect();
        let n = |i: usize| w.get(i).and_then(|x| x.parse::<f32>().ok()).unwrap_or(0.0);
        let m = Modifiers {
            ctrl: w.contains(&"ctrl"),
            command: w.contains(&"ctrl"),
            shift: w.contains(&"shift"),
            alt: w.contains(&"alt"),
            ..Default::default()
        };
        self.mods = m;
        raw.events.push(Event::ModifiersChanged(m));
        let mv = |p| vec![Event::PointerMoved(p)];
        let btn = |p, button, pressed| vec![Event::PointerButton { pos: p, button, pressed, modifiers: m }];
        let p = pos2(n(1), n(2));
        match w[0] {
            "wait" => self.until = Instant::now() + Duration::from_millis(n(1) as u64),
            "idle" => {
                self.wait_idle = true;
                self.until = Instant::now() + Duration::from_millis(500)
            }
            "move" => {
                self.at = p;
                self.queue.push_back(mv(p))
            }
            "click" | "rclick" | "dbl" => {
                let b = if w[0] == "rclick" { PointerButton::Secondary } else { PointerButton::Primary };
                self.queue.push_back(mv(p));
                self.queue.push_back(vec![]);
                for _ in 0..if w[0] == "dbl" { 2 } else { 1 } {
                    self.queue.push_back(btn(p, b, true));
                    self.queue.push_back(btn(p, b, false))
                }
                if w[0] != "dbl" {
                    self.until = Instant::now() + Duration::from_millis(420)
                } // żeby dwa kliki nie złożyły się w dwuklik
            }
            "down" => {
                self.queue.push_back(mv(p));
                self.queue.push_back(btn(p, PointerButton::Primary, true))
            }
            "up" => {
                self.queue.push_back(mv(p));
                self.queue.push_back(btn(p, PointerButton::Primary, false))
            }
            "drag" | "dragto" => {
                let q = pos2(n(3), n(4));
                self.queue.push_back(mv(p));
                self.queue.push_back(btn(p, PointerButton::Primary, true));
                for i in 1..=12 {
                    self.queue.push_back(mv(p + (q - p) * (i as f32 / 12.0)))
                }
                self.queue.push_back(mv(q));
                if w[0] == "drag" {
                    self.queue.push_back(btn(q, PointerButton::Primary, false))
                }
            }
            "wheel" => {
                self.queue.push_back(mv(p));
                self.queue.push_back(vec![Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, n(3)),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: m,
                }])
            }
            "key" => {
                if let Some(k) = Key::from_name(w[1]) {
                    for d in [true, false] {
                        self.queue.push_back(vec![Event::Key {
                            key: k,
                            physical_key: None,
                            pressed: d,
                            repeat: false,
                            modifiers: m,
                        }])
                    }
                } else {
                    eprintln!("nieznany klawisz {}", w[1])
                }
            }
            "type" => {
                for c in l[4..].trim_start().chars() {
                    self.queue.push_back(vec![Event::Text(c.to_string())])
                }
            }
            "shot" => {
                let f = l[4..].trim().to_string();
                let s = self.shot.clone();
                s.store(true, std::sync::atomic::Ordering::SeqCst);
                ctx.request_screenshot(move |i| {
                    if let Err(e) = save(&f, &i) {
                        eprintln!("{f}: {e}")
                    }
                    s.store(false, std::sync::atomic::Ordering::SeqCst)
                });
            }
            "size" => ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(n(1), n(2)))),
            "perf" => {
                let mut v = std::mem::take(&mut self.frames);
                v.sort_by(f32::total_cmp);
                if !v.is_empty() {
                    eprintln!(
                        "PERF {:24} klatek {:4}  mediana {:6.2} ms  p95 {:6.2}  max {:6.2}",
                        l[4..].trim(),
                        v.len(),
                        v[v.len() / 2],
                        v[v.len() * 95 / 100],
                        v[v.len() - 1]
                    )
                }
            }
            "quit" => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            x => eprintln!("nieznany krok {x}"),
        }
    }
}
/// BMP, bo nie potrzebuje żadnej biblioteki.
fn save(f: &str, i: &egui::ColorImage) -> std::io::Result<()> {
    let (w, h) = (i.resolution()[0], i.resolution()[1]);
    let mut b = Vec::with_capacity(54 + w * h * 4);
    b.extend(b"BM");
    b.extend(((54 + w * h * 4) as u32).to_le_bytes());
    b.extend([0; 4]);
    b.extend(54u32.to_le_bytes());
    b.extend(40u32.to_le_bytes());
    b.extend((w as i32).to_le_bytes());
    b.extend((-(h as i32)).to_le_bytes());
    b.extend([1, 0, 32, 0]);
    b.extend([0; 24]);
    for p in i.pixels() {
        b.extend([p.b(), p.g(), p.r(), 255])
    }
    std::fs::write(f, b)
}
