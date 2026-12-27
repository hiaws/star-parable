//! The window: the story as the narrator tells it, the alerts next to it, and below them the
//! console, which says the same in the words of a log.
//!
//! It runs in the first thread, and the rest of the program in another one, so that neither
//! waits for the other. See `Link` in screen.rs for how they talk.

use crate::changes::{self, Setting};
use crate::controls::{self, Area, Color, Column, Control, Event, Font, Ink, Look, Rect};
use crate::engine::Name;
use crate::screen::{Known, Link, News, Order, Panel, Row, Style, Told};
use crate::{settings, win};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

const STORY_FONT: &str = "Georgia";
const STORY_SIZE: f64 = 13.0;
const STAGE_SIZE: f64 = 12.0; // of what he does not say
const CONSOLE_FONT: &str = "Consolas";
const CONSOLE_SIZE: f64 = 10.0;
const FONT: &str = "Segoe UI";
const FONT_SIZE: f64 = 10.0;
const ICONS: &str = "Segoe MDL2 Assets"; // part of Windows 10 and 11
const SUN: &str = "\u{E706} (D)"; // light mode, and the moon dark mode
const MOON: &str = "\u{E708} (D)";
const COG: &str = "\u{E713}"; // edits an alert
const ZOOMS: [i32; 9] = [80, 90, 100, 110, 125, 150, 175, 200, 250]; // percent
const REPORT: &str = "Record a problem (R)";
const HINT: Duration = Duration::from_secs(60); // so long, the packages stand out at the start
const NORMAL: usize = 2;
const SIZE: (i32, i32) = (1200, 880); // at first, on a screen of normal resolution
const SMALLEST: (i32, i32) = (720, 600);
const WELCOME: &str =
    "Everything I say will be written down here. Click a line to hear it again, or to stop me \
                       from saying it.";

/// A release with new features, without the number of its hotfixes.
const RELEASE: &str = concat!(env!("CARGO_PKG_VERSION_MAJOR"), ".", env!("CARGO_PKG_VERSION_MINOR"));

/// What is new in which release. The player sees it once, at the first start of that one or a hotfix
/// for it. A test checks that it is about this release.
const WHATS_NEW: (&str, &str, &str) = (
    "4.6",
    "New: tell the narrator when to speak",
    "You can now edit every alert. Click the cog next to one, and you see its limits, how long he \
     waits and how often he repeats himself. A change counts at once, and updates keep it.",
);

/// Opens the window, and starts `work` in another thread. Returns when the program ends.
pub fn open(name: &'static str, work: impl FnOnce(Link) + Send + 'static) {
    std::panic::set_hook(Box::new(move |problem| {
        let text = format!(
            "Something went wrong, so the program has to close. This is for a bug report:\n\n{problem}"
        );
        controls::message(name, &text, true);
    }));
    let window = controls::open(name);
    let (news, receive_news) = channel();
    let (orders, receive_orders) = channel();
    let mut ui = Ui::new(name, window, receive_news, orders);
    let saved = settings::window().and_then(|text| read_saved(&text)).unwrap_or_default();
    (ui.zoom, ui.light, ui.folded) = (saved.zoom, saved.light, saved.folded);
    if settings::seen().as_deref() != Some(RELEASE) {
        ui.whats_new.shown = true;
        let _ = settings::save_seen(RELEASE); // otherwise it comes once more, which is not worth a message
    }
    ui.change_colors();
    ui.stage(WELCOME);
    ui.change_fonts();
    let wake = controls::waker();
    std::thread::spawn(move || {
        work(Link { news, orders: receive_orders, wake: Box::new(move || wake.wake()) });
    });
    let dpi = controls::dpi();
    controls::set_smallest(SMALLEST.0 * dpi / 96, SMALLEST.1 * dpi / 96);
    let first = if ui.whats_new.shown { ui.whats_new.edit } else { ui.story };
    controls::on_event(move |event| ui.handle(event));
    controls::show(saved.place, (SIZE.0 * dpi / 96, SIZE.1 * dpi / 96));
    first.focus();
    std::thread::spawn(move || {
        std::thread::sleep(HINT);
        wake.wake(); // to end the hint
    });
    controls::run();
}

/// How the player left the window: "100 100 1280 900 normal 2 dark open".
#[derive(Debug, PartialEq)]
struct Saved {
    place: Option<(Rect, bool)>, // and whether it filled the screen
    zoom: usize,
    light: bool,
    folded: bool, // the console
}

impl Default for Saved {
    fn default() -> Saved {
        Saved { place: None, zoom: NORMAL, light: false, folded: false }
    }
}

fn read_saved(text: &str) -> Option<Saved> {
    let parts: Vec<&str> = text.split_whitespace().collect();
    let number = |at: usize| parts.get(at)?.parse::<i32>().ok();
    let place = Rect { left: number(0)?, top: number(1)?, right: number(2)?, bottom: number(3)? };
    let zoom = parts.get(5)?.parse().ok().filter(|zoom| *zoom < ZOOMS.len())?;
    let sensible = place.right > place.left && place.bottom > place.top;
    Some(Saved {
        place: sensible.then_some((place, parts[4] == "full")),
        zoom,
        light: parts.get(6) == Some(&"light"),
        folded: parts.get(7) == Some(&"folded"),
    })
}

fn write_saved(saved: &Saved) -> String {
    let (Rect { left, top, right, bottom }, full) = saved.place.unwrap_or_default();
    let how = if full { "full" } else { "normal" };
    let theme = if saved.light { "light" } else { "dark" };
    let console = if saved.folded { "folded" } else { "open" };
    format!("{left} {top} {right} {bottom} {how} {} {theme} {console}", saved.zoom)
}

#[derive(Clone, Copy)]
struct Colors {
    desk: Color, // behind everything
    button: Color,
    border: Color,
    frame: Color, // of a field, which nothing else shows
    paper: Color,
    accent: Color, // what is switched on, or has the focus
    ink: Color,
    faint: Color,
    good: Color,
    notice: Color,
    warn: Color,
    urgent: Color,
    chosen: Color, // the paper of a chosen line
    console: Color,
    console_ink: Color,
    console_faint: Color,
    console_chosen: Color,
    version: (Color, Color), // paper and ink of each bar
    problem: (Color, Color),
    question: (Color, Color),
}

/// The night sky of the picture in the README, with the cream of its letters and the green of its
/// lamp. All inks have a contrast of at least 4.5 to their paper, and whatever else has to be
/// seen at least 3: a test checks that.
const DARK: Colors = Colors {
    desk: 0x061a29,
    button: 0x15364b,
    border: 0x315870,
    frame: 0x64879b,
    paper: 0x0c2638,
    accent: 0x5cc29b,
    ink: 0xf3e9d2,
    faint: 0xa5b7c2,
    good: 0x7fd0a4,
    notice: 0x8ccbea,
    warn: 0xf4b56d,
    urgent: 0xff958a,
    chosen: 0x1b435c,
    console: 0x04121d,
    console_ink: 0xdcd8cb,
    console_faint: 0x93a5b0,
    console_chosen: 0x1b3a4d,
    version: (0x17604b, 0xffffff),
    problem: (0x84420a, 0xffffff),
    question: (0xefcb85, 0x10222f),
};

/// The same turned around: ink of that night on cream paper.
const LIGHT: Colors = Colors {
    desk: 0xe8dec8,
    button: 0xf4ecd9,
    border: 0xbcae91,
    frame: 0x776c55,
    paper: 0xfcf8ee,
    accent: 0x1d6b52,
    ink: 0x10283a,
    faint: 0x4c5c66,
    good: 0x1f6a45,
    notice: 0x1a5a78,
    warn: 0x8a4a00,
    urgent: 0xab1a1a,
    chosen: 0xf0e0b6,
    console: 0x0a2233,
    console_ink: 0xe4dfd1,
    console_faint: 0xa6b8c3,
    console_chosen: 0x224759,
    version: (0x17604b, 0xffffff),
    problem: (0x84420a, 0xffffff),
    question: (0xf2d48f, 0x10283a),
};

impl Colors {
    /// What the player chose in Windows, if that has a high contrast. Nothing is only said by a
    /// color, so this loses nothing.
    fn new(light: bool) -> Colors {
        if !controls::high_contrast() {
            return if light { LIGHT } else { DARK };
        }
        let (paper, ink) = controls::system_colors();
        Colors {
            desk: paper,
            button: paper,
            border: ink,
            frame: ink,
            paper,
            accent: ink,
            ink,
            faint: ink,
            good: ink,
            notice: ink,
            warn: ink,
            urgent: ink,
            chosen: paper,
            console: paper,
            console_ink: ink,
            console_faint: ink,
            console_chosen: paper,
            version: (paper, ink),
            problem: (paper, ink),
            question: (paper, ink),
        }
    }

    /// The ink for this style on paper.
    fn on_paper(&self, style: Style) -> Color {
        match style {
            Style::Plain | Style::News => self.ink,
            Style::Dim => self.faint,
            Style::Good => self.good,
            Style::Notice => self.notice,
            Style::Warn => self.warn,
            Style::Urgent => self.urgent,
        }
    }

    /// The same in the console, where the dark paper needs lighter ones.
    fn in_console(&self, style: Style) -> Ink {
        let (color, paper) = match style {
            _ if self.console_ink == self.console_faint => (self.console_ink, None), // high contrast
            Style::Plain => (self.console_ink, None),
            Style::Dim => (self.console_faint, None),
            Style::Good => (0x8fd6a8, None),
            Style::Notice | Style::News => (0x8ccbea, None),
            Style::Warn => (0xf4b56d, None),
            Style::Urgent => (0xffffff, Some(0xa82222)),
        };
        Ink { font: (CONSOLE_FONT, CONSOLE_SIZE), color, paper, bold: style == Style::Urgent, italic: false }
    }
}

/// Where a line is on a page.
type Range = (i32, i32);

/// A line of the story.
enum Part {
    Told(Told, Range, Range), // also where it is in the console
    Stage(String, String),    // when, and what
}

/// What is shown below the alerts.
#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Console,
    Facts,
    Packages,
    Edit,
}

struct Fonts {
    normal: Font,
    bold: Font,
    story: Font,
    icons: Font,
}

/// A text and a button with a background in color, above everything else. A button without a
/// name is not shown.
struct Bar {
    text: Control,
    field: Option<Control>,
    button: Control,
    other: Option<Control>,
}

/// What is new in this release, on top of everything else.
struct WhatsNew {
    title: Control,
    text: Control,
    edit: Control,
    close: Control,
    card: Control, // behind them
    shown: bool,
}

/// One setting of one alert, and its value: what the field is for.
type Edited = (String, Setting);

struct Ui {
    name: &'static str,
    window: Control,
    news: Receiver<News>,
    orders: Sender<Order>,
    fonts: Option<Fonts>,
    colors: Colors,
    zoom: usize,
    dpi: i32,     // of the screen that the fonts are for
    zoomed: bool, // the pages, too
    light: bool,
    folded: bool, // only the tabs of the console can be seen

    whats_new: WhatsNew,
    status: Control,
    volume_text: Control,
    volume: Control,
    filter_label: Control,
    filter: Control,
    language: Control,
    updates: Control, // whether it watches for new releases
    theme: Control,
    test: Control,
    block_last: Control,
    unblock_all: Control,
    version: Bar,
    problem: Bar,
    question: Bar,
    story_title: Control,
    story: Control,
    detail: Control,
    again: Control,
    block: Control,
    close_detail: Control,
    alerts_title: Control,
    alerts: Control,
    about: Control,
    unblock: Control,
    console_tab: Control,
    facts_tab: Control,
    packages_tab: Control,
    edit_tab: Control,
    copy: Control,
    report: Control, // records what goes wrong
    update_packages: Control,
    all_default: Control, // everything in this alert
    fold: Control,
    console: Control,
    facts: Control,
    store: Control, // what it is doing with packages
    packages: Control,
    settings: Control,   // of the chosen alert
    edit_title: Control, // of the chosen setting, and all about it
    edit_text: Control,
    edit_field: Control,
    edit_save: Control,
    edit_default: Control,

    panel: Panel,
    known: Vec<Known>,
    parts: Vec<Part>,
    log: Vec<(Style, String, String, Range)>,
    chosen: Option<usize>, // a line of the story
    tab: Tab,
    dismissed: Option<String>,                   // a problem that the player has seen
    hint: Option<Instant>,                       // since when the packages stand out
    listed: Option<(String, Arc<Vec<Setting>>)>, // the settings in the list, and of which alert
    edited: Option<Edited>,
    mistake: Option<String>, // in what the player typed there
}

impl Ui {
    /// The order is the one of the Tab key. Each text names what comes after it.
    fn new(name: &'static str, window: Control, news: Receiver<News>, orders: Sender<Order>) -> Ui {
        use controls::{button, card, field, label, list, page, slider, text};
        let name_of = Column { faint: false, right: false, icon: None };
        let cog = Column { icon: Some(COG), ..name_of };
        let (more, time) =
            (Column { faint: true, ..name_of }, Column { faint: true, right: true, ..name_of });
        Ui {
            name,
            window,
            news,
            orders,
            fonts: None,
            colors: Colors::new(false),
            zoom: NORMAL,
            dpi: 0,
            zoomed: false,
            light: false,
            folded: false,
            whats_new: WhatsNew {
                title: text(WHATS_NEW.1),
                text: text(WHATS_NEW.2),
                edit: button("Show me"),
                close: button("Got it"),
                card: card(),
                shown: false,
            },
            status: text(""),
            volume_text: text("Volume"),
            volume: slider(5),
            filter_label: label("Only sounds named (F)"),
            filter: field(false),
            language: button(""),
            updates: button(""),
            theme: button(""),
            version: Bar { text: text(""), field: None, button: button(""), other: Some(button("")) },
            problem: Bar { text: text(""), field: None, button: button("Dismiss"), other: None },
            question: Bar { text: text(""), field: Some(field(true)), button: button("Save"), other: None },
            story_title: label("The story so far"),
            test: button("Test a line (T)"),
            block_last: button("Block last alert (B)"),
            story: page(),
            detail: text(""),
            again: button("Play again"),
            block: button("Block this"),
            close_detail: button("Close"),
            alerts_title: label("Alerts (A)"),
            unblock_all: button("Unblock all (U)"),
            alerts: list(&[name_of, more, time, cog], true),
            about: text(""),
            unblock: button("Let it speak again"),
            console_tab: button("Console"),
            facts_tab: button("Known right now (I)"),
            packages_tab: button("Packages (P)"),
            edit_tab: button("Edit alerts (E)"),
            copy: button("Copy all"),
            report: button(REPORT),
            update_packages: button("Update all"),
            all_default: button("All back to default"),
            fold: button(""),
            console: page(),
            facts: list(&[name_of, name_of, more], false),
            store: text(""),
            packages: list(&[name_of, more, more], true),
            settings: list(&[name_of, name_of, name_of, more], false),
            edit_title: text(""),
            edit_text: text(""),
            edit_field: field(false),
            edit_save: button("Save"),
            edit_default: button("Default"),
            panel: Panel::default(),
            known: Vec::new(),
            parts: Vec::new(),
            log: Vec::new(),
            chosen: None,
            tab: Tab::Console,
            dismissed: None,
            hint: Some(Instant::now()),
            listed: None,
            edited: None,
            mistake: None,
        }
    }

    // ------------------------------------------------------------ events

    fn handle(&mut self, event: Event) {
        match event {
            Event::Updates => self.update(),
            Event::Resized => {
                if self.dpi != controls::dpi() {
                    self.change_fonts();
                }
                self.lay_out();
            }
            Event::Click(button) => self.click(button),
            Event::Slide(_) => {
                let volume = self.volume.position().clamp(0, 100) as u8;
                if volume != self.panel.volume {
                    self.order(Order::Volume(volume));
                }
            }
            Event::Caret(page) => {
                let place = page.selection().0;
                self.choose(self.part_at(page, place), page);
            }
            Event::Check(list, row, on) if list == self.packages => {
                if let Some(row) = self.panel.packages.get(row) {
                    self.order(Order::Package(row.name.clone(), on));
                }
            }
            Event::Check(_, row, on) => {
                if let Some(row) = self.panel.rows.get(row) {
                    self.order(Order::Switch(row.id.clone(), on));
                }
            }
            Event::Row(list) => {
                if list == self.alerts {
                    self.show_about();
                }
                if list == self.alerts || list == self.settings {
                    self.show_settings();
                    self.lay_out();
                }
            }
            Event::Icon(list, row) => {
                list.choose_row(row);
                self.show_about();
                self.show_settings();
                self.show_tab(Tab::Edit);
            }
            Event::Menu(control, place) => self.open_menu(control, place),
            Event::Key(key) => self.key(key),
            Event::Enter(field) => {
                if field == self.filter {
                    self.order(Order::Filter(self.filter.text()));
                    self.story.focus();
                } else if field == self.edit_field {
                    self.save_setting();
                } else if field == self.settings {
                    self.edit_field.focus();
                    self.edit_field.select_all();
                } else if self.question.field == Some(field) {
                    self.save_passphrase();
                }
            }
            Event::Escape => {
                if self.whats_new.shown {
                    self.close_whats_new();
                } else if self.filter.has_focus() {
                    self.filter.set_text(&self.panel.filter);
                    self.story.focus();
                } else if self.edit_field.has_focus() {
                    self.edited = None; // so that the value comes back
                    self.show_settings();
                    self.lay_out();
                    self.settings.focus();
                } else {
                    self.choose(None, self.story);
                }
            }
            Event::Zoom(step) => {
                let last = ZOOMS.len() as i32 - 1;
                let zoom = if step == 0 { NORMAL } else { (self.zoom as i32 + step).clamp(0, last) as usize };
                if zoom != self.zoom {
                    self.zoom = zoom;
                    self.change_fonts();
                    self.lay_out();
                    self.save();
                }
            }
            Event::Colors => {
                self.change_colors();
                self.lay_out();
            }
            Event::Drop(file) => self.order(Order::Install(file)),
            Event::Close => {
                self.save();
                std::process::exit(0);
            }
        }
    }

    /// Remembers how the window looks. If that fails, it is not worth a message.
    fn save(&self) {
        if let Some(place) = controls::placement() {
            let (zoom, light, folded) = (self.zoom, self.light, self.folded);
            let _ = settings::save_window(&write_saved(&Saved { place: Some(place), zoom, light, folded }));
        }
    }

    fn change_theme(&mut self) {
        self.light = !self.light;
        self.change_colors();
        self.lay_out();
        self.save();
    }

    fn order(&self, order: Order) {
        let _ = self.orders.send(order);
    }

    /// The same keys as in the console. Those that only show something are done here.
    fn key(&mut self, key: char) {
        match key.to_ascii_lowercase() {
            'a' => {
                self.choose_alert();
                self.alerts.focus();
            }
            'f' => {
                self.filter.focus();
                self.filter.select_all();
            }
            'i' => self.show_tab(if self.tab == Tab::Facts { Tab::Console } else { Tab::Facts }),
            'e' => self.show_tab(if self.tab == Tab::Edit { Tab::Console } else { Tab::Edit }),
            'p' => {
                self.show_tab(if self.tab == Tab::Packages { Tab::Console } else { Tab::Packages });
                self.order(Order::Key('p')); // to ask GitHub what there is
            }
            'd' if !controls::high_contrast() => self.change_theme(),
            key => self.order(Order::Key(key)),
        }
    }

    fn click(&mut self, button: Control) {
        if button == self.language {
            self.order(Order::Key('v'));
        } else if button == self.updates {
            self.order(Order::Key('w'));
        } else if button == self.test {
            self.order(Order::Key('t'));
        } else if button == self.block_last {
            self.order(Order::Key('b'));
        } else if button == self.unblock_all {
            self.order(Order::Key('u'));
        } else if button == self.version.button {
            self.order(Order::Key('n'));
        } else if self.version.other == Some(button) {
            self.order(Order::Instead);
        } else if button == self.problem.button {
            self.dismissed = self.panel.problem.clone();
            self.lay_out();
        } else if button == self.question.button {
            self.save_passphrase();
        } else if button == self.again {
            self.play_again();
        } else if button == self.block {
            self.block_chosen();
        } else if button == self.close_detail {
            self.choose(None, self.story);
        } else if button == self.unblock {
            let row = self.alerts.row().and_then(|row| self.panel.rows.get(row));
            for rule in row.map_or(&[][..], |row| &row.blocked) {
                self.order(Order::Unblock((row.map_or(String::new(), |row| row.id.clone()), rule.clone())));
            }
        } else if button == self.console_tab {
            self.show_tab(Tab::Console);
        } else if button == self.facts_tab {
            self.show_tab(Tab::Facts);
        } else if button == self.packages_tab {
            self.show_tab(Tab::Packages);
            self.order(Order::Key('p'));
        } else if button == self.edit_tab {
            self.show_tab(Tab::Edit);
        } else if button == self.whats_new.edit {
            self.close_whats_new();
            self.show_tab(Tab::Edit);
        } else if button == self.whats_new.close {
            self.close_whats_new();
        } else if button == self.edit_save {
            self.save_setting();
        } else if button == self.edit_default {
            self.put_back();
        } else if button == self.all_default {
            self.put_all_back();
        } else if button == self.update_packages {
            self.order(Order::UpdatePackages);
        } else if button == self.copy {
            self.copy_all();
        } else if button == self.report {
            self.order(Order::Key('r'));
        } else if button == self.theme {
            self.change_theme();
        } else if button == self.fold {
            self.folded = !self.folded;
            self.change_tabs();
            self.lay_out();
            self.save();
        }
    }

    fn close_whats_new(&mut self) {
        self.whats_new.shown = false;
        self.lay_out();
    }

    /// There is always something to see once the player goes to the alerts.
    fn choose_alert(&mut self) {
        if self.alerts.row().is_none() {
            self.alerts.choose_row(0);
            self.show_about();
            self.show_settings();
            self.lay_out();
        }
    }

    /// Takes over what the player typed for a setting, or says what is wrong with it.
    fn save_setting(&mut self) {
        if let Some((id, Setting { rule, key, .. })) = &self.edited {
            match changes::check(key, &self.edit_field.text()) {
                Ok(value) => {
                    self.order(Order::Edit((id.clone(), rule.clone()), key.clone(), Some(value.clone())));
                    self.edit_field.set_text(&value);
                    self.mistake = None;
                }
                Err(problem) => self.mistake = Some(problem),
            }
            self.edit_field.select_all();
            self.show_edited();
            self.lay_out();
        }
    }

    /// The default for the setting in the field.
    fn put_back(&mut self) {
        if let Some((id, Setting { rule, key, default, .. })) = &self.edited {
            self.order(Order::Edit((id.clone(), rule.clone()), key.clone(), None));
            self.edit_field.set_text(default);
            self.mistake = None;
            self.show_edited();
            self.lay_out();
        }
    }

    fn put_all_back(&self) {
        if let Some((id, _)) = &self.listed {
            self.order(Order::Defaults(id.clone()));
        }
    }

    fn save_passphrase(&mut self) {
        if let Some(field) = self.question.field {
            self.order(Order::Passphrase(field.text()));
            field.set_text("");
        }
    }

    fn open_menu(&mut self, control: Control, place: (i32, i32)) {
        if control == self.packages {
            if let Some(row) = self.packages.row().and_then(|row| self.panel.packages.get(row)) {
                let mut items = Vec::new();
                if row.update && row.can_get {
                    items.push(("Update", true));
                }
                match (row.busy, row.installed) {
                    (true, _) => items.push(("Cancel", false)),
                    (false, true) => items.push(("Remove", false)),
                    (false, false) => items.push(("Install", true)),
                }
                let names: Vec<&str> = items.iter().map(|(name, _)| *name).collect();
                if let Some(item) = controls::menu(&names, place) {
                    self.order(Order::Package(row.name.clone(), items[item].1));
                }
            }
        } else if control == self.settings {
            if self.edited.is_some() {
                match controls::menu(&["Back to default", "All back to default"], place) {
                    Some(0) => self.put_back(),
                    Some(_) => self.put_all_back(),
                    None => {}
                }
            }
        } else if control == self.alerts {
            if let Some(row) = self.alerts.row().and_then(|row| self.panel.rows.get(row)) {
                let mut items = vec![format!("Switch {} {}", row.title, if row.on { "off" } else { "on" })];
                items.push("Edit".into());
                items.extend(row.blocked.iter().map(|rule| format!("Let [{rule}] speak again")));
                let items: Vec<&str> = items.iter().map(String::as_str).collect();
                match controls::menu(&items, place) {
                    Some(0) => self.order(Order::Switch(row.id.clone(), !row.on)),
                    Some(1) => self.show_tab(Tab::Edit),
                    Some(item) => self.order(Order::Unblock((row.id.clone(), row.blocked[item - 2].clone()))),
                    None => {}
                }
            }
        } else if control == self.story || control == self.console {
            let (start, end) = control.selection();
            let part = self.part_at(control, control.letter_at(place));
            if start == end && part.is_some() {
                self.choose(part, control);
            }
            let mut items = vec!["Copy"];
            if let Some(Part::Told(told, ..)) = self.chosen.map(|chosen| &self.parts[chosen]) {
                items.push("Play again");
                if let Some((name, _)) = &told.by {
                    items.push(if self.is_blocked(name) { "Let it speak again" } else { "Block this" });
                }
            }
            match controls::menu(&items, place) {
                Some(0) if start != end => control.copy_selection(),
                Some(0) => match self.chosen.map(|chosen| &self.parts[chosen]) {
                    Some(Part::Told(told, ..)) => {
                        controls::copy(&told.words);
                    }
                    _ => self.copy_all(),
                },
                Some(1) => self.play_again(),
                Some(_) => self.block_chosen(),
                None => {}
            }
        }
    }

    /// For a bug report: the log, and what is known right now.
    fn copy_all(&mut self) {
        let mut text = format!("{}\r\n\r\n", self.name);
        for (_, line, detail, _) in &self.log {
            let gap = if detail.is_empty() { "" } else { "  " };
            text += &format!("{line}{gap}{detail}\r\n");
        }
        text += "\r\nKnown right now:\r\n";
        for Known { name, value, .. } in &self.known {
            text += &format!("  {name:24} {}\r\n", value.as_deref().unwrap_or("unknown"));
        }
        let copied = match controls::copy(&text) {
            true => "The log and everything known right now is on the clipboard.",
            false => "Not copied: another program is using the clipboard. Try again.",
        };
        self.add_log(Style::Plain, copied, "");
    }

    // ------------------------------------------------------------ news

    fn update(&mut self) {
        if self.hint.map_or(false, |since| since.elapsed() >= HINT) {
            self.hint = None;
            self.change_tabs();
        }
        while let Ok(news) = self.news.try_recv() {
            match news {
                News::Log(style, text, detail) => {
                    let lines: Vec<&str> = text.split('\n').collect();
                    for (number, line) in lines.iter().enumerate() {
                        let last = number + 1 == lines.len();
                        self.add_log(style, line, if last { detail.trim() } else { "" });
                    }
                }
                News::Told(told) => {
                    let console = self.log.last().map_or((0, 0), |(.., range)| *range);
                    let story = self.add_told(&told);
                    self.parts.push(Part::Told(told, story, console));
                }
                News::Stage(text) => self.stage(&text),
                News::Panel(panel) => self.show_panel(*panel),
                News::Facts(known) => self.show_facts(known),
                News::Save(done) => {
                    self.save();
                    let _ = done.send(());
                }
            }
        }
    }

    fn add_log(&mut self, style: Style, text: &str, detail: &str) {
        let (text, detail) = (clean(text), clean(detail));
        let range = self.write_log(style, &text, &detail);
        self.log.push((style, text, detail, range));
    }

    fn write_log(&self, style: Style, text: &str, detail: &str) -> Range {
        let faint = self.colors.in_console(Style::Dim);
        let gap = if detail.is_empty() { "" } else { "  " };
        self.console.add_line(&[(self.colors.in_console(style), text), (faint, gap), (faint, detail)])
    }

    /// Adds something to the story that he does not say.
    fn stage(&mut self, text: &str) {
        let (time, text) = (win::clock(), clean(&text.replace('\n', " ")));
        self.write_stage(&time, &text);
        self.parts.push(Part::Stage(time, text));
    }

    fn write_stage(&self, time: &str, text: &str) {
        let ink = Ink { font: (STORY_FONT, STAGE_SIZE), italic: true, ..self.time_ink() };
        self.story.add_line(&[(self.time_ink(), &margin(time, "")), (ink, text)]);
    }

    fn time_ink(&self) -> Ink {
        let color = self.colors.faint;
        Ink { font: (FONT, FONT_SIZE - 0.5), color, paper: None, bold: false, italic: false }
    }

    fn add_told(&self, told: &Told) -> Range {
        let urgent = told.style == Style::Urgent;
        let faint = self.time_ink();
        let color = if urgent { self.colors.urgent } else { self.colors.ink };
        let ink = Ink { font: (STORY_FONT, STORY_SIZE), color, bold: urgent, ..faint };
        let bar = Ink { font: faint.font, ..ink };
        let (time, words) = (margin(&told.time, ""), clean(&told.words));
        match &told.by {
            None => self.story.add_line(&[(faint, &time), (ink, &words), (faint, "  (a test)")]),
            Some(_) if urgent => self.story.add_line(&[(bar, &margin(&told.time, "▌")), (ink, &words)]),
            Some(_) => self.story.add_line(&[(faint, &time), (ink, &words)]),
        }
    }

    fn show_panel(&mut self, panel: Panel) {
        let before = std::mem::replace(&mut self.panel, panel);
        let panel = &self.panel;
        let status = if panel.connected { "● Connected" } else { "○ Waiting for the game" };
        self.status
            .set_text(&format!("{status}{}", if panel.recording { ", recording a problem (R)" } else { "" }));
        self.report.set_text(if panel.recording { "Finish recording (R)" } else { REPORT });
        let volume = match panel.volume {
            0 => "Silent".into(),
            volume => format!("Volume {volume}%"),
        };
        self.volume_text.set_text(&volume);
        self.volume.set_position(panel.volume.into());
        let choice = if panel.choice == Some("voice") { "Voice" } else { "Language" };
        self.language.set_text(&format!("{choice}: {} (V)", panel.voice));
        if !self.filter.has_focus() {
            self.filter.set_text(&panel.filter);
        }
        if let Some(update) = &panel.update {
            self.version.text.set_text(&update.text);
            self.version.button.set_text(update.press.unwrap_or_default());
            self.version.other.iter().for_each(|other| other.set_text(update.instead.unwrap_or_default()));
        }
        self.problem.text.set_text(panel.problem.as_deref().unwrap_or_default());
        self.question.text.set_text(panel.passphrase.as_deref().unwrap_or_default());

        self.alerts.set_rows(panel.rows.len());
        for (number, row) in panel.rows.iter().enumerate() {
            if before.rows.len() != panel.rows.len() || before.rows[number] != *row {
                self.alerts.set_cell(number, 0, &row.title);
                self.alerts.set_cell(number, 1, &state_of(row));
                self.alerts.set_cell(number, 2, row.last.as_ref().map_or("", |last| &last.time));
                self.alerts.set_cell(number, 3, "Edit"); // read out instead of the cog
            }
            self.alerts.set_checked(number, row.on);
        }
        self.show_packages(&before.packages);
        self.show_settings();
        let panel = &self.panel;
        let asks = before.passphrase.is_none() && panel.passphrase.is_some();
        self.color_status();
        self.color_rows();
        self.show_about();
        self.show_detail();
        self.lay_out();
        // Not while the player is typing something else: that would end up in here.
        if let Some(field) = self.question.field.filter(|_| asks && !self.filter.has_focus()) {
            field.focus();
        }
    }

    /// Both say what they mean in words, too.
    fn color_status(&self) {
        let on_desk = self.look_on(self.colors.desk);
        let status = if self.panel.connected { self.colors.good } else { self.colors.warn };
        let volume = if self.panel.volume == 0 { self.colors.warn } else { self.colors.ink };
        self.status.set_look(Look { ink: status, ..on_desk });
        self.volume_text.set_look(Look { ink: volume, ..on_desk });
    }

    fn color_rows(&self) {
        for (number, row) in self.panel.rows.iter().enumerate() {
            let color = match &row.last {
                _ if !row.on => Some(self.colors.faint),
                _ if !row.blocked.is_empty() => Some(self.colors.warn),
                Some(last) if row.speaking => Some(self.colors.on_paper(last.style)),
                _ => None,
            };
            self.alerts.set_row_color(number, color);
        }
    }

    /// What the chosen alert is for, below the list.
    fn show_about(&self) {
        let row = self.alerts.row().and_then(|row| self.panel.rows.get(row));
        let text = match row {
            Some(row) if row.blocked.is_empty() => row.about.clone(),
            Some(row) => format!("{} Blocked: [{}].", row.about, row.blocked.join("], [")),
            None => "Click an alert to see what it is for.".into(),
        };
        self.about.set_text(&text);
    }

    fn show_facts(&mut self, known: Vec<Known>) {
        self.facts.set_rows(known.len());
        for (row, fact) in known.iter().enumerate() {
            if self.known.get(row) != Some(fact) {
                self.facts.set_cell(row, 0, &fact.name);
                self.facts.set_cell(row, 1, fact.value.as_deref().unwrap_or("unknown"));
                self.facts.set_cell(row, 2, &fact.about.replace('`', ""));
            }
        }
        self.known = known;
        self.color_facts();
    }

    fn color_facts(&self) {
        for (row, fact) in self.known.iter().enumerate() {
            self.facts.set_row_color(row, fact.value.is_none().then_some(self.colors.faint));
        }
    }

    /// The settings of the chosen alert, and the chosen one of them in the field. What the player is
    /// typing there stays, unless it is for something else now.
    fn show_settings(&mut self) {
        let row = self.alerts.row().and_then(|row| self.panel.rows.get(row));
        let new = row.map(|row| (row.id.clone(), row.settings.clone()));
        if new != self.listed {
            let (id, all) = new.clone().unwrap_or_default();
            let same = |(old, before): &(String, Arc<Vec<Setting>>)| *old == id && before.len() == all.len();
            let same = self.listed.as_ref().map_or(false, same);
            self.settings.set_rows(all.len());
            for (number, setting) in all.iter().enumerate() {
                let changed = setting.value != setting.default;
                let shown = |value: &str| changes::shown(&setting.key, value);
                let default =
                    if changed { format!("instead of {}", shown(&setting.default)) } else { String::new() };
                // The name of a rule is only in its first line.
                let first = number == 0 || all[number - 1].rule != setting.rule;
                let title = if first { setting.title.as_str() } else { "" };
                let cells = [title, &setting.label, &shown(&setting.value), &default];
                cells.iter().enumerate().for_each(|(at, text)| self.settings.set_cell(number, at, text));
            }
            if !same && !all.is_empty() {
                self.settings.choose_row(0);
            }
            self.listed = new;
            self.color_settings();
        }
        let chosen = self.listed.as_ref().and_then(|(id, all)| Some((id, all.get(self.settings.row()?)?)));
        let edited = chosen.map(|(id, setting)| (id.clone(), setting.clone()));
        if edited != self.edited {
            let value = edited.as_ref().map_or("", |(_, setting)| &setting.value);
            self.edit_field.set_text(value);
            self.mistake = None;
            self.edited = edited;
        }
        self.show_edited();
    }

    /// What the field is for, or why it does not take what is in it.
    fn show_edited(&self) {
        let title = self.edited.as_ref().map(|(_, setting)| format!("{}: {}", setting.title, setting.label));
        let color = if self.mistake.is_some() { self.colors.warn } else { self.colors.ink };
        self.edit_text.set_look(Look { ink: color, ..self.look_on(self.colors.paper) });
        self.edit_title.set_look(self.look_on(self.colors.paper));
        self.edit_title.set_text(&title.unwrap_or_default());
        self.edit_text.set_text(&self.explanation(true));
    }

    /// All about the chosen setting. If there is little room, without what its rule is for.
    fn explanation(&self, all: bool) -> String {
        match (&self.edited, &self.mistake) {
            (Some(_), Some(mistake)) => mistake.clone(),
            (Some((_, Setting { key, about, note, default, .. })), None) => {
                let about = if all && !about.is_empty() { format!("{about}\n\n") } else { String::new() };
                format!("{about}{note} Default: {}.", changes::shown(key, default)).trim_start().into()
            }
            (None, _) => "Choose an alert above to edit it.".into(),
        }
    }

    /// What the player changed stands out. The last column says it in words.
    fn color_settings(&self) {
        for (number, setting) in self.listed.iter().flat_map(|(_, all)| all.iter()).enumerate() {
            let changed = setting.value != setting.default;
            self.settings.set_row_color(number, changed.then_some(self.colors.good));
        }
    }

    fn show_tab(&mut self, tab: Tab) {
        self.tab = tab;
        if tab == Tab::Edit {
            self.choose_alert();
        }
        if tab == Tab::Packages {
            self.hint = None; // found
        }
        self.folded = false;
        self.change_tabs();
        self.lay_out();
        self.shown_tab().focus();
    }

    /// What is below the tabs.
    fn shown_tab(&self) -> Control {
        match self.tab {
            Tab::Console => self.console,
            Tab::Facts => self.facts,
            Tab::Packages => self.packages,
            Tab::Edit => self.settings,
        }
    }

    fn show_packages(&self, before: &[crate::store::Row]) {
        let rows = &self.panel.packages;
        self.packages.set_rows(rows.len());
        for (number, row) in rows.iter().enumerate() {
            if before.get(number) != Some(row) {
                self.packages.set_cell(number, 0, &row.title);
                self.packages.set_cell(number, 1, &row.state);
                self.packages.set_cell(number, 2, &row.about);
            }
            self.packages.set_checked(number, row.installed || row.busy);
        }
        self.store.set_text(&self.panel.store);
        self.color_packages();
    }

    fn color_packages(&self) {
        for (number, row) in self.panel.packages.iter().enumerate() {
            let color = match row.update {
                true => Some(self.colors.warn),
                false => (!row.installed && !row.can_get).then_some(self.colors.faint),
            };
            self.packages.set_row_color(number, color);
        }
    }

    /// The one that is shown is bold and raised. All buttons in there go with what is below them.
    fn change_tabs(&self) {
        let colors = &self.colors;
        let (paper, usual) = match self.tab != Tab::Console {
            true => (colors.paper, self.look_on(colors.paper)),
            false => {
                let (ink, faint, chosen) = (colors.console_ink, colors.console_faint, colors.console_chosen);
                let look = self.look_on(colors.console);
                (colors.console, Look { ink, faint, chosen, border: chosen, ..look })
            }
        };
        let flat = Look { paper, border: paper, ink: usual.faint, ..usual };
        // In the few colors of high contrast, only a border can show it.
        let chosen = Look { paper: usual.chosen, border: usual.border, ..usual };
        let (back, front) = colors.version; // as the bar that offers a new version
        let tabs = [
            (self.console_tab, Tab::Console),
            (self.facts_tab, Tab::Facts),
            (self.packages_tab, Tab::Packages),
            (self.edit_tab, Tab::Edit),
        ];
        for (tab, which) in tabs {
            let shown = which == self.tab && !self.folded;
            let hint = which == Tab::Packages && self.hint.is_some() && !shown;
            tab.set_look(match (shown, hint) {
                (true, _) => chosen,
                (_, true) => Look { paper: back, ink: front, faint: front, border: front, ..usual },
                _ => flat,
            });
            if let Some(fonts) = &self.fonts {
                tab.set_font(if shown || hint { fonts.bold } else { fonts.normal });
            }
        }
        for button in [self.copy, self.report, self.update_packages, self.all_default, self.fold] {
            button.set_look(Look { paper, ..usual });
        }
        self.store.set_look(Look { paper, ink: usual.faint, ..usual });
    }

    // ------------------------------------------------------------ the chosen line

    /// What he said at this place on a page.
    fn part_at(&self, page: Control, place: i32) -> Option<usize> {
        let is_story = page == self.story;
        self.parts.iter().position(|part| match part {
            Part::Told(_, story, console) => {
                let (start, end) = if is_story { *story } else { *console };
                (start..=end).contains(&place)
            }
            Part::Stage(..) => false,
        })
    }

    /// Shows more about a line of the story, and marks it there and in the console. `from` is
    /// where the player clicked: that must not move.
    fn choose(&mut self, part: Option<usize>, from: Control) {
        if part == self.chosen || (part.is_none() && from == self.console) {
            return;
        }
        self.mark(None, None);
        self.chosen = part;
        self.mark(Some(self.colors.chosen), Some(self.colors.console_chosen));
        self.show_detail();
        self.lay_out();
        if let Some(Part::Told(_, story, console)) = part.map(|part| &self.parts[part]) {
            if from == self.story {
                self.console.reveal(*console);
            } else {
                self.story.reveal(*story);
            }
        }
    }

    fn mark(&self, paper: Option<Color>, console_paper: Option<Color>) {
        if let Some(Part::Told(told, story, console)) = self.chosen.map(|chosen| &self.parts[chosen]) {
            let usual = self.colors.in_console(told.style).paper.filter(|_| told.by.is_some());
            self.story.mark(*story, paper);
            self.console.mark(*console, console_paper.or(usual));
        }
    }

    fn show_detail(&self) {
        if let Some(Part::Told(told, ..)) = self.chosen.map(|chosen| &self.parts[chosen]) {
            let what = match &told.by {
                Some(((_, rule), title)) => format!("{title}  [{rule}]"),
                None => "A test".into(),
            };
            self.detail.set_text(&format!("{what}  {}\n{}", told.time, told.file));
            let blocked = told.by.as_ref().map_or(false, |(name, _)| self.is_blocked(name));
            self.block.set_text(if blocked { "Let it speak again" } else { "Block this" });
        }
    }

    fn is_blocked(&self, (alert, rule): &Name) -> bool {
        self.panel.rows.iter().any(|row| row.id == *alert && row.blocked.contains(rule))
    }

    fn play_again(&self) {
        if let Some(Part::Told(told, ..)) = self.chosen.map(|chosen| &self.parts[chosen]) {
            self.order(Order::Again(told.file.clone(), told.words.clone()));
        }
    }

    fn block_chosen(&self) {
        if let Some(Part::Told(Told { by: Some((name, _)), .. }, ..)) =
            self.chosen.map(|chosen| &self.parts[chosen])
        {
            self.order(match self.is_blocked(name) {
                true => Order::Unblock(name.clone()),
                false => Order::Block(name.clone()),
            });
        }
    }

    // ------------------------------------------------------------ how it looks

    /// Buttons and lists get fonts of the right size for this screen. Pages only need to know
    /// how large their text is compared to normal.
    fn change_fonts(&mut self) {
        self.dpi = controls::dpi();
        let zoom = f64::from(ZOOMS[self.zoom]) / 100.0;
        let fonts = Fonts {
            normal: controls::font(FONT, FONT_SIZE * zoom, false),
            bold: controls::font(FONT, FONT_SIZE * zoom, true),
            story: controls::font(STORY_FONT, 14.0 * zoom, false),
            icons: controls::font(ICONS, 12.0 * zoom, false),
        };
        for control in self.controls() {
            if control != self.story && control != self.console {
                control.set_font(fonts.normal);
            }
        }
        self.status.set_font(fonts.bold);
        self.edit_title.set_font(fonts.bold);
        self.theme.set_font(fonts.icons);
        self.story_title.set_font(fonts.story);
        self.alerts_title.set_font(fonts.story);
        self.whats_new.title.set_font(fonts.story);
        for bar in [&self.version, &self.problem] {
            bar.text.set_font(fonts.bold);
        }
        controls::set_key_font(fonts.normal);
        controls::set_icon_font(fonts.icons);
        let high = fonts.normal.measure("X", 1000).1 + 9 * self.dpi / 96;
        [self.alerts, self.facts, self.packages, self.settings]
            .iter()
            .for_each(|list| list.set_row_height(high));
        self.zoomed = false; // the pages follow once they have a size
        if let Some(old) = self.fonts.replace(fonts) {
            [old.normal, old.bold, old.story, old.icons].into_iter().for_each(Font::delete);
        }
        self.change_tabs();
    }

    /// Some versions of Windows know the resolution of the screen for pages, and others think that
    /// it is the one of the main screen. A word that we know tells which.
    fn change_zoom(&self) {
        let zoom = ZOOMS[self.zoom];
        let set = |zoom: i32| [self.story, self.console].iter().for_each(|page| page.set_zoom(zoom));
        set(zoom);
        let (word, start) = (&WELCOME[..WELCOME.find(' ').unwrap_or(0)], margin("00:00", "").len() as i32);
        let font = controls::font(STORY_FONT, STAGE_SIZE * f64::from(zoom) / 100.0, false);
        let expected = f64::from(font.measure(word, 10_000).0);
        font.delete();
        let found = self.story.place_of(start + word.len() as i32).0 - self.story.place_of(start).0;
        let factor = expected / f64::from(found.max(1));
        if found > 0 && !(0.85..1.15).contains(&factor) {
            set((f64::from(zoom) * factor) as i32);
        }
    }

    /// How something looks on this paper.
    fn look_on(&self, paper: Color) -> Look {
        let Colors { ink, faint, border, accent, chosen, .. } = self.colors;
        Look { paper, ink, faint, border, behind: paper, accent, chosen }
    }

    fn change_colors(&mut self) {
        self.colors = Colors::new(self.light);
        let Colors { desk, button, paper, accent, ink, faint, chosen, console, console_ink, .. } =
            self.colors;
        let dark = !self.light && !controls::high_contrast();
        controls::set_dark(dark);
        let (on_desk, on_paper, on_chosen) = (self.look_on(desk), self.look_on(paper), self.look_on(chosen));
        for control in self.controls() {
            control.set_look(on_paper);
        }
        self.window.set_look(on_desk);
        self.window.color_title((!controls::high_contrast()).then_some((desk, ink)));
        for control in [self.volume, self.filter_label] {
            control.set_look(on_desk);
        }
        for control in [self.language, self.updates, self.theme] {
            control.set_look(Look { paper: button, ..on_desk });
        }
        for control in
            [self.test, self.block_last, self.unblock_all, self.unblock, self.edit_save, self.edit_default]
        {
            control.set_look(Look { paper: button, ..on_paper });
        }
        for control in [self.again, self.block, self.close_detail] {
            control.set_look(Look { paper: button, ..on_chosen });
        }
        for control in [self.whats_new.title, self.whats_new.text, self.whats_new.edit, self.whats_new.close]
        {
            control.set_look(Look { paper: button, ..self.look_on(button) });
        }
        for control in [self.whats_new.edit, self.whats_new.close] {
            control.set_look(Look { paper, ..self.look_on(button) });
        }
        self.whats_new.card.set_look(Look { behind: paper, border: accent, ..self.look_on(button) });
        self.detail.set_look(on_chosen);
        self.about.set_look(Look { ink: faint, ..on_paper });
        for (bar, (back, front)) in [
            (&self.version, self.colors.version),
            (&self.problem, self.colors.problem),
            (&self.question, self.colors.question),
        ] {
            bar.text.set_look(Look { ink: front, ..self.look_on(back) });
            for control in bar.other.into_iter().chain([bar.button]) {
                control.set_look(Look { paper: button, ..self.look_on(back) });
            }
        }
        self.console.set_look(Look { ink: console_ink, ..self.look_on(console) });
        self.console.darken(!controls::high_contrast());
        for control in [self.story, self.alerts, self.facts, self.packages, self.settings] {
            control.darken(dark);
        }
        self.theme.set_text(if self.light { MOON } else { SUN });
        self.color_status();
        self.change_tabs();
        self.color_rows();
        self.color_facts();
        self.color_packages();
        self.color_settings();
        self.show_edited();
        self.write_again();
    }

    /// Writes both pages anew, in other colors.
    fn write_again(&mut self) {
        self.story.clear();
        self.console.clear();
        self.story.set_style(STORY_FONT, STORY_SIZE, 50.0, 4.0, 1.1);
        self.console.set_style(CONSOLE_FONT, CONSOLE_SIZE, 20.0, 0.5, 1.05);
        let mut moved = Vec::new();
        for line in 0..self.log.len() {
            let (style, text, detail, before) = &self.log[line];
            let range = self.write_log(*style, text, detail);
            moved.push((*before, range));
            self.log[line].3 = range;
        }
        for number in 0..self.parts.len() {
            match &self.parts[number] {
                Part::Stage(time, text) => self.write_stage(time, text),
                Part::Told(told, ..) => {
                    let range = self.add_told(told);
                    if let Part::Told(_, story, console) = &mut self.parts[number] {
                        *story = range;
                        *console = moved
                            .iter()
                            .find(|(before, _)| before == console)
                            .map_or(*console, |(_, now)| *now);
                    }
                }
            }
        }
        self.mark(Some(self.colors.chosen), Some(self.colors.console_chosen));
    }

    /// Everything in the window, so that nothing is forgotten.
    fn controls(&self) -> Vec<Control> {
        let mut all = vec![
            self.whats_new.title,
            self.whats_new.text,
            self.whats_new.edit,
            self.whats_new.close,
            self.whats_new.card,
            self.status,
            self.volume_text,
            self.volume,
            self.filter_label,
            self.filter,
            self.language,
            self.updates,
            self.theme,
            self.test,
            self.block_last,
            self.unblock_all,
            self.story_title,
            self.story,
            self.detail,
            self.again,
            self.block,
            self.close_detail,
            self.alerts_title,
            self.alerts,
            self.about,
            self.unblock,
            self.console_tab,
            self.facts_tab,
            self.packages_tab,
            self.edit_tab,
            self.report,
            self.copy,
            self.update_packages,
            self.all_default,
            self.fold,
            self.console,
            self.facts,
            self.store,
            self.packages,
            self.settings,
            self.edit_title,
            self.edit_text,
            self.edit_field,
            self.edit_save,
            self.edit_default,
        ];
        for bar in [&self.version, &self.problem, &self.question] {
            all.extend([bar.text, bar.button]);
            all.extend(bar.field);
            all.extend(bar.other);
        }
        all
    }

    /// Gives everything its place, and hides what there is no reason for right now.
    fn lay_out(&mut self) {
        let (width, height) = self.window.size();
        let fonts = match &self.fonts {
            Some(fonts) if width > 0 && height > 0 => fonts, // it can also be minimized
            _ => return,
        };
        let dpi = controls::dpi();
        controls::set_smallest(SMALLEST.0 * dpi / 96, SMALLEST.1 * dpi / 96);
        let unit = |size: i32| size * dpi / 96;
        let (gap, edge, pad) = (unit(8), unit(16), unit(14)); // between things, around all, in a card
        let line = fonts.normal.measure("X", width).1;
        let high = line + unit(14); // of a button
        let button = |control: Control| fonts.bold.label(&control.text()) + unit(24);
        let label = |control: Control, font: Font| font.label(&control.text()) + unit(4);
        let mut places: Vec<(Control, Rect)> = Vec::new();
        let mut areas = Vec::new();
        let at = |left: i32, top: i32, width: i32, height: i32| Rect {
            left,
            top,
            right: left + width.max(0),
            bottom: top + height.max(0),
        };
        let Colors { paper, border, frame, accent, .. } = self.colors;
        let card = |place: Rect, color: Color| Area { place, color, border, field: None, accent };
        // A field is only its text. This is the frame around it, and where it goes in there.
        let framed = |field: Control, place: Rect, on: bool| {
            let border = if on { accent } else { frame };
            let area = Area { place, color: paper, border, field: Some(field), accent };
            let Rect { left, top, right, bottom } = place;
            (area, at(left + gap, top + (bottom - top - line) / 2, right - left - 2 * gap, line))
        };
        let inside = width - 2 * edge;

        // How it goes and how it sounds, and at the other end how it looks. What does not fit
        // continues in the next row.
        let (mut x, mut y) = (edge, unit(12));
        let volume = fonts.normal.measure("Volume 100%", width).0 + unit(4);
        let wide_field = unit(130);
        let mut groups = vec![
            vec![(self.status, label(self.status, fonts.bold) + gap, line)],
            vec![(self.volume_text, volume, line), (self.volume, unit(110), high)],
            vec![
                (self.filter_label, label(self.filter_label, fonts.normal) + gap, high),
                (self.filter, wide_field, high),
            ],
        ];
        let sounds = groups.len();
        if self.panel.choice.is_some() {
            groups.push(vec![(self.language, button(self.language), high)]);
        }
        let on = if self.panel.updates { "On" } else { "Off" };
        let long = format!("Watch for updates: {on} (W)");
        groups.push(vec![(self.updates, fonts.bold.label(&long) + unit(24), high)]);
        if !controls::high_contrast() {
            groups.push(vec![(self.theme, fonts.icons.label(&self.theme.text()) + unit(24), high)]);
        }
        let size_of = |group: &[(Control, i32, i32)]| group.iter().map(|(_, wide, _)| wide).sum::<i32>();
        let total_of = |groups: &[Vec<(Control, i32, i32)>]| {
            groups.iter().map(|group| size_of(group) + 2 * gap).sum::<i32>() - 2 * gap
        };
        let mut text = long;
        if total_of(&groups) > inside {
            text = format!("Updates: {on} (W)");
            let updates = groups.iter_mut().flatten().find(|(control, ..)| *control == self.updates);
            updates.into_iter().for_each(|entry| entry.1 = fonts.bold.label(&text) + unit(24));
        }
        if self.updates.text() != text {
            self.updates.set_text(&text);
        }
        let total = total_of(&groups);
        for (number, group) in groups.iter().enumerate() {
            if number == sounds && total <= inside {
                x = width - edge - groups[sounds..].iter().map(|group| size_of(group) + gap).sum::<i32>()
                    + gap;
            }
            if x > edge && x + size_of(group) > width - edge {
                x = edge;
                y += high + gap;
            }
            for &(control, wide, tall) in group {
                let place = at(x, y + (high - tall) / 2, wide, tall);
                if control == self.filter {
                    let (area, inner) = framed(control, place, !self.panel.filter.is_empty());
                    areas.push(area);
                    places.push((control, inner));
                } else {
                    places.push((control, place));
                }
                x += wide;
            }
            x += if number < sounds { 2 * gap } else { gap };
        }
        y += high + unit(12);

        // What the player should know or do.
        let problem = self.panel.problem.is_some() && self.panel.problem != self.dismissed;
        for (bar, shown, color, font) in [
            (&self.question, self.panel.passphrase.is_some(), self.colors.question.0, fonts.normal),
            (&self.problem, problem, self.colors.problem.0, fonts.bold),
            (&self.version, self.panel.update.is_some(), self.colors.version.0, fonts.bold),
        ] {
            if !shown {
                continue;
            }
            let buttons = [Some(bar.button), bar.other].into_iter().flatten();
            let buttons: Vec<Control> = buttons.filter(|button| !button.text().is_empty()).collect();
            let field = bar.field.map_or(0, |_| unit(220) + gap);
            let taken = field + buttons.iter().map(|&control| button(control) + gap).sum::<i32>();
            // Next to each other, or the buttons below the text.
            let space = inside - 2 * pad - taken;
            let fits = space >= 12 * line;
            let space = if fits { space - gap } else { inside - 2 * pad };
            let text = font.measure(&bar.text.text(), space).1;
            let tall = if fits { text.max(high) } else { text + gap + high } + 2 * gap;
            areas.push(Area { border: color, ..card(at(edge, y, inside, tall), color) });
            let top = if fits { y + (tall - text) / 2 } else { y + gap };
            places.push((bar.text, at(edge + pad, top, space, text)));
            let top = if fits { y + (tall - high) / 2 } else { y + 2 * gap + text };
            let mut x = if fits { width - edge - pad - taken + gap } else { edge + pad };
            if let Some(control) = bar.field {
                let (area, inner) = framed(control, at(x, top, field - gap, high), false);
                areas.push(area);
                places.push((control, inner));
                x += field;
            }
            for control in buttons {
                places.push((control, at(x, top, button(control), high)));
                x += button(control) + gap;
            }
            y += tall + gap;
        }

        // Two cards next to each other, each with its name and what can be done with all of it.
        let folded = high + 2 * gap;
        let mut below = if self.folded { folded } else { ((height - y) * 30 / 100).max(folded + unit(80)) };
        // An alert to edit has all about the chosen setting next to the list, or below it if there is
        // not enough room. That needs more height, but some of the alerts always stay.
        let slim = unit(5); // between a card and what fills it
        let columns = self.setting_widths(fonts, width);
        let list = columns.iter().sum::<i32>() + 2 * slim + unit(18); // with its scroll bar
        let beside = inside - list - 2 * pad >= 19 * line;
        let note = if beside { inside - list - 2 * pad } else { inside - 2 * pad };
        if self.tab == Tab::Edit && !self.folded {
            let row = line + unit(9);
            let most = height - y - (3 * high + 4 * gap + if beside { 2 * row } else { row });
            let tall = |text: &str| fonts.normal.measure(text, note).1;
            let (all, title) = (self.explanation(true), fonts.bold.measure(&self.edit_title.text(), note).1);
            let needed = |text: &str| match beside {
                true => folded + title + tall(text) + high + 4 * gap,
                false => folded + 3 * row + tall(text) + high + 4 * gap,
            };
            let text = if needed(&all) <= most { all } else { self.explanation(false) };
            self.edit_text.set_text(&text);
            below = below.max(needed(&text)).min(most.max(folded + unit(80)));
        }
        let end = height - edge - below - gap;
        let left = (inside - gap) * 57 / 100;
        let right = inside - gap - left;
        let second = edge + left + gap;
        let blocked = self.panel.rows.iter().any(|row| !row.blocked.is_empty());
        areas.push(card(at(edge, y, left, end - y), paper));
        areas.push(card(at(second, y, right, end - y), paper));
        let mut head = |title: Control, buttons: &[Control], from: i32, wide: i32| {
            let name = label(title, fonts.story);
            let taken: i32 = buttons.iter().map(|&control| button(control) + gap).sum();
            let fits = name + taken + 2 * pad <= wide;
            places.push((title, at(from + pad, y + gap, name.min(wide - 2 * pad), high)));
            let mut x = if fits { from + wide - pad - taken + gap } else { from + pad };
            let top = if fits { y + gap } else { y + 2 * gap + high };
            for &control in buttons {
                places.push((control, at(x, top, button(control).min(from + wide - pad - x), high)));
                x += button(control) + gap;
            }
            let under = if buttons.is_empty() { y + gap } else { top };
            under + high + unit(6)
        };
        let story_top = head(self.story_title, &[self.test, self.block_last], edge, left);
        let unblock_all = [self.unblock_all];
        let list_top = head(self.alerts_title, &unblock_all[..blocked as usize], second, right);

        let mut story_end = end - unit(6);
        if let Some(Part::Told(told, ..)) = self.chosen.map(|chosen| &self.parts[chosen]) {
            let mut buttons = vec![self.again];
            if told.by.is_some() {
                buttons.push(self.block);
            }
            buttons.push(self.close_detail);
            let taken: i32 = buttons.iter().map(|&control| button(control) + gap).sum();
            let text = fonts.normal.measure(&self.detail.text(), width);
            let (from, wide) = (edge + gap, left - 2 * gap);
            // Next to each other, or the buttons below the text.
            let fits = text.0 + taken + 2 * gap <= wide;
            let tall = if fits { text.1.max(high) } else { text.1 + gap + high } + 2 * gap;
            story_end = end - gap - tall;
            let color = self.colors.chosen;
            areas.push(Area { border: color, ..card(at(from, story_end, wide, tall), color) });
            let space = if fits { wide - taken - 2 * gap } else { wide - 2 * gap };
            let top = if fits { story_end + (tall - text.1) / 2 } else { story_end + gap };
            places.push((self.detail, at(from + gap, top, space, text.1)));
            let top = if fits { story_end + (tall - high) / 2 } else { story_end + 2 * gap + text.1 };
            let mut x = if fits { from + wide - taken } else { from + gap };
            for control in buttons {
                places.push((control, at(x, top, button(control), high)));
                x += button(control) + gap;
            }
            story_end -= gap;
        }
        places.push((self.story, at(edge + slim, story_top, left - 2 * slim, story_end - story_top)));

        let row = self.alerts.row().and_then(|row| self.panel.rows.get(row));
        let can_unblock = row.map_or(false, |row| !row.blocked.is_empty());
        let press = if can_unblock { button(self.unblock) + gap } else { 0 };
        let space = right - 2 * pad - press;
        let about = fonts.normal.measure(&self.about.text(), space).1.max(2 * line);
        let about_top = end - gap - about;
        places.push((self.alerts, at(second + slim, list_top, right - 2 * slim, about_top - gap - list_top)));
        places.push((self.about, at(second + pad, about_top, space, about)));
        if can_unblock {
            places.push((self.unblock, at(second + pad + space + gap, about_top, press - gap, high)));
        }

        // The console, or only its tabs.
        y = end + gap;
        let color = if self.tab != Tab::Console { paper } else { self.colors.console };
        areas.push(card(at(edge, y, inside, below), color));
        // Shorter names if there is not enough room for all of them.
        let long = [
            (self.facts_tab, "Known right now (I)"),
            (self.edit_tab, "Edit alerts (E)"),
            (self.fold, if self.folded { "Show console" } else { "Hide console" }),
        ];
        let short = ["Known (I)", "Edit (E)", if self.folded { "Show" } else { "Hide" }];
        let others = button(self.console_tab) + button(self.packages_tab);
        let needed = long.iter().map(|(_, text)| fonts.bold.label(text) + unit(24)).sum::<i32>() + others;
        let fits = needed + 3 * unit(4) + 3 * gap <= inside;
        for ((control, long), short) in long.into_iter().zip(short) {
            control.set_text(if fits { long } else { short });
        }
        let mut x = edge + gap;
        for tab in [self.console_tab, self.facts_tab, self.packages_tab, self.edit_tab] {
            places.push((tab, at(x, y + gap, button(tab), high)));
            x += button(tab) + unit(4);
        }
        let fold = button(self.fold);
        let last = width - edge - gap - fold;
        if last >= x {
            places.push((self.fold, at(last, y + gap, fold, high))); // or a click on a tab
        }
        let updates = self.panel.packages.iter().any(|row| row.update && row.can_get);
        let changed = self.listed.iter().flat_map(|(_, all)| all.iter()).any(|s| s.value != s.default);
        let buttons = match self.tab {
            Tab::Console | Tab::Facts => vec![self.copy, self.report],
            Tab::Edit if changed => vec![self.all_default],
            Tab::Packages if updates && last - gap - button(self.update_packages) >= x => {
                vec![self.update_packages]
            }
            Tab::Packages | Tab::Edit => Vec::new(),
        };
        // From the right, as far as there is room. There are other ways to do the same.
        let mut left = last;
        for control in buttons {
            left -= gap + button(control);
            if left < x {
                break;
            }
            places.push((control, at(left, y + gap, button(control), high)));
        }
        if !self.folded {
            let mut top = y + 2 * gap + high;
            if self.tab == Tab::Packages {
                places.push((self.store, at(edge + pad, top, inside - 2 * pad, high)));
                top += high + gap;
            }
            let mut end = y + below - unit(6);
            let mut wide = inside - 2 * slim;
            if self.tab == Tab::Edit {
                let (save, default) = (button(self.edit_save), button(self.edit_default));
                let text = fonts.normal.measure(&self.edit_text.text(), note).1.max(line);
                let mut x = edge + inside - pad - note;
                let mut row = end - high - gap;
                if beside {
                    wide = list;
                    let title = fonts.bold.measure(&self.edit_title.text(), note).1;
                    places.push((self.edit_title, at(x, top, note, title)));
                    let start = top + title + gap;
                    places.push((self.edit_text, at(x, start, note, text.min(row - gap - start))));
                    row = row.min(start + text + gap);
                } else {
                    end = row - 2 * gap - text;
                    places.push((self.edit_text, at(x, end + gap, note, text)));
                }
                if self.edited.is_some() {
                    let mut field = unit(150);
                    if !beside {
                        let last = x + note - save - default - field - 2 * gap;
                        places.push((self.edit_title, at(x, row + (high - line) / 2, last - gap - x, line)));
                        x = last;
                    }
                    field = field.min(note - save - default - 2 * gap);
                    let (area, inner) = framed(self.edit_field, at(x, row, field, high), false);
                    areas.push(area);
                    places.push((self.edit_field, inner));
                    x += field + gap;
                    places.push((self.edit_save, at(x, row, save, high)));
                    places.push((self.edit_default, at(x + save + gap, row, default, high)));
                }
            }
            places.push((self.shown_tab(), at(edge + slim, top, wide, end - top)));
        }

        // Above everything else, in the middle.
        if self.whats_new.shown {
            let WhatsNew { title, text, edit, close, card, .. } = self.whats_new;
            let pad = unit(20);
            let wide = (28 * line).min(inside - 2 * gap);
            let space = wide - 2 * pad;
            let (name, words) =
                (fonts.story.measure(&title.text(), space).1, fonts.normal.measure(&text.text(), space).1);
            let tall = name + words + high + 2 * pad + 2 * gap + unit(6);
            let (left, mut top) = ((width - wide) / 2, ((height - tall) / 2).max(gap));
            places.push((card, at(left, top, wide, tall)));
            top += pad;
            places.push((title, at(left + pad, top, space, name)));
            top += name + gap;
            places.push((text, at(left + pad, top, space, words)));
            top += words + gap + unit(6);
            places.push((edit, at(left + pad, top, button(edit), high)));
            places.push((close, at(left + pad + button(edit) + gap, top, button(close), high)));
        }

        let all = self.controls().into_iter().map(|control| {
            let place = places.iter().find(|(placed, _)| *placed == control).map(|(_, place)| *place);
            (control, place)
        });
        controls::arrange(&all.collect::<Vec<_>>());
        controls::set_areas(areas);

        let (story_end, console_end) = (self.story.is_at_end(), self.console.is_at_end());
        self.story.set_margin(pad - slim);
        self.console.set_margin(pad - slim);
        if !self.zoomed && self.story.size().0 > unit(100) {
            self.zoomed = true;
            self.change_zoom();
        }
        if story_end && self.chosen.is_none() {
            self.story.to_end();
        }
        if console_end && self.chosen.is_none() {
            self.console.to_end();
        }
        let titles = self.panel.rows.iter().map(|row| fonts.normal.measure(&row.title, width).0);
        let first = titles.max().unwrap_or(0) + self.alerts.switch_width() + unit(34);
        let time = fonts.normal.measure("00:00:00", width).0 + unit(18);
        let cog = fonts.normal.measure("X", width).1 + unit(22);
        let first = first.min(self.alerts.size().0 - cog);
        let space = self.alerts.size().0 - first - cog;
        let time = if space > time + unit(80) { time } else { 0 }; // the text matters more
        self.alerts.set_widths(&[first, (space - time).max(0), time, cog]);
        let name = fonts.normal.measure("power.countermeasures", width).0 + unit(30);
        let value = fonts.normal.measure("breathable atmosphere", width).0 + unit(14);
        self.facts.set_widths(&[name, value, (self.facts.size().0 - name - value).max(unit(200))]);
        let titles = self.panel.packages.iter().map(|row| fonts.normal.measure(&row.title, width).0);
        let title = titles.max().unwrap_or(0) + self.packages.switch_width() + unit(34);
        let state = fonts.normal.measure("installed, update ready: 888 MB", width).0 + unit(14);
        self.packages.set_widths(&[title, state, (self.packages.size().0 - title - state).max(unit(200))]);
        let rest: i32 = columns[..3].iter().sum();
        let [title, label, value, _] = columns;
        self.settings.set_widths(&[title, label, value, (self.settings.size().0 - rest).max(columns[3])]);
    }

    /// The columns of the settings, as wide as what is in them. The last one says what was changed.
    fn setting_widths(&self, fonts: &Fonts, width: i32) -> [i32; 4] {
        let unit = |size: i32| size * controls::dpi() / 96;
        let widest = |text: &dyn Fn(&Setting) -> String| {
            let all = self.listed.iter().flat_map(|(_, all)| all.iter());
            all.map(|setting| fonts.normal.measure(&text(setting), width).0).max().unwrap_or(0) + unit(26)
        };
        [
            widest(&|setting| setting.title.clone()),
            widest(&|setting| setting.label.clone()),
            widest(&|setting| changes::shown(&setting.key, &setting.value)),
            widest(&|setting| match setting.value == setting.default {
                true => String::new(),
                false => format!("instead of {}", changes::shown(&setting.key, &setting.default)),
            }),
        ]
    }
}

/// The time in front of a line of the story, without the seconds.
fn margin(time: &str, bar: &str) -> String {
    format!("{} {bar}\t", time.get(..5).unwrap_or(time))
}

/// What an alert did last, or why it is quiet.
fn state_of(row: &Row) -> String {
    match &row.last {
        _ if !row.on => "Off".into(),
        _ if !row.blocked.is_empty() => format!("[{}] blocked", row.blocked.join("], [")),
        Some(last) => clean(&last.text),
        None => String::new(),
    }
}

/// Names and notices come from files: they must not break a line.
fn clean(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::Trigger;

    #[test]
    fn the_place_of_the_window() {
        let place = Some((Rect { left: -1900, top: 20, right: -700, bottom: 900 }, true));
        let saved = Saved { place, zoom: 4, light: true, folded: true };
        assert_eq!(read_saved(&write_saved(&saved)), Some(saved));
        assert_eq!(read_saved("10 10 10 10 normal 2"), Some(Saved::default())); // dark, and open
        for bad in ["", "1 2 3", "1 2 3 4 full", "1 2 3 4 full 99", "a b c d full 2"] {
            assert_eq!(read_saved(bad), None, "{bad}");
        }
    }

    #[test]
    fn what_is_new_is_about_this_release() {
        assert_eq!(WHATS_NEW.0, RELEASE, "say in WHATS_NEW what this release brings");
    }

    #[test]
    fn what_a_row_says() {
        let mut row = Row { on: true, ..Row::default() };
        assert_eq!(state_of(&row), "");
        row.last = Some(Trigger { time: "21:43:10".into(), text: "Fuel.\r\n".into(), style: Style::Notice });
        assert_eq!(state_of(&row), "Fuel.");
        row.blocked = vec!["very_low".into()];
        assert_eq!(state_of(&row), "[very_low] blocked");
        row.on = false;
        assert_eq!(state_of(&row), "Off");
        assert_eq!(margin("21:43:10", "▌"), "21:43 ▌\t");
    }

    /// As WCAG measures it: from 1 to 21. Text needs 4.5.
    fn contrast(a: Color, b: Color) -> f64 {
        let part = |color: Color, shift: u32| {
            let part = f64::from(color >> shift & 0xff) / 255.0;
            if part <= 0.04045 {
                part / 12.92
            } else {
                ((part + 0.055) / 1.055).powf(2.4)
            }
        };
        let light = |color| 0.2126 * part(color, 16) + 0.7152 * part(color, 8) + 0.0722 * part(color, 0);
        let (a, b) = (light(a) + 0.05, light(b) + 0.05);
        if a > b {
            a / b
        } else {
            b / a
        }
    }

    #[test]
    fn everything_can_be_read() {
        let styles =
            [Style::Plain, Style::Dim, Style::Good, Style::Notice, Style::Warn, Style::Urgent, Style::News];
        for colors in [DARK, LIGHT] {
            let Colors { desk, button, paper, accent, ink, faint, good, warn, chosen, .. } = colors;
            let mut texts = vec![(desk, ink), (desk, faint), (desk, good), (desk, warn)];
            texts.extend([(button, ink), (button, faint), (paper, good), (paper, faint), (paper, warn)]);
            texts.extend([(chosen, ink), (chosen, faint), (chosen, good), (chosen, colors.urgent)]);
            texts.extend([(colors.console_chosen, colors.console_ink)]);
            texts.extend([colors.version, colors.problem, colors.question]);
            texts.extend(styles.map(|style| (paper, colors.on_paper(style))));
            for style in styles {
                let Ink { color, paper, .. } = colors.in_console(style);
                texts.push((paper.unwrap_or(colors.console), color));
                texts.extend(paper.is_none().then_some((colors.console_chosen, color)));
            }
            for (paper, ink) in texts {
                let found = contrast(paper, ink);
                assert!(found >= 4.5, "{ink:06x} on {paper:06x}: {found:.2}");
            }
            // Switches, the focus and the frames of fields
            for (paper, line) in [
                (paper, accent),
                (desk, accent),
                (chosen, accent),
                (desk, colors.frame),
                (paper, colors.frame),
            ] {
                let found = contrast(paper, line);
                assert!(found >= 3.0, "{line:06x} next to {paper:06x}: {found:.2}");
            }
        }
    }
}
