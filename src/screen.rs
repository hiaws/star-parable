//! What the program tells the player, and what the player wants from it. It goes one of three ways:
//!
//! - To the window, which window.rs draws. It runs in a thread of its own, so this sends it
//!   news, and takes orders from it.
//! - With --console, to a console: a log, and below it a small panel that shows how things are
//!   right now. The panel is erased before anything is logged and drawn again below it, so the
//!   log scrolls as usual.
//! - With --console and output that goes to a file, there is no panel and no color, and only the
//!   log is left.

use crate::changes::Setting;
use crate::engine::Name;
use crate::{journal, win};
use std::cell::RefCell;
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

const MIN_WIDTH: usize = 40;
const MIN_HEIGHT: usize = 10;
const MAX_TITLE: usize = 24;
const MIN_TEXT: usize = 8; // what each alert says needs this much space for two columns
const BETWEEN: &str = " │ "; // the columns

/// The keys that do something in a console. V only does if there is a choice of languages or voices.
pub fn keys(choice: Option<&str>) -> String {
    let choice = choice.map_or(String::new(), |choice| format!("V {choice}  "));
    format!("A alerts  +- volume  {choice}T test  B/U block  I facts  L log  P packages  R report")
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Style {
    Plain,
    Dim,
    Good,   // on, or a danger that is over
    Notice, // an alert that can wait
    Warn,
    Urgent,
    News, // a new version of this program
}

impl Style {
    fn code(self) -> &'static str {
        match self {
            Style::Plain => "",
            Style::Dim => "\x1b[90m",
            Style::Good => "\x1b[92m",
            Style::Notice => "\x1b[96m",
            Style::Warn => "\x1b[93m",
            Style::Urgent => "\x1b[97;41m",
            Style::News => "\x1b[30;106m",
        }
    }
}

/// Parts of a line, each with its own color.
type Line = Vec<(Style, String)>;

/// What the window gets to know.
pub enum News {
    Log(Style, String, String), // a line of the log, and a detail that stays in the background
    Told(Told),                 // what the line before was about
    Stage(String),              // not said by the narrator, but a part of the story
    Panel(Box<Panel>),
    Facts(Vec<Known>),
    Save(Sender<()>), // how the window looks, and say so: the program is about to start again
}

/// What the player wants.
#[derive(Debug, PartialEq)]
pub enum Order {
    Key(char),             // of the console. Many buttons of the window stand for one
    Instead,               // the other button of the notice about an update
    Install(PathBuf),      // the .zip of another version
    Package(String, bool), // to install, or to remove
    UpdatePackages,
    SeenPackages,
    Volume(u8),
    Language(String),                   // or a voice, by its title
    Switch(String, bool),               // a group of alerts
    SwitchRule(Name, bool),             // one of them
    Edit(Name, String, Option<String>), // a rule, what of it, and the new value or the default
    Defaults(String),                   // for all of an alert
    Again(String, String),              // a file, and what it says
    Passphrase(String),
}

/// What the narrator said.
#[derive(Clone)]
pub struct Told {
    pub time: String,
    pub words: String,
    pub style: Style,
    pub file: String,
    pub by: Option<(Name, String)>, // which rule, and its title with the one of its group. None for a test
}

/// What an alert can use, and what it is right now.
#[derive(Clone, PartialEq)]
pub struct Known {
    pub name: String,
    pub value: Option<String>,
    pub about: String,
}

/// The way to the window and back.
pub struct Link {
    pub news: Sender<News>,
    pub orders: Receiver<Order>,
    pub wake: Box<dyn Fn()>, // tells the window that there is something new
}

impl Link {
    fn send(&self, news: News) {
        let _ = self.news.send(news); // without a window, the program is about to end
        (self.wake)();
    }
}

/// When an alert last spoke, and what it said.
#[derive(Clone, PartialEq)]
pub struct Trigger {
    pub time: String,
    pub text: String,
    pub style: Style,
}

/// What the panel shows about one rule. Players know it as an alert.
#[derive(Clone, Default, PartialEq)]
pub struct RuleRow {
    pub name: String,
    pub title: String,
    pub on: bool,
}

/// What the panel shows about an alert folder. Players know it as a group of alerts.
#[derive(Clone, Default, PartialEq)]
pub struct Row {
    pub id: String,
    pub title: String,
    pub about: String,
    pub on: bool,
    pub rules: Vec<RuleRow>, // those that can speak
    pub last: Option<Trigger>,
    pub settings: Arc<Vec<Setting>>, // what the player can change in it
    pub speaking: bool,
}

impl Row {
    /// The rules that the player switched off.
    pub fn off(&self) -> impl Iterator<Item = &RuleRow> {
        self.rules.iter().filter(|rule| !rule.on)
    }

    /// Which ones are off, in short. Empty if all are on.
    pub fn off_text(&self) -> String {
        let mut off = self.off();
        match (off.next(), off.count()) {
            (None, _) => String::new(),
            (Some(rule), 0) => format!("Off: {}", rule.title),
            (Some(_), more) => format!("{} of {} alerts off", more + 1, self.rules.len()),
        }
    }
}

/// Something about an update, with the names of up to two buttons.
#[derive(Clone, Default, PartialEq)]
pub struct Notice {
    pub text: String,
    pub press: Option<&'static str>,
    pub instead: Option<&'static str>,
}

/// Everything the panel shows.
#[derive(Clone, Default, PartialEq)]
pub struct Panel {
    pub rows: Vec<Row>,
    pub connected: bool,
    pub recording: bool, // a report of a problem
    pub volume: u8,
    pub choice: Option<&'static str>, // what V changes, if it does
    pub voices: Vec<String>,          // what there is to choose
    pub voice: String,                // the chosen one
    pub updates: bool,                // whether it watches for new releases
    pub new_version: Option<String>,  // for a console
    pub update: Option<Notice>,       // for the window, which can also install it
    pub packages: Vec<crate::store::Row>,
    pub unseen: bool,               // whether there are new ones that the player has not seen
    pub store: String,              // what it is doing with packages, in a line
    pub problem: Option<String>,    // something that the player should do something about
    pub passphrase: Option<String>, // why we need one, if we do
    pub typing: Option<String>,     // a question, and what the player has typed so far
}

impl Panel {
    /// What the player has set, in short.
    fn settings(&self) -> String {
        let voice = self.choice.map_or(String::new(), |choice| format!("  {choice} {}", self.voice));
        let report = if self.recording { "RECORDING A PROBLEM, R to finish  " } else { "" };
        format!("{report}volume {}%{voice}", self.volume)
    }
}

#[derive(Default)]
struct Screen {
    window: Option<Link>,
    shown: Panel, // what the window knows
    facts: Vec<Known>,
    panel: bool,      // whether the console can show one
    lines: Vec<Line>, // what it shows right now
    size: (usize, usize),
    typing: bool,
}

thread_local!(static SCREEN: RefCell<Screen> = RefCell::default());

/// Shows everything in the window from now on.
pub fn use_window(link: Link) {
    SCREEN.with(|screen| screen.borrow_mut().window = Some(link));
}

pub fn has_window() -> bool {
    SCREEN.with(|screen| screen.borrow().window.is_some())
}

/// How to do something: in the window, or with a key of the console.
pub fn way(window: &'static str, console: &'static str) -> &'static str {
    if has_window() {
        window
    } else {
        console
    }
}

/// Switches the panel on, if the console can show one.
pub fn start() {
    let panel = !has_window() && win::show_colors() && win::window_size().is_some();
    SCREEN.with(|screen| screen.borrow_mut().panel = panel);
}

/// Whether there is a panel to show things in. The window has one, too.
pub fn has_panel() -> bool {
    SCREEN.with(|screen| screen.borrow().panel) || has_window()
}

/// What the player wants next, if anything.
pub fn order() -> Option<Order> {
    SCREEN.with(|screen| match &screen.borrow().window {
        Some(link) => link.orders.try_recv().ok(),
        None => win::key_pressed().map(Order::Key),
    })
}

/// Adds lines to the log.
pub fn log(style: Style, text: &str) {
    journal::note(text);
    SCREEN.with(|screen| screen.borrow_mut().log(style, text, ""));
}

/// Adds lines to the console only, and not to the file: for what may have the player's balance or name in it.
pub fn log_here(style: Style, text: &str) {
    SCREEN.with(|screen| screen.borrow_mut().log(style, text, ""));
}

/// Adds a line to the log that ends with a detail, which stays in the background.
pub fn log_with(style: Style, text: &str, detail: &str) {
    journal::note(&format!("{text}  {detail}"));
    SCREEN.with(|screen| screen.borrow_mut().log(style, text, &format!("  {detail}")));
}

/// Adds a line to the log that is also a part of the story.
pub fn stage(text: &str) {
    log(Style::Plain, text);
    send(|| News::Stage(text.into()));
}

/// Lets the window remember how it looks, and waits until it did.
pub fn save_window() {
    let (done, wait) = channel();
    send(|| News::Save(done));
    let _ = wait.recv_timeout(Duration::from_secs(2));
}

/// Adds what the narrator said to the story. The line of the log that belongs to it must be the
/// one before.
pub fn tell(told: Told) {
    send(|| News::Told(told));
}

/// Shows everything known right now, if there is a window to show it in.
pub fn show_facts(facts: Vec<Known>) {
    SCREEN.with(|screen| {
        let mut screen = screen.borrow_mut();
        if screen.facts != facts {
            screen.facts = facts.clone();
            screen.window.iter().for_each(|link| link.send(News::Facts(facts.clone())));
        }
    });
}

fn send(news: impl FnOnce() -> News) {
    SCREEN.with(|screen| {
        if let Some(link) = &screen.borrow().window {
            link.send(news());
        }
    });
}

/// Shows a part of a question and its answer in the log. With a panel, they are in there.
pub fn echo(text: &str) {
    if !has_panel() {
        print!("{text}");
        let _ = std::io::stdout().flush();
    }
}

/// Brings the panel up to date.
pub fn show(panel: &Panel) {
    SCREEN.with(|screen| screen.borrow_mut().show(panel));
}

/// Takes the panel away until the next `show`, to ask something in the log.
pub fn hide() {
    SCREEN.with(|screen| {
        let mut screen = screen.borrow_mut();
        let erased = screen.erase();
        screen.lines.clear();
        if screen.panel {
            write(&(erased + "\x1b[?25h"));
        }
    });
}

impl Screen {
    fn log(&mut self, style: Style, text: &str, detail: &str) {
        if let Some(link) = &self.window {
            return link.send(News::Log(style, text.into(), detail.into()));
        }
        if !self.panel {
            return println!("{text}{detail}");
        }
        let mut output = self.erase();
        let lines: Vec<&str> = text.split('\n').collect();
        for (number, line) in lines.iter().enumerate() {
            paint(&mut output, style, &clean(line));
            if number + 1 == lines.len() && !detail.is_empty() {
                paint(&mut output, Style::Dim, &clean(detail));
            }
            output.push_str("\r\n");
        }
        self.draw(&mut output);
        write(&output);
    }

    fn show(&mut self, panel: &Panel) {
        if let Some(link) = self.window.as_ref().filter(|_| *panel != self.shown) {
            link.send(News::Panel(Box::new(panel.clone())));
            self.shown = panel.clone();
        }
        let size = match win::window_size().filter(|_| self.panel) {
            Some(size) => size,
            None => return,
        };
        let lines = lay_out(panel, size);
        let typing = panel.typing.is_some();
        if lines == self.lines && size == self.size && typing == self.typing {
            return; // nothing flickers while nothing changes
        }
        let mut output = self.erase();
        self.lines = lines;
        self.size = size;
        self.typing = typing;
        self.draw(&mut output);
        write(&output);
    }

    /// Goes back to where the panel starts, and clears everything from there. If the window
    /// has become narrower since, Windows has broken its lines into several.
    fn erase(&self) -> String {
        if self.lines.is_empty() {
            return String::new();
        }
        let width = win::window_size().map_or(self.size.0, |(width, _)| width).max(1);
        let rows: usize = self.lines.iter().map(|line| ((length(line) + width - 1) / width).max(1)).sum();
        match rows - 1 {
            0 => "\r\x1b[J".into(),
            up => format!("\r\x1b[{up}A\x1b[J"),
        }
    }

    /// The cursor stays at the end of the last line, where the player types.
    fn draw(&self, output: &mut String) {
        for (number, line) in self.lines.iter().enumerate() {
            if number > 0 {
                output.push_str("\r\n");
            }
            line.iter().for_each(|(style, text)| paint(output, *style, text));
        }
        if !self.lines.is_empty() {
            output.push_str(if self.typing { "\x1b[?25h" } else { "\x1b[?25l" });
        }
    }
}

/// In one go, so that nobody sees the panel missing.
fn write(output: &str) {
    let mut window = std::io::stdout().lock();
    let _ = window.write_all(output.as_bytes());
    let _ = window.flush();
}

fn paint(output: &mut String, style: Style, text: &str) {
    match style.code() {
        "" => output.push_str(text),
        code => output.extend([code, text, "\x1b[0m"]),
    }
}

/// Names and notices come from files: they must not control the window.
fn clean(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

/// How many columns a character takes. Chinese and the like take two.
fn columns(c: char) -> usize {
    if c >= '\u{1100}' && !('\u{2000}'..'\u{2e80}').contains(&c) {
        2
    } else {
        1
    }
}

fn length(line: &Line) -> usize {
    line.iter().flat_map(|(_, text)| text.chars()).map(columns).sum()
}

/// The first of these characters that fit into this many columns.
fn fitting(text: impl Iterator<Item = char>, mut left: usize) -> impl Iterator<Item = char> {
    text.take_while(move |c| {
        let fits = columns(*c) <= left;
        left = left.saturating_sub(columns(*c));
        fits
    })
}

/// As much of the text as fits.
fn cut(text: &str, width: usize) -> String {
    let text = clean(text);
    if text.chars().map(columns).sum::<usize>() <= width {
        return text;
    }
    let short: String = fitting(text.chars(), width.saturating_sub(1)).collect();
    if width == 0 {
        short
    } else {
        short.trim_end().to_string() + "…"
    }
}

/// The text, filled up with spaces.
fn pad(text: &str, width: usize) -> String {
    let text = cut(text, width);
    let used: usize = text.chars().map(columns).sum();
    text + &" ".repeat(width - used)
}

/// The panel for a window of this size. It never takes more than half of it, and no line
/// reaches the right edge, so that none breaks.
fn lay_out(panel: &Panel, (width, height): (usize, usize)) -> Vec<Line> {
    let width = width.saturating_sub(1);
    let last = match &panel.typing {
        // The end is what the player is typing.
        Some(typing) => {
            let typing = clean(typing);
            let end: Vec<char> = fitting(typing.chars().rev(), width.saturating_sub(1)).collect();
            vec![(Style::Plain, end.into_iter().rev().collect())]
        }
        None => vec![(Style::Dim, cut(&keys(panel.choice), width))],
    };
    if width < MIN_WIDTH || height < MIN_HEIGHT {
        return vec![last];
    }
    // News takes the place of the line above the panel, as a bar in color from edge to edge.
    let mut lines = vec![match &panel.new_version {
        Some(version) => {
            let news = format!("  NEW VERSION {version} IS OUT   Press N to open the download page");
            vec![(Style::News, pad(&news, width))]
        }
        None => vec![(Style::Dim, "─".repeat(width))],
    }];

    let titles = panel.rows.iter().map(|row| clean(&row.title).chars().map(columns).sum());
    let title = titles.max().unwrap_or(0).min(MAX_TITLE).min(width - 30);
    let half = (width - BETWEEN.chars().count()) / 2;
    let (columns, column) = match half >= length(&lay_out_row(&Row::default(), title, width)) + MIN_TEXT {
        true => (2, half),
        false => (1, width),
    };

    // Without enough space, the ones that are on matter more.
    let space = height / 2 - 3; // the other lines of the panel
    let mut shown: Vec<usize> = (0..panel.rows.len()).collect();
    if shown.len() > space * columns {
        shown.sort_by_key(|&row| !panel.rows[row].on);
        shown.truncate((space - 1) * columns);
        shown.sort_unstable();
    }
    // Down the left column first, then down the right one.
    let (left, right) = shown.split_at((shown.len() + columns - 1) / columns);
    for (number, &row) in left.iter().enumerate() {
        let mut line = lay_out_row(&panel.rows[row], title, column);
        if let Some(&row) = right.get(number) {
            line.push((Style::Plain, " ".repeat(column - length(&line))));
            line.push((Style::Dim, BETWEEN.into()));
            line.extend(lay_out_row(&panel.rows[row], title, column));
        }
        lines.push(line);
    }
    if shown.len() < panel.rows.len() {
        let more = format!("  {} more, press A to see all", panel.rows.len() - shown.len());
        lines.push(vec![(Style::Dim, cut(&more, width))]);
    }

    let (style, status) = match panel.connected {
        true => (Style::Good, "● connected"),
        false => (Style::Warn, "○ waiting for the game"),
    };
    let left = width - status.chars().count();
    lines.push(vec![(style, status.into()), (Style::Plain, cut(&format!("  {}", panel.settings()), left))]);
    lines.push(last);
    lines
}

/// One alert: whether it is on, when it last spoke, and what it said.
fn lay_out_row(row: &Row, title: usize, width: usize) -> Line {
    let (style, state) = match row.on {
        true => (Style::Good, "● on "),
        false => (Style::Dim, "○ off"),
    };
    let mut line = vec![
        (style, format!("{state}  ")),
        (if row.on { Style::Plain } else { Style::Dim }, format!("{}  ", pad(&row.title, title))),
    ];
    let time = row.last.as_ref().map_or("-", |last| &last.time);
    line.push((Style::Dim, format!("{time:8}  ")));
    let left = width - length(&line);
    if let Some(last) = &row.last {
        let style = if row.speaking { last.style } else { Style::Dim };
        line.push((style, cut(&last.text, left)));
    } else if row.on {
        let off = row.off_text();
        line.extend((!off.is_empty()).then(|| (Style::Dim, cut(&off, left))));
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(title: &str, on: bool) -> Row {
        Row { title: title.into(), on, ..Row::default() }
    }

    fn off(names: &[&str]) -> Vec<RuleRow> {
        let rule = |title: &&str| RuleRow { title: title.to_string(), ..RuleRow::default() };
        names.iter().map(rule).chain([RuleRow { on: true, ..RuleRow::default() }]).collect()
    }

    fn panel(rows: Vec<Row>) -> Panel {
        Panel { rows, connected: true, volume: 50, ..Panel::default() }
    }

    fn texts(panel: &Panel, size: (usize, usize)) -> Vec<String> {
        let text = |line: &Line| line.iter().map(|(_, text)| text.as_str()).collect::<String>();
        lay_out(panel, size).iter().map(|line| text(line).trim_end().to_string()).collect()
    }

    #[test]
    fn shows_every_alert() {
        let mut fuel = row("Fuel", true);
        let text = "Fuel at 16 percent.";
        fuel.last = Some(Trigger { time: "21:43:10".into(), text: text.into(), style: Style::Notice });
        let mut panel = panel(vec![fuel, row("Contracts", false)]);
        let lines = texts(&panel, (70, 30));
        assert_eq!(lines[1], "● on   Fuel       21:43:10  Fuel at 16 percent.");
        assert_eq!(lines[2], "○ off  Contracts  -");
        assert_eq!(lines[3], "● connected  volume 50%");
        assert!(lines[4].starts_with("A alerts  +- volume") && lines[4].ends_with('…'), "{}", lines[4]); // cut to fit
        (panel.choice, panel.voice) = (Some("language"), "German".into());
        panel.rows[0].last = None;
        panel.rows[0].rules = off(&["Very low"]);
        panel.typing = Some("Number: 4".into());
        let lines = texts(&panel, (70, 30));
        assert_eq!(lines[1], "● on   Fuel       -         Off: Very low");
        assert_eq!(lines[4], "Number: 4");
        panel.typing = None;
        panel.new_version = Some("3.2.0".into());
        let lines = texts(&panel, (100, 30));
        let settings = "● connected  volume 50%  language German";
        assert_eq!(lines[2..], [settings.to_string(), keys(Some("language"))]);
    }

    #[test]
    fn a_new_version_gets_a_bar() {
        let mut panel = panel(vec![row("Fuel", true)]);
        assert_eq!(lay_out(&panel, (80, 30))[0], [(Style::Dim, "─".repeat(79))]);
        panel.new_version = Some("3.2.0".into());
        let bar = lay_out(&panel, (80, 30)).remove(0);
        assert_eq!((bar[0].0, length(&bar)), (Style::News, 79));
        assert_eq!(
            texts(&panel, (80, 30))[0],
            "  NEW VERSION 3.2.0 IS OUT   Press N to open the download page"
        );
        assert!(texts(&panel, (41, 30))[0].contains("Press N"));
    }

    #[test]
    fn uses_two_columns_if_the_window_is_wide_enough() {
        let mut rows: Vec<Row> =
            ["Falling", "Fuel", "Law", "Suffocation", "Take-off"].map(|t| row(t, true)).into();
        let text = "No thrust. You are falling.";
        rows[0].last = Some(Trigger { time: "21:43:10".into(), text: text.into(), style: Style::Urgent });
        rows[1].rules = off(&["Very low", "Quantum fuel low"]);
        let panel = panel(rows);
        let expected = [
            "● on   Falling      21:43:10  No thrust. You ar… │ ● on   Suffocation  -",
            "● on   Fuel         -         2 of 3 alerts off  │ ● on   Take-off     -",
            "● on   Law          -",
        ];
        assert_eq!(texts(&panel, (100, 30))[1..4], expected);
        assert_eq!(texts(&panel, (79, 30)).len(), 5 + 3); // one below the other
        assert_eq!(
            texts(&panel, (100, 10))[1..3],
            [
                expected[0].replace("Suffocation  -", "Fuel         -         2 of 3 alerts off"),
                "  3 more, press A to see all".into()
            ]
        );
    }

    #[test]
    fn only_colors_what_speaks_right_now() {
        let last = Some(Trigger { time: "21:43:10".into(), text: "Missile.".into(), style: Style::Urgent });
        let mut panel = panel(vec![Row { last, speaking: true, ..row("Ship damage", true) }]);
        assert_eq!(lay_out(&panel, (100, 30))[1].last(), Some(&(Style::Urgent, "Missile.".into())));
        panel.rows[0].speaking = false;
        assert_eq!(lay_out(&panel, (100, 30))[1].last(), Some(&(Style::Dim, "Missile.".into())));
    }

    #[test]
    fn fits_any_window() {
        let mut rows: Vec<Row> =
            (0..30).map(|n| row(&format!("外星人 alert number {n}"), n % 2 == 1)).collect();
        rows[1].last =
            Some(Trigger { time: "21:43:10".into(), text: "很长 ".repeat(80), style: Style::Warn });
        rows[3].rules = off(&["A rule 外 with a long name".repeat(9).as_str()]);
        let mut panel = panel(rows);
        panel.voice = "long ".repeat(50);
        panel.choice = Some("voice");
        panel.new_version = Some("3.2.0".into());
        for typing in [None, Some("外 question? ".repeat(30) + "answer")] {
            panel.typing = typing;
            for width in (0..60).chain([79, 80, 120, 200]) {
                for height in (0..24).chain([30, 50, 79, 80]) {
                    let lines = lay_out(&panel, (width, height));
                    assert!(lines.len() <= (height / 2).max(1), "{width} x {height}");
                    assert!(lines.iter().all(|line| length(line) < width.max(1)), "{width} x {height}");
                }
            }
        }
        assert!(texts(&panel, (60, 30)).last().unwrap().ends_with("answer"));
        let lines = texts(&panel, (60, 30));
        assert!(lines[1..12].iter().all(|line| line.starts_with("● on")), "{lines:?}");
        assert_eq!(lines[12], "  19 more, press A to see all");
    }

    #[test]
    fn names_cannot_control_the_window() {
        let panel = panel(vec![row("\x1b[2JFuel\r\n\t", true)]);
        assert_eq!(texts(&panel, (100, 30))[1], "● on   [2JFuel  -");
    }
}
