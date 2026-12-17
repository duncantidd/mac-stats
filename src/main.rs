// Mac Stats — CPU temperature, overall CPU use and memory in use, in the macOS menu bar.

use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};

use sysinfo::{Components, System};
use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tray_icon::{
    TrayIcon, TrayIconBuilder,
    menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu},
};

const INTERVALS: [u64; 4] = [1, 2, 5, 10];
const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

// ---------- settings ----------

#[derive(Clone)]
struct Settings {
    show_temp: bool,
    show_cpu: bool,
    show_mem: bool,
    fahrenheit: bool,
    mem_percent: bool,
    interval: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self { show_temp: true, show_cpu: true, show_mem: true, fahrenheit: false, mem_percent: false, interval: 2 }
    }
}

fn settings_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Library/Application Support/Mac Stats/settings.txt"))
}

impl Settings {
    fn load() -> Self {
        let mut s = Self::default();
        let Some(text) = settings_path().and_then(|p| fs::read_to_string(p).ok()) else { return s };
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let b = v.trim() == "true";
            match k.trim() {
                "show_temp" => s.show_temp = b,
                "show_cpu" => s.show_cpu = b,
                "show_mem" => s.show_mem = b,
                "fahrenheit" => s.fahrenheit = b,
                "mem_percent" => s.mem_percent = b,
                "interval" => {
                    if let Ok(n) = v.trim().parse::<u64>() {
                        if INTERVALS.contains(&n) {
                            s.interval = n;
                        }
                    }
                }
                _ => {}
            }
        }
        s
    }

    fn save(&self) {
        let Some(path) = settings_path() else { return };
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let text = format!(
            "show_temp={}\nshow_cpu={}\nshow_mem={}\nfahrenheit={}\nmem_percent={}\ninterval={}\n",
            self.show_temp, self.show_cpu, self.show_mem, self.fahrenheit, self.mem_percent, self.interval
        );
        let _ = fs::write(path, text);
    }
}

// ---------- readings ----------

struct Readings {
    temp_c: Option<f32>,
    cpu: f32,
    mem_used: u64,
    mem_total: u64,
}

struct Sampler {
    sys: System,
    components: Option<Components>,
}

impl Sampler {
    fn new() -> Self {
        let mut sys = System::new().expect("could not read system information");
        sys.refresh_cpu_usage(); // first sample; usage is measured from here
        sys.refresh_memory();
        let components = Components::new_with_refreshed_list().ok();
        Self { sys, components }
    }

    fn sample(&mut self) -> Readings {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        let temp_c = self.components.as_mut().and_then(|c| {
            c.refresh(false);
            cpu_temperature(c)
        });
        Readings {
            temp_c,
            cpu: self.sys.global_cpu_usage().clamp(0.0, 100.0),
            // sysinfo computes this like Activity Monitor's "Memory Used":
            // app memory (internal - purgeable) + wired + compressed.
            mem_used: self.sys.used_memory(),
            mem_total: self.sys.total_memory(),
        }
    }
}

/// Average of the CPU die sensors. Apple Silicon names them "PMU tdie…" (M1/M2/M3)
/// or "pACC/eACC MTR Temp Sensor…" (Pro/Max chips); Intel Macs report "PECI CPU" /
/// "CPU Proximity". Falls back to the other PMU sensors if no CPU sensor matches.
fn cpu_temperature(components: &Components) -> Option<f32> {
    let readings: Vec<(String, f32)> = components
        .iter()
        .filter_map(|c| c.temperature().map(|t| (c.label().to_string(), t)))
        .filter(|(_, t)| *t > 5.0 && *t < 130.0)
        .collect();
    let avg = |v: Vec<f32>| if v.is_empty() { None } else { Some(v.iter().sum::<f32>() / v.len() as f32) };

    let cpu: Vec<f32> = readings
        .iter()
        .filter(|(l, _)| {
            let l = l.to_lowercase();
            l.contains("tdie") || l.contains("mtr temp") || l.contains("acc") || l.contains("cpu")
        })
        .filter(|(l, _)| {
            let l = l.to_lowercase();
            !(l.contains("battery") || l.contains("gas gauge") || l.contains("nand"))
        })
        .map(|(_, t)| *t)
        .collect();
    avg(cpu).or_else(|| avg(readings.iter().filter(|(l, _)| l.starts_with("PMU")).map(|(_, t)| *t).collect()))
}

// ---------- formatting ----------

fn temp_str(c: f32, s: &Settings, decimals: bool) -> String {
    let (v, u) = if s.fahrenheit { (c * 9.0 / 5.0 + 32.0, "°F") } else { (c, "°C") };
    if decimals { format!("{v:.1} {u}") } else { format!("{v:.0}{u}") }
}

fn mem_short(r: &Readings, s: &Settings) -> String {
    if s.mem_percent && r.mem_total > 0 {
        format!("{:.0}%", r.mem_used as f64 / r.mem_total as f64 * 100.0)
    } else {
        format!("{:.1} GB", r.mem_used as f64 / GIB)
    }
}

fn title(r: &Readings, s: &Settings) -> String {
    let mut parts = Vec::new();
    if s.show_temp {
        parts.push(r.temp_c.map(|t| temp_str(t, s, false)).unwrap_or_else(|| "–°".into()));
    }
    if s.show_cpu {
        parts.push(format!("{:.0}%", r.cpu));
    }
    if s.show_mem {
        parts.push(mem_short(r, s));
    }
    if parts.is_empty() { "Mac Stats".into() } else { parts.join("  ") }
}

// ---------- menu ----------

struct Ui {
    tray: TrayIcon,
    info_temp: MenuItem,
    info_cpu: MenuItem,
    info_mem: MenuItem,
    show_temp: CheckMenuItem,
    show_cpu: CheckMenuItem,
    show_mem: CheckMenuItem,
    unit_c: CheckMenuItem,
    unit_f: CheckMenuItem,
    mem_gb: CheckMenuItem,
    mem_pct: CheckMenuItem,
    intervals: Vec<(u64, CheckMenuItem)>,
}

impl Ui {
    fn new(s: &Settings) -> Self {
        let info_temp = MenuItem::new("CPU temperature: …", false, None);
        let info_cpu = MenuItem::new("CPU in use: …", false, None);
        let info_mem = MenuItem::new("Memory in use: …", false, None);

        let show_temp = CheckMenuItem::new("Temperature", true, s.show_temp, None);
        let show_cpu = CheckMenuItem::new("CPU", true, s.show_cpu, None);
        let show_mem = CheckMenuItem::new("Memory", true, s.show_mem, None);
        let unit_c = CheckMenuItem::new("Celsius (°C)", true, !s.fahrenheit, None);
        let unit_f = CheckMenuItem::new("Fahrenheit (°F)", true, s.fahrenheit, None);
        let mem_gb = CheckMenuItem::new("GB used", true, !s.mem_percent, None);
        let mem_pct = CheckMenuItem::new("Percent used", true, s.mem_percent, None);
        let intervals: Vec<(u64, CheckMenuItem)> = INTERVALS
            .iter()
            .map(|&n| {
                let label = if n == 1 { "1 second".to_string() } else { format!("{n} seconds") };
                (n, CheckMenuItem::new(label, true, s.interval == n, None))
            })
            .collect();

        let show_menu = Submenu::with_items("Show in menu bar", true, &[&show_temp, &show_cpu, &show_mem]).unwrap();
        let unit_menu = Submenu::with_items("Temperature unit", true, &[&unit_c, &unit_f]).unwrap();
        let mem_menu = Submenu::with_items("Memory as", true, &[&mem_gb, &mem_pct]).unwrap();
        let iv_menu = Submenu::new("Update every", true);
        for (_, item) in &intervals {
            iv_menu.append(item).unwrap();
        }

        let menu = Menu::new();
        menu.append_items(&[
            &info_temp,
            &info_cpu,
            &info_mem,
            &PredefinedMenuItem::separator(),
            &show_menu,
            &unit_menu,
            &mem_menu,
            &iv_menu,
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::quit(Some("Quit Mac Stats")),
        ])
        .unwrap();

        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_title("Mac Stats")
            .with_tooltip("Mac Stats: temperature, CPU and memory")
            .build()
            .expect("could not create the menu bar item");

        Self { tray, info_temp, info_cpu, info_mem, show_temp, show_cpu, show_mem, unit_c, unit_f, mem_gb, mem_pct, intervals }
    }

    fn update(&self, r: &Readings, s: &Settings) {
        self.tray.set_title(Some(title(r, s)));
        self.info_temp.set_text(match r.temp_c {
            Some(t) => format!("CPU temperature: {}", temp_str(t, s, true)),
            None => "CPU temperature: no sensor found".into(),
        });
        self.info_cpu.set_text(format!("CPU in use: {:.1}%", r.cpu));
        let pct = if r.mem_total > 0 { r.mem_used as f64 / r.mem_total as f64 * 100.0 } else { 0.0 };
        self.info_mem.set_text(format!(
            "Memory in use: {:.1} of {:.0} GB ({pct:.0}%)",
            r.mem_used as f64 / GIB,
            r.mem_total as f64 / GIB
        ));
    }

    fn sync_checks(&self, s: &Settings) {
        self.show_temp.set_checked(s.show_temp);
        self.show_cpu.set_checked(s.show_cpu);
        self.show_mem.set_checked(s.show_mem);
        self.unit_c.set_checked(!s.fahrenheit);
        self.unit_f.set_checked(s.fahrenheit);
        self.mem_gb.set_checked(!s.mem_percent);
        self.mem_pct.set_checked(s.mem_percent);
        for (n, item) in &self.intervals {
            item.set_checked(s.interval == *n);
        }
    }

    /// Applies a menu click to the settings. Returns true if anything changed.
    fn handle(&self, ev: &MenuEvent, s: &mut Settings) -> bool {
        let id = &ev.id;
        if id == self.show_temp.id() {
            s.show_temp = !s.show_temp;
        } else if id == self.show_cpu.id() {
            s.show_cpu = !s.show_cpu;
        } else if id == self.show_mem.id() {
            s.show_mem = !s.show_mem;
        } else if id == self.unit_c.id() {
            s.fahrenheit = false;
        } else if id == self.unit_f.id() {
            s.fahrenheit = true;
        } else if id == self.mem_gb.id() {
            s.mem_percent = false;
        } else if id == self.mem_pct.id() {
            s.mem_percent = true;
        } else if let Some((n, _)) = self.intervals.iter().find(|(_, item)| id == item.id()) {
            s.interval = *n;
        } else {
            return false;
        }
        true
    }
}

// ---------- main ----------

enum UserEvent {
    Menu(MenuEvent),
}

/// `mac-stats --sensors` prints every temperature sensor and one reading, then exits.
fn print_sensors() {
    let mut sampler = Sampler::new();
    if let Some(c) = &sampler.components {
        for comp in c.iter() {
            println!("{:<40} {:?}", comp.label(), comp.temperature());
        }
    } else {
        println!("No temperature sensors available.");
    }
    std::thread::sleep(Duration::from_secs(1));
    let r = sampler.sample();
    let s = Settings::default();
    println!("\nCPU temperature: {:?}\nCPU in use: {:.1}%\nMemory: {}\nMenu bar: {}", r.temp_c, r.cpu, mem_short(&r, &s), title(&r, &s));
}

fn main() {
    if std::env::args().any(|a| a == "--sensors") {
        print_sensors();
        return;
    }

    #[allow(unused_mut)]
    let mut event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();

    #[cfg(target_os = "macos")]
    {
        use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
        // Menu bar only: no Dock icon, no app switcher entry.
        event_loop.set_activation_policy(ActivationPolicy::Accessory);
    }

    let proxy = event_loop.create_proxy();
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e| {
        let _ = proxy.send_event(UserEvent::Menu(e));
    })));

    let mut settings = Settings::load();
    let mut sampler = Sampler::new();
    let mut ui: Option<Ui> = None;
    let mut last: Option<Readings> = None;
    let mut next = Instant::now();

    event_loop.run(move |event, _, control_flow| {
        match event {
            // The tray item must be created once the loop is running.
            Event::NewEvents(StartCause::Init) => {
                ui = Some(Ui::new(&settings));
                // Give the first CPU measurement a moment before showing it.
                next = Instant::now() + Duration::from_millis(500);
            }
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => {
                if let Some(ui) = &ui {
                    let r = sampler.sample();
                    ui.update(&r, &settings);
                    last = Some(r);
                }
                next = Instant::now() + Duration::from_secs(settings.interval);
            }
            Event::UserEvent(UserEvent::Menu(ev)) => {
                if let Some(ui) = &ui {
                    if ui.handle(&ev, &mut settings) {
                        settings.save();
                        ui.sync_checks(&settings);
                        if let Some(r) = &last {
                            ui.update(r, &settings);
                        }
                        next = next.min(Instant::now() + Duration::from_secs(settings.interval));
                    }
                }
            }
            _ => {}
        }
        *control_flow = ControlFlow::WaitUntil(next);
    });
}
