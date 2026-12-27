//! Windows, buttons, lists and text: a thin, safe layer over what Windows has for that.
//!
//! These are ordinary controls, so the keyboard, screen readers, copying and the sizes of
//! different screens work as everywhere else. What they show and do is up to window.rs.
//!
//! Everything in here belongs to the thread that opened the window, apart from `Wake`.

#![allow(unsafe_code)]

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::ffi::{c_void, OsString};
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::ptr::{null, null_mut};

type Handle = *mut c_void;

/// A color, as 0xRRGGBB.
pub type Color = u32;

/// The window, or something in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Control(isize);

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// What happened in the window.
#[derive(Debug, PartialEq)]
pub enum Event {
    Updates, // somebody called `Wake::wake`
    Resized, // or moved to a screen with another resolution
    Click(Control),
    Slide(Control),
    Caret(Control),              // the player clicked into a text or moved in it
    Check(Control, usize, bool), // a row of a list was switched
    Row(Control),                // another row of a list was chosen
    Icon(Control, usize),        // the icon in a row of a list was clicked
    Menu(Control, (i32, i32)),   // a right-click, or the key for it, and where the menu goes
    Enter(Control),              // in a field or a list
    Escape,
    Zoom(i32),     // 1 larger, -1 smaller, 0 back to normal
    Colors,        // the player chose other ones in Windows
    Drop(PathBuf), // a file
    Close,
}

/// How a control looks.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    pub paper: Color,
    pub ink: Color,
    pub faint: Color, // ink for what matters less
    pub border: Color,
    pub behind: Color, // what is around a button
    pub accent: Color, // what is switched on, or has the focus
    pub chosen: Color, // the paper of a chosen row
}

/// A part of the background of the window, with round corners.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub place: Rect,
    pub color: Color,
    pub border: Color,
    pub field: Option<Control>, // what it is the frame of
    pub accent: Color,          // the border while that has the focus
}

/// A column of a list.
#[derive(Clone, Copy, Debug)]
pub struct Column {
    pub faint: bool,
    pub right: bool,                // at the right edge of the column
    pub icon: Option<&'static str>, // shown instead of the text, and works like a button
}

/// How a part of a text looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ink {
    pub font: (&'static str, f64), // and its height in points
    pub color: Color,
    pub paper: Option<Color>,
    pub bold: bool,
    pub italic: bool,
}

// ---------------------------------------------------------------- what Windows offers

#[repr(C)]
struct WindowClass {
    size: u32,
    style: u32,
    procedure: extern "system" fn(Handle, u32, usize, isize) -> isize,
    class_extra: i32,
    window_extra: i32,
    instance: Handle,
    icon: Handle,
    cursor: Handle,
    background: Handle,
    menu: *const u16,
    name: *const u16,
    small_icon: Handle,
}

#[repr(C)]
struct Message {
    window: Handle,
    id: u32,
    w: usize,
    l: isize,
    time: u32,
    point: [i32; 2],
    private: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Notice {
    from: Handle,
    id: usize,
    code: i32,
}

/// NMCUSTOMDRAW, and what a list adds to it.
#[repr(C)]
struct Drawing {
    notice: Notice,
    stage: u32,
    canvas: Handle,
    area: Rect,
    item: usize,
    state: u32,
    data: isize,
    text_color: u32, // only lists have these two
    text_paper: u32,
}

/// DRAWITEMSTRUCT
#[repr(C)]
struct DrawItem {
    kind: u32,
    id: u32,
    item: u32,
    action: u32,
    state: u32,
    control: Handle,
    canvas: Handle,
    area: Rect,
    data: usize,
}

/// GdiplusStartupInput
#[repr(C)]
struct PlusInput {
    version: u32,
    callback: *const c_void,
    no_thread: i32,
    no_codecs: i32,
}

/// OSVERSIONINFOW
#[repr(C)]
struct Version {
    size: u32,
    major: u32,
    minor: u32,
    build: u32,
    platform: u32,
    pack: [u16; 128],
}

#[repr(C)]
struct ListNotice {
    notice: Notice,
    item: i32,
    column: i32,
    new: u32,
    old: u32,
}

#[repr(C)]
struct ListItem {
    mask: u32,
    item: i32,
    column: i32,
    state: u32,
    state_mask: u32,
    text: *const u16,
    text_size: i32,
    image: i32,
    data: isize,
    indent: i32,
    group: i32,
    columns: u32,
    column_list: *mut u32,
    column_formats: *mut i32,
    group_index: i32,
}

#[repr(C)]
struct ListColumn {
    mask: u32,
    format: i32,
    width: i32,
    text: *const u16,
    text_size: i32,
    column: i32,
    image: i32,
    order: i32,
    min_width: i32,
    default_width: i32,
    ideal_width: i32,
}

/// CHARFORMAT2W
#[repr(C)]
struct CharFormat {
    size: u32,
    mask: u32,
    effects: u32,
    height: i32, // in twentieths of a point, as everything here
    offset: i32,
    color: u32,
    charset: u8,
    pitch: u8,
    font: [u16; 32],
    weight: u16,
    spacing: i16,
    paper: u32,
    language: u32,
    reserved: u32,
    style: i16,
    kerning: u16,
    underline: u8,
    animation: u8,
    author: u8,
    underline_color: u8,
}

/// PARAFORMAT2
#[repr(C)]
struct ParaFormat {
    size: u32,
    mask: u32,
    numbering: u16,
    effects: u16,
    start: i32,
    right: i32,
    offset: i32,
    alignment: u16,
    tab_count: i16,
    tabs: [i32; 32],
    before: i32,
    after: i32,
    line_spacing: i32,
    style: i16,
    line_rule: u8,
    outline: u8,
    rest: [u16; 8],
}

#[repr(C)]
struct ScrollInfo {
    size: u32,
    mask: u32,
    min: i32,
    max: i32,
    page: u32,
    position: i32,
    track: i32,
}

#[repr(C)]
struct Placement {
    length: u32,
    flags: u32,
    show: u32,
    minimized: [i32; 2],
    maximized: [i32; 2],
    normal: Rect,
}

#[repr(C)]
struct HighContrast {
    size: u32,
    flags: u32,
    scheme: *const u16,
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassExW(class: *const WindowClass) -> u16;
    fn CreateWindowExW(
        extended: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: Handle,
        id: Handle,
        instance: Handle,
        data: *const c_void,
    ) -> Handle;
    fn DefWindowProcW(window: Handle, message: u32, w: usize, l: isize) -> isize;
    fn GetMessageW(message: *mut Message, window: Handle, first: u32, last: u32) -> i32;
    fn TranslateMessage(message: *const Message) -> i32;
    fn DispatchMessageW(message: *const Message) -> isize;
    fn PostMessageW(window: Handle, message: u32, w: usize, l: isize) -> i32;
    fn SendMessageW(window: Handle, message: u32, w: usize, l: isize) -> isize;
    fn ShowWindow(window: Handle, how: i32) -> i32;
    fn IsWindowVisible(window: Handle) -> i32;
    #[cfg(test)]
    fn GetWindowLongW(window: Handle, index: i32) -> i32;
    fn SetWindowPos(window: Handle, after: Handle, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
    fn GetClientRect(window: Handle, area: *mut Rect) -> i32;
    fn InvalidateRect(window: Handle, area: *const Rect, erase: i32) -> i32;
    fn SetFocus(window: Handle) -> Handle;
    fn GetFocus() -> Handle;
    fn GetCapture() -> Handle;
    fn GetNextDlgTabItem(window: Handle, control: Handle, back: i32) -> Handle;
    fn GetKeyState(key: i32) -> i16;
    fn LoadCursorW(instance: Handle, name: *const u16) -> Handle;
    fn LoadImageW(instance: Handle, name: *const u16, kind: u32, width: i32, height: i32, how: u32)
        -> Handle;
    fn GetSystemMetrics(which: i32) -> i32;
    fn GetDC(window: Handle) -> Handle;
    fn ReleaseDC(window: Handle, canvas: Handle) -> i32;
    fn DrawTextW(canvas: Handle, text: *const u16, length: i32, area: *mut Rect, format: u32) -> i32;
    fn FillRect(canvas: Handle, area: *const Rect, brush: Handle) -> i32;
    fn GetDpiForWindow(window: Handle) -> u32;
    fn SetProcessDpiAwarenessContext(context: isize) -> i32;
    fn SystemParametersInfoW(what: u32, size: u32, value: *mut c_void, change: u32) -> i32;
    fn GetSysColor(what: i32) -> u32;
    fn GetWindowPlacement(window: Handle, placement: *mut Placement) -> i32;
    fn SetWindowPlacement(window: Handle, placement: *const Placement) -> i32;
    fn GetWindowTextLengthW(window: Handle) -> i32;
    fn GetWindowTextW(window: Handle, text: *mut u16, size: i32) -> i32;
    fn SetWindowTextW(window: Handle, text: *const u16) -> i32;
    fn GetScrollInfo(window: Handle, bar: i32, info: *mut ScrollInfo) -> i32;
    fn SetTimer(window: Handle, id: usize, milliseconds: u32, procedure: *const c_void) -> usize;
    fn KillTimer(window: Handle, id: usize) -> i32;
    fn CreatePopupMenu() -> Handle;
    fn AppendMenuW(menu: Handle, flags: u32, id: usize, text: *const u16) -> i32;
    fn TrackPopupMenu(
        menu: Handle,
        flags: u32,
        x: i32,
        y: i32,
        reserved: i32,
        window: Handle,
        area: *const Rect,
    ) -> i32;
    fn DestroyMenu(menu: Handle) -> i32;
    fn ClientToScreen(window: Handle, point: *mut [i32; 2]) -> i32;
    fn ScreenToClient(window: Handle, point: *mut [i32; 2]) -> i32;
    fn MessageBoxW(window: Handle, text: *const u16, title: *const u16, kind: u32) -> i32;
    fn OpenClipboard(window: Handle) -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(format: u32, data: Handle) -> Handle;
    fn CloseClipboard() -> i32;
}

#[link(name = "shell32")]
extern "system" {
    fn DragAcceptFiles(window: Handle, accept: i32);
    fn DragQueryFileW(files: Handle, number: u32, name: *mut u16, size: u32) -> u32;
    fn DragFinish(files: Handle);
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike: u32,
        charset: u32,
        precision: u32,
        clipping: u32,
        quality: u32,
        pitch: u32,
        name: *const u16,
    ) -> Handle;
    fn DeleteObject(object: Handle) -> i32;
    fn SelectObject(canvas: Handle, object: Handle) -> Handle;
    fn GetStockObject(which: i32) -> Handle;
    fn SetDCBrushColor(canvas: Handle, color: u32) -> u32;
    fn SetBkColor(canvas: Handle, color: u32) -> u32;
    fn SetBkMode(canvas: Handle, mode: i32) -> i32;
    fn SetTextColor(canvas: Handle, color: u32) -> u32;
    fn CreateCompatibleDC(canvas: Handle) -> Handle;
    fn DeleteDC(canvas: Handle) -> i32;
    fn CreateCompatibleBitmap(canvas: Handle, width: i32, height: i32) -> Handle;
    fn BitBlt(
        to: Handle,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        from: Handle,
        from_x: i32,
        from_y: i32,
        how: u32,
    ) -> i32;
}

// Draws smooth curves, which gdi32 cannot.
#[link(name = "gdiplus")]
extern "system" {
    fn GdiplusStartup(token: *mut usize, input: *const PlusInput, output: *mut c_void) -> i32;
    fn GdipCreateFromHDC(canvas: Handle, graphics: *mut Handle) -> i32;
    fn GdipDeleteGraphics(graphics: Handle) -> i32;
    fn GdipSetSmoothingMode(graphics: Handle, mode: i32) -> i32;
    fn GdipSetPixelOffsetMode(graphics: Handle, mode: i32) -> i32;
    fn GdipCreatePath(mode: i32, path: *mut Handle) -> i32;
    fn GdipDeletePath(path: Handle) -> i32;
    fn GdipAddPathArc(path: Handle, x: f32, y: f32, w: f32, h: f32, start: f32, sweep: f32) -> i32;
    fn GdipClosePathFigure(path: Handle) -> i32;
    fn GdipCreateSolidFill(color: u32, brush: *mut Handle) -> i32;
    fn GdipDeleteBrush(brush: Handle) -> i32;
    fn GdipFillPath(graphics: Handle, brush: Handle, path: Handle) -> i32;
    fn GdipCreatePen1(color: u32, width: f32, unit: i32, pen: *mut Handle) -> i32;
    fn GdipDeletePen(pen: Handle) -> i32;
    fn GdipDrawPath(graphics: Handle, pen: Handle, path: Handle) -> i32;
}

#[link(name = "ntdll")]
extern "system" {
    fn RtlGetVersion(version: *mut Version) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Handle;
    fn GetProcAddress(library: Handle, name: *const u8) -> Option<unsafe extern "system" fn() -> isize>;
    fn LoadLibraryExW(name: *const u16, file: Handle, flags: u32) -> Handle;
    fn GlobalAlloc(flags: u32, size: usize) -> Handle;
    fn GlobalLock(memory: Handle) -> *mut c_void;
    fn GlobalUnlock(memory: Handle) -> i32;
    fn GlobalFree(memory: Handle) -> Handle;
}

#[link(name = "comctl32")]
extern "system" {
    fn InitCommonControlsEx(which: *const [u32; 2]) -> i32;
    fn ImageList_Create(width: i32, height: i32, flags: u32, count: i32, more: i32) -> Handle;
    fn ImageList_SetImageCount(list: Handle, count: u32) -> i32;
    fn ImageList_Destroy(list: Handle) -> i32;
}

#[link(name = "uxtheme")]
extern "system" {
    fn SetWindowTheme(window: Handle, theme: *const u16, ids: *const u16) -> i32;
}

#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(window: Handle, attribute: u32, value: *const c_void, size: u32) -> i32;
}

const CHILD: u32 = 0x4000_0000;
const TAB_STOP: u32 = 0x0001_0000;
const V_SCROLL: u32 = 0x0020_0000;

const WM_SIZE: u32 = 0x5;
const WM_ACTIVATE: u32 = 0x6;
const WM_SETFOCUS: u32 = 0x7;
const WM_SETREDRAW: u32 = 0xb;
const WM_CLOSE: u32 = 0x10;
const WM_ERASEBKGND: u32 = 0x14;
const WM_SYSCOLORCHANGE: u32 = 0x15;
const WM_GETMINMAXINFO: u32 = 0x24;
const WM_DRAWITEM: u32 = 0x2b;
const WM_SETFONT: u32 = 0x30;
const WM_NOTIFY: u32 = 0x4e;
const WM_CONTEXTMENU: u32 = 0x7b;
const WM_KEYDOWN: u32 = 0x100;
const WM_KEYUP: u32 = 0x101;
const WM_CHAR: u32 = 0x102;
const WM_SYSKEYDOWN: u32 = 0x104;
const WM_SYSKEYUP: u32 = 0x105;
const WM_SYSCHAR: u32 = 0x106;
const WM_COMMAND: u32 = 0x111;
const WM_CHANGEUISTATE: u32 = 0x127;
const WM_TIMER: u32 = 0x113;
const WM_HSCROLL: u32 = 0x114;
const WM_VSCROLL: u32 = 0x115;
const WM_CTLCOLOREDIT: u32 = 0x133;
const WM_CTLCOLORBTN: u32 = 0x135;
const WM_CTLCOLORSTATIC: u32 = 0x138;
const WM_LBUTTONDOWN: u32 = 0x201;
const WM_DROPFILES: u32 = 0x233;
const WM_DPICHANGED: u32 = 0x2e0;
const WM_USER: u32 = 0x400;
const WM_APP: u32 = 0x8000;
const BM_CLICK: u32 = 0xf5;

/// At the end of a label, it says that there is something new.
pub const DOT: &str = " \u{25cf}";

const COLORED: i32 = 18; // the brush that has the color we set, and the pen after it

const CARET_TIMER: usize = 1;
const UPDATE_TIMER: usize = 2;
const PATIENCE: u32 = 60; // milliseconds between looks whether the mouse button is still down

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Button,
    Text,
    Label,
    Field,
    Slider,
    List,
    Page,
    Card,
}

#[derive(Default)]
struct Looks {
    controls: HashMap<isize, Look>,
    rows: HashMap<(isize, usize), Color>, // rows of lists that are not in the color of the others
    areas: Vec<Area>,                     // the background, from back to front
}

struct List {
    columns: Vec<Column>,
    checks: bool,
    height: i32, // of a row
}

thread_local! {
    static WINDOW: Cell<isize> = Cell::new(0);
    static SMALLEST: Cell<(i32, i32)> = Cell::new((0, 0));
    static KINDS: RefCell<HashMap<isize, Kind>> = RefCell::default();
    static FONTS: RefCell<HashMap<isize, isize>> = RefCell::default();
    static LOOKS: RefCell<Looks> = RefCell::default();
    static LISTS: RefCell<HashMap<isize, List>> = RefCell::default();
    static PLACES: RefCell<HashMap<isize, Option<Rect>>> = RefCell::default(); // as `arrange` left them
    static QUEUE: RefCell<VecDeque<Event>> = RefCell::default();
    static HANDLER: RefCell<Option<Box<dyn FnMut(Event)>>> = RefCell::default();
    static BUSY: Cell<bool> = Cell::new(false);
    static QUIET: Cell<bool> = Cell::new(false); // what we change ourselves is no event
    static MOVED: Cell<isize> = Cell::new(0);
    static FOCUS: Cell<isize> = Cell::new(0);
    static KEY_FONT: Cell<isize> = Cell::new(0);
    static ICON_FONT: Cell<isize> = Cell::new(0); // for the icons in lists
    static KEYED: RefCell<Vec<isize>> = RefCell::default(); // what may have a key, in the order of the Tab key
    static KEYS_SHOWN: Cell<bool> = Cell::new(false);
    static ALT: Cell<Option<bool>> = Cell::new(None); // held down, with nothing else so far: were the keys shown before?
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().filter(|&letter| letter != 0).chain([0]).collect()
}

/// Windows has red at the other end. The same way back.
fn native(color: Color) -> u32 {
    (color & 0xff) << 16 | color & 0xff00 | color >> 16 & 0xff
}

fn handle(window: isize) -> Handle {
    window as Handle
}

fn our_window() -> Handle {
    handle(WINDOW.with(Cell::get))
}

fn kind(window: Handle) -> Option<Kind> {
    KINDS.with(|kinds| kinds.borrow().get(&(window as isize)).copied())
}

fn look(window: Handle) -> Look {
    LOOKS.with(|looks| looks.borrow().controls.get(&(window as isize)).copied().unwrap_or_default())
}

// ---------------------------------------------------------------- events

/// Passes an event on. What happens while another one is being handled has to wait for it:
/// Windows calls us again in the middle of many things that we ask it for.
fn emit(event: Event) {
    QUEUE.with(|queue| queue.borrow_mut().push_back(event));
    if BUSY.with(|busy| busy.replace(true)) {
        return;
    }
    while let Some(event) = QUEUE.with(|queue| queue.borrow_mut().pop_front()) {
        HANDLER.with(|handler| {
            if let Some(handler) = handler.borrow_mut().as_mut() {
                handler(event);
            }
        });
    }
    BUSY.with(|busy| busy.set(false));
}

/// Changes something without getting an event for it.
fn quietly<T>(change: impl FnOnce() -> T) -> T {
    let before = QUIET.with(|quiet| quiet.replace(true));
    let result = change();
    QUIET.with(|quiet| quiet.set(before));
    result
}

fn is_quiet() -> bool {
    QUIET.with(Cell::get)
}

extern "system" fn on_message(window: Handle, message: u32, w: usize, l: isize) -> isize {
    // SAFETY: Windows calls this with what belongs to each message: `l` points to the
    // structure that its documentation names, for as long as the call takes.
    unsafe {
        match message {
            WM_SIZE => emit(Event::Resized),
            WM_DPICHANGED => {
                let area = *(l as *const Rect);
                let (width, height) = (area.right - area.left, area.bottom - area.top);
                SetWindowPos(window, null_mut(), area.left, area.top, width, height, 0x14);
                emit(Event::Resized);
                return 0;
            }
            WM_GETMINMAXINFO => {
                let (width, height) = SMALLEST.with(Cell::get);
                let points = l as *mut [i32; 2]; // reserved, size, position, smallest, largest
                *points.add(3) = [width, height];
                return 0;
            }
            WM_SYSCOLORCHANGE => emit(Event::Colors),
            WM_ERASEBKGND => {
                let mut all = Rect::default();
                GetClientRect(window, &mut all);
                buffered(w as Handle, &all, |canvas| {
                    fill(canvas, &all, look(window).paper);
                    for area in areas() {
                        let focused = area.field.map_or(false, Control::has_focus);
                        let line = if focused { (area.accent, 2) } else { (area.border, 1) };
                        rounded(
                            canvas,
                            &area.place,
                            if area.field.is_some() { 6 } else { 10 },
                            area.color,
                            line,
                        );
                    }
                });
                return 1;
            }
            WM_DRAWITEM => {
                let item = &*(l as *const DrawItem);
                if kind(item.control) == Some(Kind::Card) {
                    let look = look(item.control);
                    fill(item.canvas, &item.area, look.behind);
                    rounded(item.canvas, &item.area, 10, look.paper, (look.border, 2));
                    return 1;
                }
                let (look, text) = (look(item.control), Control(item.control as isize).text());
                fill(item.canvas, &item.area, look.paper);
                draw_label(item.canvas, &text, item.area, &look, font_of(item.control), false);
                return 1;
            }
            // Next to the text of a field, but still in its frame.
            WM_LBUTTONDOWN => {
                let (x, y) = (l as i16 as i32, (l >> 16) as i16 as i32);
                let inside = |Rect { left, top, right, bottom }: Rect| {
                    (left..right).contains(&x) && (top..bottom).contains(&y)
                };
                let field = areas().into_iter().filter(|area| inside(area.place)).find_map(|area| area.field);
                field.into_iter().for_each(Control::focus);
                return 0;
            }
            // A field got or lost the focus: its frame shows that.
            WM_COMMAND if matches!(w >> 16, 0x100 | 0x200) && kind(l as Handle) == Some(Kind::Field) => {
                InvalidateRect(window, null(), 1);
                return 0;
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORBTN => {
                let (canvas, look) = (w as Handle, look(l as Handle));
                SetTextColor(canvas, native(look.ink));
                SetBkColor(canvas, native(look.paper));
                SetDCBrushColor(canvas, native(look.paper));
                return GetStockObject(COLORED) as isize;
            }
            WM_COMMAND if l != 0 && w >> 16 == 0 && kind(l as Handle) == Some(Kind::Button) => {
                emit(Event::Click(Control(l)));
                return 0;
            }
            WM_HSCROLL if l != 0 => {
                Control(l).redraw();
                emit(Event::Slide(Control(l)));
                return 0;
            }
            WM_NOTIFY => return notified(l as *mut Notice),
            WM_CONTEXTMENU if matches!(kind(w as Handle), Some(Kind::List | Kind::Page)) => {
                let control = Control(w as isize);
                let place = match l {
                    -1 => control.menu_place(), // from the keyboard
                    _ => (l as i16 as i32, (l >> 16) as i16 as i32),
                };
                emit(Event::Menu(control, place));
                return 0;
            }
            WM_ACTIVATE if w & 0xffff == 0 => {
                FOCUS.with(|focus| focus.set(GetFocus() as isize));
                ALT.with(|alt| alt.set(None));
                show_keys(false);
            }
            WM_SETFOCUS => {
                SetFocus(handle(FOCUS.with(Cell::get)));
                return 0;
            }
            // Changing a text while the player drags over it would disturb the selection.
            WM_APP if !GetCapture().is_null() => {
                SetTimer(window, UPDATE_TIMER, PATIENCE, null());
                return 0;
            }
            WM_APP => {
                emit(Event::Updates);
                return 0;
            }
            WM_TIMER if GetCapture().is_null() => {
                KillTimer(window, w);
                emit(match w {
                    CARET_TIMER => Event::Caret(Control(MOVED.with(Cell::get))),
                    _ => Event::Updates,
                });
                return 0;
            }
            WM_DROPFILES => {
                let files = w as Handle;
                let mut name = vec![0; DragQueryFileW(files, 0, null_mut(), 0) as usize + 1];
                let length = DragQueryFileW(files, 0, name.as_mut_ptr(), name.len() as u32);
                DragFinish(files);
                if length > 0 {
                    emit(Event::Drop(OsString::from_wide(&name[..length as usize]).into()));
                }
                return 0;
            }
            WM_CLOSE => {
                emit(Event::Close);
                return 0;
            }
            _ => {}
        }
        DefWindowProcW(window, message, w, l)
    }
}

/// Something that a control tells its window.
///
/// SAFETY: `notice` must be what came with WM_NOTIFY.
unsafe fn notified(notice: *mut Notice) -> isize {
    const CUSTOM_DRAW: i32 = -12;
    const FOCUS_IN: i32 = -7;
    const FOCUS_OUT: i32 = -8;
    const ITEM_CHANGED: i32 = -101;
    const CLICKED: i32 = -2;
    const CARET_MOVED: i32 = 0x702;
    const BEFORE_ALL: u32 = 0x1;
    const AFTER_ALL: u32 = 0x2;
    const BEFORE_ROW: u32 = 0x1_0001;
    let Notice { from, code, .. } = *notice;
    match (kind(from), code) {
        (Some(Kind::Button), CUSTOM_DRAW) => {
            let drawing = notice as *const Drawing; // without the last two fields
            draw_button(from, (*drawing).stage, (*drawing).canvas, (*drawing).area, (*drawing).state)
        }
        (Some(Kind::List), CUSTOM_DRAW) => {
            let drawing = &*(notice as *const Drawing);
            match drawing.stage {
                BEFORE_ALL => 0x20 | 0x10, // tell me about every row, and the end
                AFTER_ALL => {
                    fill_below_rows(Control(from as isize), drawing.canvas);
                    0
                }
                BEFORE_ROW => {
                    draw_row(Control(from as isize), drawing.item, drawing.canvas, drawing.state & 0x40 != 0);
                    4 // it is done
                }
                _ => 0,
            }
        }
        (Some(Kind::Slider), CUSTOM_DRAW) => {
            let drawing = notice as *const Drawing; // without the last two fields
            if (*drawing).stage != BEFORE_ALL {
                return 0;
            }
            draw_slider(Control(from as isize), (*drawing).canvas);
            4
        }
        (Some(Kind::Slider), FOCUS_IN | FOCUS_OUT) => {
            Control(from as isize).redraw();
            0
        }
        (Some(Kind::List), ITEM_CHANGED) if !is_quiet() => {
            let change = &*(notice as *const ListNotice);
            let (new, old) = (change.new >> 12 & 0xf, change.old >> 12 & 0xf); // 1 is off, 2 is on
            if new != old && new != 0 && change.item >= 0 {
                let (list, row) = (Control(from as isize), change.item as usize);
                match old {
                    0 => list.set_checked(row, None), // it has no switch, whatever Windows thinks
                    _ => emit(Event::Check(list, row, new == 2)),
                }
            }
            if change.new & 2 != 0 && change.old & 2 == 0 {
                emit(Event::Row(Control(from as isize)));
            }
            0
        }
        (Some(Kind::List), CLICKED) => {
            let ListNotice { item, column, .. } = *(notice as *const ListNotice);
            let icon = LISTS.with(|lists| {
                let lists = lists.borrow();
                let columns = lists.get(&(from as isize)).map(|list| &list.columns);
                columns.and_then(|columns| columns.get(column as usize)).map_or(false, |c| c.icon.is_some())
            });
            if item >= 0 && icon {
                emit(Event::Icon(Control(from as isize), item as usize));
            }
            0
        }
        (Some(Kind::Page), CARET_MOVED) if !is_quiet() => {
            MOVED.with(|moved| moved.set(from as isize));
            SetTimer(our_window(), CARET_TIMER, PATIENCE, null());
            0
        }
        _ => 0,
    }
}

/// SAFETY: `canvas` must be valid.
unsafe fn fill(canvas: Handle, area: &Rect, color: Color) {
    SetDCBrushColor(canvas, native(color));
    FillRect(canvas, area, GetStockObject(COLORED));
}

/// Draws out of sight first, so that nothing flickers.
///
/// SAFETY: `canvas` must be valid.
unsafe fn buffered(canvas: Handle, area: &Rect, draw: impl FnOnce(Handle)) {
    let Rect { left, top, right, bottom } = *area;
    if right <= left || bottom <= top {
        return;
    }
    let hidden = CreateCompatibleDC(canvas);
    let picture = CreateCompatibleBitmap(canvas, right, bottom);
    let before = SelectObject(hidden, picture);
    draw(hidden);
    BitBlt(canvas, left, top, right - left, bottom - top, hidden, left, top, 0x00cc_0020);
    SelectObject(hidden, before);
    DeleteObject(picture);
    DeleteDC(hidden);
}

/// An area with smooth, round corners, and a line of this color and width around it. Sizes are
/// those of a normal screen.
///
/// SAFETY: `canvas` must be valid.
unsafe fn rounded(canvas: Handle, area: &Rect, radius: i32, color: Color, line: (Color, i32)) {
    const SOLID: u32 = 0xff00_0000;
    let thick = scaled(line.1).max(line.1) as f32;
    let (left, top) = (area.left as f32 + thick / 2.0, area.top as f32 + thick / 2.0);
    let (right, bottom) = (area.right as f32 - thick / 2.0, area.bottom as f32 - thick / 2.0);
    let round = (2.0 * scaled(radius) as f32).min(right - left).min(bottom - top);
    let (mut graphics, mut path) = (null_mut(), null_mut());
    if round <= 0.0 || GdipCreateFromHDC(canvas, &mut graphics) != 0 {
        return;
    }
    GdipSetSmoothingMode(graphics, 4);
    GdipSetPixelOffsetMode(graphics, 4); // a whole number is the edge of a pixel
    GdipCreatePath(0, &mut path);
    for (x, y, start) in [
        (left, top, 180.0),
        (right - round, top, 270.0),
        (right - round, bottom - round, 0.0),
        (left, bottom - round, 90.0),
    ] {
        GdipAddPathArc(path, x, y, round, round, start, 90.0);
    }
    GdipClosePathFigure(path);
    let (mut brush, mut pen) = (null_mut(), null_mut());
    GdipCreateSolidFill(SOLID | color, &mut brush);
    GdipFillPath(graphics, brush, path);
    GdipDeleteBrush(brush);
    GdipCreatePen1(SOLID | line.0, thick, 2, &mut pen);
    GdipDrawPath(graphics, pen, path);
    GdipDeletePen(pen);
    GdipDeletePath(path);
    GdipDeleteGraphics(graphics);
}

fn scaled(size: i32) -> i32 {
    size * dpi() / 96
}

fn areas() -> Vec<Area> {
    LOOKS.with(|looks| looks.borrow().areas.clone())
}

fn font_of(control: Handle) -> Handle {
    handle(FONTS.with(|fonts| fonts.borrow().get(&(control as isize)).copied()).unwrap_or(0))
}

/// What a label says. As usual in Windows, "&Test" has the key T, and "&&" is just "&". An icon has its key
/// after it, as in "?(&D)".
#[derive(Debug, PartialEq)]
struct Label {
    text: String,
    key: Option<char>,
    at: Option<usize>, // where the key is in the text
}

impl Label {
    fn parse(label: &str) -> Label {
        let extra = label.strip_suffix(')').and_then(|label| label.rsplit_once("(&"));
        if let Some((text, key)) = extra.filter(|(_, key)| key.chars().count() == 1) {
            return Label { text: text.into(), key: key.chars().next(), at: None };
        }
        let mut parsed = Label { text: String::new(), key: None, at: None };
        let mut letters = label.chars();
        while let Some(letter) = letters.next() {
            let letter = match letter {
                '&' => match letters.next() {
                    Some(key) if key != '&' => {
                        (parsed.key, parsed.at) = (Some(key), Some(parsed.text.len()));
                        key
                    }
                    _ => '&',
                },
                letter => letter,
            };
            parsed.text.push(letter);
        }
        parsed
    }

    fn has_key(&self, key: char) -> bool {
        self.key.map_or(false, |own| own.to_lowercase().eq(key.to_lowercase()))
    }
}

/// A text for a label in which no letter is a key.
pub fn plain(text: &str) -> String {
    text.replace('&', "&&")
}

/// How much space a text takes in the font of the canvas.
///
/// SAFETY: `canvas` must be valid.
unsafe fn extent(canvas: Handle, text: &str) -> (i32, i32) {
    let (text, mut area) = (wide(text), Rect::default());
    DrawTextW(canvas, text.as_ptr(), -1, &mut area, 0x400 | 0x800 | 0x20);
    (area.right, area.bottom)
}

/// The icon in the program (see build.rs) in the size that Windows wants for `metric`, a
/// SM_CX… number. Without it, the window has the usual one of Windows.
///
/// SAFETY: `instance` must be this program.
unsafe fn app_icon(instance: Handle, metric: i32) -> Handle {
    let size = GetSystemMetrics(metric);
    LoadImageW(instance, 1 as *const u16, 1, size, size, 0) // icon group 1, as it is
}

/// Writes a label. While the keys are shown, the letter for it stands out.
///
/// SAFETY: `canvas` and `font` must be valid.
unsafe fn draw_label(canvas: Handle, label: &str, area: Rect, look: &Look, font: Handle, middle: bool) {
    const ONE_LINE: u32 = 0x8000 | 0x800 | 0x20 | 0x4; // short if it has to be
    let before = SelectObject(canvas, font);
    SetBkMode(canvas, 1);
    let Label { text, key, at } = Label::parse(label);
    let width = extent(canvas, &text).0;
    let left = if middle { (area.left + area.right - width) / 2 } else { area.left };
    let left = left.max(area.left);
    let right = (left + width).min(area.right);
    let (words, dot) = text.strip_suffix(DOT).map_or((text.as_str(), false), |words| (words, true));
    SetTextColor(canvas, native(look.ink));
    DrawTextW(canvas, wide(words).as_ptr(), -1, &mut Rect { left, right, ..area }, ONE_LINE);
    if dot {
        let left = left + extent(canvas, words).0;
        SetTextColor(canvas, native(look.accent));
        DrawTextW(canvas, wide(DOT).as_ptr(), -1, &mut Rect { left, right, ..area }, ONE_LINE);
    }
    if let Some(key) = key.filter(|_| KEYS_SHOWN.with(Cell::get)) {
        let mut cap = match at {
            Some(at) => {
                let (start, letter) =
                    (left + extent(canvas, &text[..at]).0, extent(canvas, &key.to_string()));
                let top = (area.top + area.bottom - letter.1) / 2;
                Rect {
                    left: start - scaled(1),
                    top,
                    right: start + letter.0 + scaled(1),
                    bottom: top + letter.1,
                }
            }
            None => {
                SelectObject(canvas, handle(KEY_FONT.with(Cell::get)));
                let (wide, high) = extent(canvas, &key.to_string());
                let (right, bottom) = (area.right - scaled(2), area.bottom - scaled(2));
                Rect { left: right - wide - scaled(4), top: bottom - high, right, bottom }
            }
        };
        rounded(canvas, &cap, 3, look.accent, (look.accent, 1));
        SetTextColor(canvas, native(look.paper));
        for _ in 0..2 {
            // Twice, so that thin letters are easier to read on this.
            DrawTextW(
                canvas,
                wide(&key.to_string()).as_ptr(),
                -1,
                &mut cap,
                0x100 | 0x800 | 0x20 | 0x4 | 0x1,
            );
        }
    }
    SelectObject(canvas, before);
}

/// SAFETY: everything must be what the button sent.
unsafe fn draw_button(button: Handle, stage: u32, canvas: Handle, area: Rect, state: u32) -> isize {
    if stage != 1 || high_contrast() {
        return 0; // Windows draws it
    }
    let look = look(button);
    let strength = match (state & 0x1 != 0, state & 0x40 != 0) {
        (true, _) => 50, // pressed
        (_, true) => 25, // the mouse is on it
        _ => 0,
    };
    let look = Look { paper: mix(look.paper, look.ink, strength), ..look };
    let line = if GetFocus() == button { (look.accent, 2) } else { (look.border, 1) };
    buffered(canvas, &area, |canvas| {
        fill(canvas, &area, look.behind);
        rounded(canvas, &area, 6, look.paper, line);
        draw_label(canvas, &Control(button as isize).text(), area, &look, font_of(button), true);
    });
    4 // it is done
}

/// SAFETY: `canvas` must be valid.
unsafe fn draw_slider(slider: Control, canvas: Handle) {
    let (look, (width, height)) = (look(handle(slider.0)), slider.size());
    let (mut thumb, mut track) = (Rect::default(), Rect::default());
    slider.send(WM_USER + 25, 0, &mut thumb as *mut Rect as isize);
    slider.send(WM_USER + 26, 0, &mut track as *mut Rect as isize);
    let (x, y) = ((thumb.left + thumb.right) / 2, height / 2);
    let around = |size: i32| {
        let half = scaled(size) / 2;
        Rect { left: x - half, top: y - half, right: x + half, bottom: y + half }
    };
    let thin = scaled(2).max(1);
    let whole = Rect { top: y - thin, bottom: y + thin, ..track };
    buffered(canvas, &Rect { left: 0, top: 0, right: width, bottom: height }, |canvas| {
        fill(canvas, &Rect { left: 0, top: 0, right: width, bottom: height }, look.paper);
        rounded(canvas, &whole, 2, look.border, (look.border, 1));
        if x > track.left + thin {
            rounded(canvas, &Rect { right: x, ..whole }, 2, look.accent, (look.accent, 1));
        }
        if slider.has_focus() {
            rounded(canvas, &around(22), 11, look.paper, (look.accent, 2));
        }
        rounded(canvas, &around(14), 7, look.ink, (look.ink, 1));
    });
}

/// The width and height of a switch in a row of this height.
fn switch_size(row: i32) -> (i32, i32) {
    let high = row * 3 / 5 / 2 * 2; // even, so that its middle is one
    (high * 15 / 8, high)
}

/// Windows continues the edges of the columns below the last row. Nobody needs them.
///
/// SAFETY: `canvas` must be valid.
unsafe fn fill_below_rows(list: Control, canvas: Handle) {
    let ((right, bottom), mut last) = (list.size(), Rect::default());
    let rows = list.send(0x1004, 0, 0) as usize;
    if rows > 0 {
        list.send(0x100e, rows - 1, &mut last as *mut Rect as isize);
    }
    if last.bottom < bottom {
        fill(canvas, &Rect { left: 0, top: last.bottom, right, bottom }, look(handle(list.0)).paper);
    }
}

/// A row of a list, with a switch in front if it has one.
///
/// SAFETY: `canvas` must be valid.
unsafe fn draw_row(list: Control, row: usize, canvas: Handle, under_mouse: bool) {
    let look = look(handle(list.0));
    let color = LOOKS.with(|looks| looks.borrow().rows.get(&(list.0, row)).copied());
    let (columns, checks) = LISTS.with(|lists| {
        lists.borrow().get(&list.0).map_or((Vec::new(), false), |list| (list.columns.clone(), list.checks))
    });
    let mut area = Rect::default();
    list.send(0x100e, row, &mut area as *mut Rect as isize);
    area.right = list.size().0;
    let state = list.send(0x102c, row, 0xf003) as u32;
    let (chosen, focused) = (state & 0x2 != 0, state & 0x1 != 0 && list.has_focus());
    fill(canvas, &area, look.paper);
    let mut paper = look.paper;
    if chosen || under_mouse {
        paper = if chosen { look.chosen } else { mix(look.paper, look.chosen, 120) };
        let edge = if look.chosen == look.paper { look.border } else { paper }; // in high contrast
        let line = if focused { (look.accent, 2) } else { (edge, 1) };
        rounded(canvas, &area, 5, paper, line);
    }
    let mut left = area.left + scaled(10);
    if checks && state >> 12 & 0xf == 0 {
        left += switch_size(area.bottom - area.top).0 + scaled(10); // no switch, but in line with the others
    } else if checks {
        let (wide, high) = switch_size(area.bottom - area.top);
        let top = (area.top + area.bottom - high) / 2;
        let track = Rect { left, top, right: left + wide, bottom: top + high };
        let on = state >> 12 & 0xf == 2;
        let (inside, line, knob) =
            if on { (look.accent, look.accent, look.paper) } else { (paper, look.faint, look.faint) };
        rounded(canvas, &track, high, inside, (line, 1));
        let start = if on { track.right - high } else { track.left };
        let inset = (high / 5).max(2);
        let place = Rect {
            left: start + inset,
            top: top + inset,
            right: start + high - inset,
            bottom: top + high - inset,
        };
        rounded(canvas, &place, high, knob, (knob, 1));
        left = track.right + scaled(10);
    }
    let before = SelectObject(canvas, font_of(handle(list.0)));
    SetBkMode(canvas, 1);
    let mut end = area.left;
    for (number, column) in columns.iter().enumerate() {
        end += list.send(0x101d, number, 0) as i32;
        if let Some(icon) = column.icon {
            let (middle, half) = ((left + end) / 2, (area.bottom - area.top) / 2 - scaled(3));
            let center = (area.top + area.bottom) / 2;
            let mut place =
                Rect { left: middle - half, top: center - half, right: middle + half, bottom: center + half };
            if under_mouse {
                rounded(canvas, &place, 5, paper, (look.faint, 1)); // it can be clicked
            }
            SetTextColor(canvas, native(if chosen || under_mouse { look.ink } else { look.faint }));
            let text = SelectObject(canvas, handle(ICON_FONT.with(Cell::get)));
            DrawTextW(canvas, wide(icon).as_ptr(), -1, &mut place, 0x800 | 0x20 | 0x4 | 0x1);
            SelectObject(canvas, text);
            left = end;
            continue;
        }
        let mut text = [0u16; 512];
        let size = text.len() as i32;
        let item = ListItem { column: number as i32, text: text.as_mut_ptr(), text_size: size, ..no_item() };
        list.send(0x1073, row, &item as *const ListItem as isize);
        let ink = if column.faint { look.faint } else { look.ink };
        SetTextColor(canvas, native(color.filter(|_| !column.right).unwrap_or(ink)));
        let mut place = Rect { left, right: end - scaled(10), ..area };
        let side = if column.right { 0x2 } else { 0 };
        if place.right > place.left {
            DrawTextW(canvas, text.as_ptr(), -1, &mut place, 0x8000 | 0x800 | 0x20 | 0x4 | side);
        }
        left = end;
    }
    SelectObject(canvas, before);
}

/// A color on the way from one to another. 255 is all the way.
fn mix(from: Color, to: Color, strength: u32) -> Color {
    let part = |shift: u32| {
        let (from, to) = (from >> shift & 0xff, to >> shift & 0xff);
        ((from * (255 - strength) + to * strength) / 255) << shift
    };
    part(16) | part(8) | part(0)
}

// ---------------------------------------------------------------- the window

/// Opens the window, still out of sight. There is one for each program.
pub fn open(title: &str) -> Control {
    let (name, title) = (wide("StarParable"), wide(title));
    // SAFETY: all texts end with 0 and outlive the calls. `on_message` has the form that
    // Windows expects, and stays there as long as the program runs.
    let window = unsafe {
        SetProcessDpiAwarenessContext(-4); // each screen has its own size of things
        InitCommonControlsEx(&[8, 0x1 | 0x4]); // lists and sliders
        LoadLibraryExW(wide("Msftedit.dll").as_ptr(), null_mut(), 0x800); // pages, only from System32
        let input = PlusInput { version: 1, callback: null(), no_thread: 0, no_codecs: 0 };
        GdiplusStartup(&mut 0, &input, null_mut()); // until the program ends
        let instance = GetModuleHandleW(null());
        RegisterClassExW(&WindowClass {
            size: std::mem::size_of::<WindowClass>() as u32,
            style: 0,
            procedure: on_message,
            class_extra: 0,
            window_extra: 0,
            instance,
            icon: app_icon(instance, 11), // large: for the taskbar and Alt+Tab
            cursor: LoadCursorW(null_mut(), 32512 as *const u16), // the usual arrow
            background: null_mut(),
            menu: null(),
            name: name.as_ptr(),
            small_icon: app_icon(instance, 49), // small: in the title bar
        });
        let style = 0x00cf_0000 | 0x0200_0000; // an ordinary one that does not draw over what is in it
        CreateWindowExW(
            0x1_0000, // the Tab key works in it
            name.as_ptr(),
            title.as_ptr(),
            style,
            i32::MIN, // wherever Windows likes
            0,
            800,
            600,
            null_mut(),
            null_mut(),
            instance,
            null(),
        )
    };
    WINDOW.with(|cell| cell.set(window as isize));
    // SAFETY: a plain call. What is in the window takes no files, so Windows asks the window.
    unsafe { DragAcceptFiles(window, 1) };
    Control(window as isize)
}

/// Who gets the events.
pub fn on_event(handler: impl FnMut(Event) + 'static) {
    HANDLER.with(|cell| *cell.borrow_mut() = Some(Box::new(handler)));
}

/// Shows the window where it was the last time, or in the middle of the screen. `last` is
/// its place, and whether it filled the screen.
pub fn show(last: Option<(Rect, bool)>, size: (i32, i32)) {
    let window = our_window();
    let mut screen = Rect::default();
    // SAFETY: `screen` and `placement` are valid for the calls. Windows moves a window that
    // would be out of sight, for example on a screen that is gone.
    unsafe {
        SystemParametersInfoW(0x30, 0, &mut screen as *mut Rect as *mut c_void, 0); // without the taskbar
        let (wide, high) = (screen.right - screen.left, screen.bottom - screen.top);
        let (width, height) = (size.0.min(wide), size.1.min(high));
        let (left, top) = ((wide - width) / 2, (high - height) / 2);
        let middle = Rect { left, top, right: left + width, bottom: top + height };
        let (normal, full) = last.unwrap_or((middle, false));
        let placement = Placement { normal, ..no_placement() };
        SetWindowPlacement(window, &placement);
        ShowWindow(window, if full { 3 } else { 10 }); // filling the screen, or as whoever started us wants
    }
}

fn no_placement() -> Placement {
    let length = std::mem::size_of::<Placement>() as u32;
    let (nowhere, normal) = ([-1, -1], Rect::default());
    Placement { length, flags: 0, show: 0, minimized: nowhere, maximized: nowhere, normal }
}

/// Where the window is, and whether it fills the screen, for the next time.
pub fn placement() -> Option<(Rect, bool)> {
    let mut placement = no_placement();
    // SAFETY: `placement` is valid to write to.
    let known = unsafe { GetWindowPlacement(our_window(), &mut placement) };
    let full = placement.show == 3 || placement.flags & 2 != 0; // also if it is minimized right now
    (known != 0).then_some((placement.normal, full))
}

/// Handles everything that happens, until the program ends.
pub fn run() {
    let mut message = Message { window: null_mut(), id: 0, w: 0, l: 0, time: 0, point: [0; 2], private: 0 };
    // SAFETY: `message` is valid to write to.
    unsafe {
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            if !is_shortcut(&message) {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}

/// Takes the keys that mean something in the whole window. True if it was one.
fn is_shortcut(message: &Message) -> bool {
    const TAB: u32 = 0x9;
    const ENTER: u32 = 0xd;
    const ESCAPE: u32 = 0x1b;
    const ALT_KEY: u32 = 0x12;
    let (target, kind) = (message.window, kind(message.window));
    // SAFETY: plain questions and messages to our own controls.
    unsafe {
        let held = |key| GetKeyState(key) < 0;
        let (shift, control) = (held(0x10), held(0x11));
        let first = message.l >> 30 & 1 == 0; // not only repeated because it is held
        let left = message.l >> 24 & 1 == 0; // the right one is for special letters
        match (message.id, message.w as u32) {
            // Alt alone shows the keys, and once more hides them.
            (WM_SYSKEYDOWN, ALT_KEY) => {
                if first {
                    ALT.with(|alt| alt.set(left.then(|| KEYS_SHOWN.with(Cell::get))));
                    show_keys(left);
                }
            }
            (WM_SYSKEYUP | WM_KEYUP, ALT_KEY) => {
                if ALT.with(Cell::take) != Some(false) {
                    show_keys(false);
                }
            }
            (WM_SYSKEYDOWN, _) => {
                ALT.with(|alt| alt.set(None));
                return false;
            }
            (WM_SYSCHAR, key) => return press(key), // otherwise it may be for Windows, such as Alt+Space
            (0x201 | 0x204 | 0xa1, _) => {
                ALT.with(|alt| alt.set(None)); // the mouse
                show_keys(false);
                return false;
            }
            (WM_KEYDOWN, ESCAPE) if KEYS_SHOWN.with(Cell::get) => show_keys(false),
            (WM_CHAR, key) if key > 0x20 && KEYS_SHOWN.with(Cell::get) => {
                press(key);
                show_keys(false);
            }
            (WM_KEYDOWN, TAB) if !control => {
                SetFocus(GetNextDlgTabItem(our_window(), GetFocus(), shift as i32));
            }
            (WM_KEYDOWN, ENTER) if kind == Some(Kind::Button) => {
                SendMessageW(target, BM_CLICK, 0, 0);
            }
            (WM_KEYDOWN, ENTER) if matches!(kind, Some(Kind::Field | Kind::List)) => {
                emit(Event::Enter(Control(target as isize)));
            }
            (WM_KEYDOWN, ESCAPE) => emit(Event::Escape),
            (WM_KEYDOWN, 0xbb | 0x6b) if control => emit(Event::Zoom(1)),
            (WM_KEYDOWN, 0xbd | 0x6d) if control => emit(Event::Zoom(-1)),
            (WM_KEYDOWN, 0x30 | 0x60) if control => emit(Event::Zoom(0)),
            // Windows would beep. In a list, a letter goes to the next row that starts with it.
            (WM_CHAR, key) if !matches!(kind, Some(Kind::Field | Kind::List)) && key > 0x20 => {}
            _ => return false,
        }
    }
    true
}

/// Clicks the button that has this letter as its key, or goes to what a label with it is for. True if there
/// is one. What was made earlier wins, because it is above the others.
fn press(key: u32) -> bool {
    let key = char::from_u32(key).unwrap_or_default();
    let fits = |&control: &isize| {
        // SAFETY: a plain question.
        let shown = unsafe { IsWindowVisible(handle(control)) } != 0;
        shown && Label::parse(&Control(control).text()).has_key(key)
    };
    let control = match KEYED.with(|keyed| keyed.borrow().iter().copied().find(fits)) {
        Some(control) => handle(control),
        None => return false,
    };
    show_keys(false);
    match kind(control) {
        Some(Kind::Button) => emit(Event::Click(Control(control as isize))),
        // SAFETY: plain calls for our own controls.
        _ => unsafe {
            SetFocus(GetNextDlgTabItem(our_window(), control, 0));
        },
    }
    true
}

/// Shows the keys in the labels, or hides them.
fn show_keys(shown: bool) {
    if KEYS_SHOWN.with(|cell| cell.replace(shown)) != shown {
        // With a high contrast, Windows draws the buttons, and underlines their keys: 2 is to clear, 1 to
        // set that they are hidden.
        Control(our_window() as isize).send(WM_CHANGEUISTATE, if shown { 2 } else { 1 } | 2 << 16, 0);
        KEYED.with(|keyed| keyed.borrow().iter().for_each(|&control| Control(control).redraw()));
    }
}

/// Tells the window from any thread that there is something new.
#[derive(Clone, Copy)]
pub struct Wake(isize);

impl Wake {
    pub fn wake(self) {
        // SAFETY: Windows allows this from every thread, and refuses a window that is gone.
        unsafe { PostMessageW(handle(self.0), WM_APP, 0, 0) };
    }
}

pub fn waker() -> Wake {
    Wake(WINDOW.with(Cell::get))
}

/// Shows a message in a window of its own, and waits until it is closed. From any thread.
pub fn message(title: &str, text: &str, problem: bool) {
    let (title, text) = (wide(title), wide(text));
    let kind = if problem { 0x10 } else { 0x40 };
    // SAFETY: both texts end with 0 and outlive the call.
    unsafe { MessageBoxW(null_mut(), text.as_ptr(), title.as_ptr(), kind) };
}

/// Puts a text on the clipboard. False if another program is using it.
pub fn copy(text: &str) -> bool {
    let text = wide(text);
    let size = text.len() * 2;
    // SAFETY: the memory has room for `size` bytes. Once Windows took it, it is not ours.
    unsafe {
        if OpenClipboard(our_window()) == 0 {
            return false;
        }
        EmptyClipboard();
        let memory = GlobalAlloc(0x2, size);
        let target = if memory.is_null() { null_mut() } else { GlobalLock(memory) };
        let mut taken = false;
        if !target.is_null() {
            std::ptr::copy_nonoverlapping(text.as_ptr() as *const u8, target as *mut u8, size);
            GlobalUnlock(memory);
            taken = !SetClipboardData(13, memory).is_null(); // 13 = CF_UNICODETEXT
        }
        if !taken && !memory.is_null() {
            GlobalFree(memory);
        }
        CloseClipboard();
        taken
    }
}

/// Lets the player choose one of these, and says which. `place` is on the screen, and `checked` what counts now.
pub fn menu(items: &[&str], checked: Option<usize>, place: (i32, i32)) -> Option<usize> {
    let window = our_window();
    // SAFETY: the texts outlive the calls, and the menu is closed exactly once.
    let chosen = unsafe {
        let menu = CreatePopupMenu();
        for (number, item) in items.iter().enumerate() {
            let flags = if checked == Some(number) { 0x8 } else { 0 };
            AppendMenuW(menu, flags, number + 1, wide(&plain(item)).as_ptr());
        }
        let chosen = TrackPopupMenu(menu, 0x100, place.0, place.1, 0, window, null());
        DestroyMenu(menu);
        chosen
    };
    usize::try_from(chosen).ok()?.checked_sub(1)
}

/// Whether the player told Windows to use few, very different colors.
pub fn high_contrast() -> bool {
    let size = std::mem::size_of::<HighContrast>() as u32;
    let mut answer = HighContrast { size, flags: 0, scheme: null() };
    let target = &mut answer as *mut HighContrast as *mut c_void;
    // SAFETY: `answer` has the size given.
    let known = unsafe { SystemParametersInfoW(0x42, size, target, 0) };
    known != 0 && answer.flags & 1 != 0
}

/// The paper and ink that the player chose in Windows.
pub fn system_colors() -> (Color, Color) {
    // SAFETY: plain questions. 5 is the background of a window, and 8 its text.
    unsafe { (native(GetSysColor(5)), native(GetSysColor(8))) }
}

/// Makes what Windows draws itself dark or light: the title bar and the menus.
pub fn set_dark(dark: bool) {
    let on = dark as u32;
    let value = &on as *const u32 as *const c_void;
    let size = std::mem::size_of::<Version>() as u32;
    let mut version = Version { size, major: 0, minor: 0, build: 0, platform: 0, pack: [0; 128] };
    // SAFETY: `on` has the 4 bytes given, and `version` its size. Windows has no documented way to
    // make menus dark. These two have no names, only the numbers 135 and 136, and since build
    // 18362 they are `SetPreferredAppMode(mode)`, where 2 is dark and 3 is light, and
    // `FlushMenuThemes()`. Where they are missing, menus stay light.
    unsafe {
        DwmSetWindowAttribute(our_window(), 20, value, 4);
        if RtlGetVersion(&mut version) != 0 || version.build < 18362 {
            return;
        }
        let library = LoadLibraryExW(wide("uxtheme.dll").as_ptr(), null_mut(), 0x800);
        if library.is_null() {
            return;
        }
        let (mode, flush) =
            (GetProcAddress(library, 135 as *const u8), GetProcAddress(library, 136 as *const u8));
        if let (Some(mode), Some(flush)) = (mode, flush) {
            let mode: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(mode);
            mode(if dark { 2 } else { 3 });
            flush();
        }
    }
}

/// Parts of the background of the window that have another color.
pub fn set_areas(areas: Vec<Area>) {
    let before = LOOKS.with(|looks| std::mem::replace(&mut looks.borrow_mut().areas, areas.clone()));
    if before != areas {
        // SAFETY: draws our window again.
        unsafe { InvalidateRect(our_window(), null(), 1) };
    }
}

pub fn set_smallest(width: i32, height: i32) {
    SMALLEST.with(|smallest| smallest.set((width, height)));
}

/// Moves controls, and hides those without a place.
pub fn arrange(places: &[(Control, Option<Rect>)]) {
    // Only what changed, so that nothing flickers while a download counts up, say.
    let places: Vec<&(Control, Option<Rect>)> = PLACES.with(|known| {
        let mut known = known.borrow_mut();
        let changed =
            |(control, place): &&(Control, Option<Rect>)| known.insert(control.0, *place) != Some(*place);
        places.iter().filter(changed).collect()
    });
    // First what appears: the focus may have to go there.
    for (control, place) in &places {
        if let Some(Rect { left, top, right, bottom }) = *place {
            let (width, height) = (right - left, bottom - top);
            // SAFETY: a plain call. 0x54: show it, and keep the order and what has the focus.
            unsafe { SetWindowPos(handle(control.0), null_mut(), left, top, width, height, 0x54) };
        }
    }
    for (control, _) in places.iter().filter(|(_, place)| place.is_none()) {
        // SAFETY: plain calls for our own controls.
        unsafe {
            let focused = GetFocus() == handle(control.0);
            ShowWindow(handle(control.0), 0);
            if focused {
                SetFocus(GetNextDlgTabItem(our_window(), handle(control.0), 0));
            }
        }
    }
}

// ---------------------------------------------------------------- fonts

#[derive(Clone, Copy, PartialEq)]
pub struct Font(isize);

/// A font of this height in points, for the screen that the window is on.
pub fn font(name: &str, points: f64, bold: bool) -> Font {
    let height = -(points * dpi() as f64 / 72.0).round() as i32;
    let (weight, name) = (if bold { 600 } else { 400 }, wide(name));
    // SAFETY: the name ends with 0 and outlives the call.
    Font(unsafe { CreateFontW(height, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, name.as_ptr()) as isize })
}

impl Font {
    /// For a font that nothing uses any more.
    pub fn delete(self) {
        // SAFETY: it is a font that `font` made. Windows refuses to draw with one that is gone.
        unsafe { DeleteObject(handle(self.0)) };
    }

    /// How much space a text takes in lines of this width.
    pub fn measure(self, text: &str, width: i32) -> (i32, i32) {
        let (text, mut area) = (wide(text), Rect { right: width, ..Rect::default() });
        // SAFETY: the canvas is given back, and the text ends with 0.
        unsafe {
            let window = our_window();
            let canvas = GetDC(window);
            let before = SelectObject(canvas, handle(self.0));
            DrawTextW(canvas, text.as_ptr(), -1, &mut area, 0x400 | 0x800 | 0x10);
            SelectObject(canvas, before);
            ReleaseDC(window, canvas);
        }
        (area.right, area.bottom)
    }

    /// How wide the text of a button or a label is.
    pub fn label(self, label: &str) -> i32 {
        // SAFETY: the canvas is given back.
        unsafe {
            let window = our_window();
            let canvas = GetDC(window);
            let before = SelectObject(canvas, handle(self.0));
            let width = extent(canvas, &Label::parse(label).text).0;
            SelectObject(canvas, before);
            ReleaseDC(window, canvas);
            width
        }
    }
}

/// The font for the keys of icons.
pub fn set_key_font(font: Font) {
    KEY_FONT.with(|cell| cell.set(font.0));
}

pub fn set_icon_font(font: Font) {
    ICON_FONT.with(|cell| cell.set(font.0));
}

/// How many pixels an inch has on the screen with our window. 96 is the normal size.
pub fn dpi() -> i32 {
    // SAFETY: a plain question.
    match unsafe { GetDpiForWindow(our_window()) } {
        0 => 96,
        dpi => dpi as i32,
    }
}

// ---------------------------------------------------------------- controls

fn create(class: &str, text: &str, style: u32, kind: Kind) -> Control {
    let (class, text) = (wide(class), wide(text));
    // SAFETY: both texts end with 0 and outlive the call.
    let window = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            text.as_ptr(),
            style | CHILD | 0x0400_0000, // does not draw over what is on top of it
            0,
            0,
            0,
            0,
            our_window(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        )
    };
    KINDS.with(|kinds| kinds.borrow_mut().insert(window as isize, kind));
    if matches!(kind, Kind::Button | Kind::Label) {
        KEYED.with(|keyed| keyed.borrow_mut().push(window as isize));
    }
    Control(window as isize)
}

pub fn button(text: &str) -> Control {
    create("BUTTON", text, TAB_STOP, Kind::Button)
}

/// A text that only says something. It also names the control that comes after it.
pub fn text(text: &str) -> Control {
    create("STATIC", text, 0x80, Kind::Text) // "&" is just that
}

/// The same, for one with a key, such as "&Volume". That goes to the control after it.
pub fn label(text: &str) -> Control {
    create("STATIC", text, 0xd, Kind::Label) // we draw it
}

/// A background for what lies on top of everything else. What was made earlier is above what comes
/// later, so this comes after what is on it, and before all that it covers.
pub fn card() -> Control {
    create("STATIC", "", 0xd | 0x100, Kind::Card) // we draw it, and no click goes through it
}

/// A single line to type in. What is typed into a secret one stays hidden.
pub fn field(secret: bool) -> Control {
    create("EDIT", "", TAB_STOP | 0x80 | if secret { 0x20 } else { 0 }, Kind::Field)
}

/// A slider from 0 to 100.
pub fn slider(step: i32) -> Control {
    let slider = create("msctls_trackbar32", "", TAB_STOP | 0x10, Kind::Slider); // without marks
    slider.send(WM_USER + 6, 1, 100 << 16);
    slider.send(WM_USER + 23, 0, step as isize); // with the arrow keys
    slider.send(WM_USER + 21, 0, 2 * step as isize);
    slider
}

/// A list with columns, whose rows can be switched on and off if `checks`.
pub fn list(columns: &[Column], checks: bool) -> Control {
    // One row at a time, which can also be seen without the focus, and no titles.
    let list = create("SysListView32", "", TAB_STOP | 0x1 | 0x4 | 0x8 | 0x4000, Kind::List);
    // No flicker, whole rows, and the full text under the mouse.
    let extended = 0x1_0000 | 0x20 | 0x4000 | if checks { 0x4 } else { 0 };
    list.send(0x1036, extended, extended as isize);
    for column in 0..columns.len() {
        let new = ListColumn {
            mask: 0x2 | 0x8,
            format: 0,
            width: 50,
            text: null(),
            text_size: 0,
            column: column as i32,
            image: 0,
            order: 0,
            min_width: 0,
            default_width: 0,
            ideal_width: 0,
        };
        list.send(0x1061, column, &new as *const ListColumn as isize);
    }
    let new = List { columns: columns.to_vec(), checks, height: 0 };
    LISTS.with(|lists| lists.borrow_mut().insert(list.0, new));
    list
}

/// Text in several colors to read, select and copy.
pub fn page() -> Control {
    // 0x8: it must not take what is dropped on it, because that is for the window.
    let page = create("RICHEDIT50W", "", TAB_STOP | V_SCROLL | 0x4 | 0x8 | 0x100 | 0x800, Kind::Page);
    page.send(WM_USER + 53, 0, 0x0100_0000); // room for a very long evening
    page.send(WM_USER + 82, 0, 0); // nothing to undo
    page.send(WM_USER + 69, 0, 0x0008_0000); // tell me when the caret moves
    page
}

impl Control {
    fn send(self, message: u32, w: usize, l: isize) -> isize {
        // SAFETY: only for our own controls, with what each message needs: see the callers.
        unsafe { SendMessageW(handle(self.0), message, w, l) }
    }

    fn redraw(self) {
        // SAFETY: a plain call.
        unsafe { InvalidateRect(handle(self.0), null(), 1) };
    }

    pub fn text(self) -> String {
        // SAFETY: `text` has room for `size` characters.
        unsafe {
            let size = GetWindowTextLengthW(handle(self.0)) + 1;
            let mut text = vec![0u16; size as usize];
            let length = GetWindowTextW(handle(self.0), text.as_mut_ptr(), size);
            String::from_utf16_lossy(&text[..length.clamp(0, size) as usize])
        }
    }

    /// Nothing flickers while nothing changes.
    pub fn set_text(self, text: &str) {
        if self.text() != text {
            let text = wide(text);
            // SAFETY: the text ends with 0 and outlives the call.
            unsafe { SetWindowTextW(handle(self.0), text.as_ptr()) };
            self.redraw();
        }
    }

    pub fn set_font(self, font: Font) {
        FONTS.with(|fonts| fonts.borrow_mut().insert(self.0, font.0));
        self.send(WM_SETFONT, font.0 as usize, 1);
    }

    pub fn set_look(self, new: Look) {
        let before = LOOKS.with(|looks| looks.borrow_mut().controls.insert(self.0, new));
        if before == Some(new) {
            return;
        }
        let paper = native(new.paper) as isize;
        match kind(handle(self.0)) {
            Some(Kind::List) => {
                self.send(0x1001, 0, paper);
                self.send(0x1026, 0, paper);
                self.send(0x1024, 0, native(new.ink) as isize);
            }
            Some(Kind::Page) => {
                self.send(WM_USER + 67, 0, paper);
            }
            _ => {}
        }
        self.redraw();
    }

    /// Scroll bars that go with a dark or light background. Where Windows does not have dark
    /// ones, nothing changes.
    pub fn darken(self, dark: bool) {
        let theme = wide(if dark { "DarkMode_Explorer" } else { "Explorer" });
        // SAFETY: the name ends with 0 and outlives the calls. A list has a window for long texts.
        unsafe {
            SetWindowTheme(handle(self.0), theme.as_ptr(), null());
            if kind(handle(self.0)) == Some(Kind::List) {
                SetWindowTheme(handle(self.send(0x104e, 0, 0)), theme.as_ptr(), null());
            }
        }
        // A list gets its own check boxes back then.
        let height = LISTS.with(|lists| lists.borrow().get(&self.0).map_or(0, |list| list.height));
        if height > 0 {
            self.set_row_height(height);
        }
    }

    /// The colors of the title bar, or the usual ones. Only in Windows 11.
    pub fn color_title(self, colors: Option<(Color, Color)>) {
        let (paper, ink) = colors.map_or((u32::MAX, u32::MAX), |(paper, ink)| (native(paper), native(ink)));
        for (attribute, color) in [(35, paper), (36, ink)] {
            let value = &color as *const u32 as *const c_void;
            // SAFETY: `color` has the 4 bytes given.
            unsafe { DwmSetWindowAttribute(handle(self.0), attribute, value, 4) };
        }
    }

    /// If our window is in the background, this counts once it is back.
    pub fn focus(self) {
        FOCUS.with(|focus| focus.set(self.0));
        // SAFETY: a plain call.
        unsafe { SetFocus(handle(self.0)) };
    }

    pub fn has_focus(self) -> bool {
        // SAFETY: a plain question.
        unsafe { GetFocus() as isize == self.0 }
    }

    /// The size inside.
    pub fn size(self) -> (i32, i32) {
        let mut area = Rect::default();
        // SAFETY: `area` is valid to write to.
        unsafe { GetClientRect(handle(self.0), &mut area) };
        (area.right, area.bottom)
    }

    /// Where a menu that belongs to this goes on the screen.
    pub fn below(self) -> (i32, i32) {
        let mut point = [0, self.size().1];
        // SAFETY: `point` is valid to write to.
        unsafe { ClientToScreen(handle(self.0), &mut point) };
        (point[0], point[1])
    }

    // ------------------------------------------------------------ sliders

    pub fn position(self) -> i32 {
        self.send(WM_USER, 0, 0) as i32
    }

    pub fn set_position(self, position: i32) {
        if self.position() != position {
            self.send(WM_USER + 5, 1, position as isize);
            self.redraw();
        }
    }

    // ------------------------------------------------------------ fields

    pub fn select_all(self) {
        self.send(0xb1, 0, -1);
    }

    // ------------------------------------------------------------ lists

    pub fn set_widths(self, widths: &[i32]) {
        for (column, width) in widths.iter().enumerate() {
            self.send(0x101e, column, *width as isize);
        }
    }

    /// Rows are as high as the pictures in front of them. These are empty: we draw what is in
    /// a row, and Windows only has to know where a click switches it.
    pub fn set_row_height(self, height: i32) {
        let checks = LISTS.with(|lists| {
            lists.borrow_mut().get_mut(&self.0).map_or(false, |list| {
                list.height = height;
                list.checks
            })
        });
        let kinds = [(1, 1), (2, switch_size(height).0 + scaled(14))];
        for (which, width) in kinds.into_iter().take(if checks { 2 } else { 1 }) {
            // SAFETY: the list takes the new pictures and gives the old ones back.
            unsafe {
                let pictures = ImageList_Create(width, height, 0x20, 2, 0);
                ImageList_SetImageCount(pictures, 2);
                let old = self.send(0x1003, which, pictures as isize);
                if old != 0 {
                    ImageList_Destroy(handle(old));
                }
            }
        }
        self.redraw();
    }

    pub fn switch_width(self) -> i32 {
        switch_size(LISTS.with(|lists| lists.borrow().get(&self.0).map_or(0, |list| list.height))).0
    }

    /// How many rows there are. New ones are empty.
    pub fn set_rows(self, rows: usize) {
        quietly(|| {
            let count = self.send(0x1004, 0, 0) as usize;
            for row in (rows..count).rev() {
                self.send(0x1008, row, 0);
            }
            for row in count..rows {
                let item = ListItem { mask: 0x1, item: row as i32, text: [0].as_ptr(), ..no_item() };
                self.send(0x104d, 0, &item as *const ListItem as isize);
            }
        });
    }

    pub fn set_cell(self, row: usize, column: usize, text: &str) {
        let text = wide(text);
        let item = ListItem { column: column as i32, text: text.as_ptr(), ..no_item() };
        self.send(0x1074, row, &item as *const ListItem as isize);
    }

    /// Whether a row is switched on. None if it has no switch.
    pub fn set_checked(self, row: usize, checked: Option<bool>) {
        let state = checked.map_or(0, |checked| if checked { 0x2000 } else { 0x1000 });
        quietly(|| self.set_state(row, state, 0xf000));
    }

    fn set_state(self, row: usize, state: u32, state_mask: u32) {
        let item = ListItem { state, state_mask, ..no_item() };
        self.send(0x102b, row, &item as *const ListItem as isize);
    }

    /// None for the usual color.
    pub fn set_row_color(self, row: usize, color: Option<Color>) {
        let key = (self.0, row);
        let before = LOOKS.with(|looks| {
            let rows = &mut looks.borrow_mut().rows;
            match color {
                Some(color) => rows.insert(key, color),
                None => rows.remove(&key),
            }
        });
        if before != color {
            self.send(0x1015, row, row as isize); // draw it again
        }
    }

    /// The row that the player chose.
    pub fn row(self) -> Option<usize> {
        usize::try_from(self.send(0x100c, usize::MAX, 0x2)).ok()
    }

    pub fn choose_row(self, row: usize) {
        quietly(|| self.set_state(row, 0x3, 0x3));
    }

    /// Where a menu goes on the screen if the keyboard asks for it: below the chosen row, or
    /// below the caret.
    fn menu_place(self) -> (i32, i32) {
        let mut area = Rect::default();
        let mut point = [0; 2];
        match (kind(handle(self.0)), self.row()) {
            (Some(Kind::List), Some(row)) => {
                self.send(0x100e, row, &mut area as *mut Rect as isize);
                point = [area.left + 30, area.bottom];
            }
            (Some(Kind::Page), _) => {
                let (left, top) = self.place_of(self.selection().0);
                point = [left, top];
            }
            _ => {}
        }
        // SAFETY: `point` is valid to write to.
        unsafe { ClientToScreen(handle(self.0), &mut point) };
        (point[0], point[1])
    }

    // ------------------------------------------------------------ pages

    /// The font of a page, and how far in its lines continue, in points. `around` is the space
    /// above and below each, and `spacing` how far apart its rows are: 1 is normal.
    pub fn set_style(self, font: &str, points: f64, indent: f64, around: f64, spacing: f64) {
        let mut format = CharFormat { mask: 0xa000_0000, height: twentieths(points), ..no_format() };
        font.encode_utf16().take(31).enumerate().for_each(|(at, letter)| format.font[at] = letter);
        self.send(WM_USER + 68, 0, &format as *const CharFormat as isize); // also for what comes
        let mut tabs = [0; 32];
        tabs[0] = twentieths(indent);
        let format = ParaFormat {
            size: std::mem::size_of::<ParaFormat>() as u32,
            mask: 0x4 | 0x10 | 0x40 | 0x80 | 0x100,
            numbering: 0,
            effects: 0,
            start: 0,
            right: 0,
            offset: twentieths(indent),
            alignment: 0,
            tab_count: 1,
            tabs,
            before: twentieths(around),
            after: twentieths(around),
            line_spacing: twentieths(spacing),
            style: 0,
            line_rule: 5,
            outline: 0,
            rest: [0; 8],
        };
        self.send(WM_USER + 71, 0, &format as *const ParaFormat as isize);
    }

    /// The space between the edge of a page and its text.
    pub fn set_margin(self, margin: i32) {
        let (width, height) = self.size();
        let area = Rect { left: margin, top: margin / 2, right: width - margin / 2, bottom: height };
        self.send(0xb3, 0, &area as *const Rect as isize);
    }

    /// How large the text is, in percent.
    pub fn set_zoom(self, percent: i32) {
        self.send(WM_USER + 225, percent as usize, 100);
    }

    /// Empties a page.
    pub fn clear(self) {
        // SAFETY: the text ends with 0 and outlives the call.
        quietly(|| unsafe { SetWindowTextW(handle(self.0), [0].as_ptr()) });
    }

    /// Adds a line to a page, and says where it is. Stays where the player is reading, unless
    /// that is the end.
    pub fn add_line(self, parts: &[(Ink, &str)]) -> (i32, i32) {
        self.change(|| {
            self.set_selection(i32::MAX, i32::MAX);
            if self.selection().1 > 0 {
                self.insert("\r");
            }
            let start = self.selection().1;
            for (ink, text) in parts {
                self.paint(ink);
                self.insert(text);
            }
            (start, self.selection().1)
        })
    }

    /// Marks a part of a page with another paper, or removes that.
    pub fn mark(self, (start, end): (i32, i32), paper: Option<Color>) {
        self.change(|| {
            self.set_selection(start, end);
            let (paper, effects) = paper.map_or((0, 0x0400_0000), |paper| (native(paper), 0));
            let format = CharFormat { mask: 0x0400_0000, paper, effects, ..no_format() };
            self.send(WM_USER + 68, 1, &format as *const CharFormat as isize);
        });
    }

    /// Scrolls until this part can be seen.
    pub fn reveal(self, (start, _): (i32, i32)) {
        quietly(|| {
            self.set_selection(start, start);
            self.send(0xb7, 0, 0);
        });
    }

    /// The part that is selected. Both are the same if it is only the caret.
    pub fn selection(self) -> (i32, i32) {
        let mut range = [0i32; 2];
        self.send(WM_USER + 52, 0, &mut range as *mut [i32; 2] as isize);
        (range[0], range[1])
    }

    /// What is at this place on the screen.
    pub fn letter_at(self, place: (i32, i32)) -> i32 {
        let mut point = [place.0, place.1];
        // SAFETY: `point` is valid to write to.
        unsafe { ScreenToClient(handle(self.0), &mut point) };
        self.send(0xd7, 0, &point as *const [i32; 2] as isize) as i32
    }

    /// Where a letter is, in pixels from the corner of the page.
    pub fn place_of(self, letter: i32) -> (i32, i32) {
        let mut point = [0i32; 2];
        self.send(0xd6, &mut point as *mut [i32; 2] as usize, letter as isize);
        (point[0], point[1])
    }

    /// Copies what is selected.
    pub fn copy_selection(self) {
        self.send(0x301, 0, 0);
    }

    fn set_selection(self, start: i32, end: i32) {
        self.send(WM_USER + 55, 0, &[start, end] as *const [i32; 2] as isize);
    }

    fn insert(self, text: &str) {
        self.send(0xc2, 0, wide(text).as_ptr() as isize);
    }

    fn paint(self, ink: &Ink) {
        let (font, points) = ink.font;
        let mut format = CharFormat {
            mask: 0xe400_0003,
            height: twentieths(points),
            color: native(ink.color),
            ..no_format()
        };
        font.encode_utf16().take(31).enumerate().for_each(|(at, letter)| format.font[at] = letter);
        format.effects = ink.bold as u32 | (ink.italic as u32) << 1;
        match ink.paper {
            Some(paper) => format.paper = native(paper),
            None => format.effects |= 0x0400_0000,
        }
        self.send(WM_USER + 68, 1, &format as *const CharFormat as isize);
    }

    /// Changes a page without moving what the player sees or has selected.
    fn change<T>(self, change: impl FnOnce() -> T) -> T {
        quietly(|| {
            let (at_end, selected) = (self.is_at_end(), self.selection());
            let mut place = [0i32; 2];
            self.send(WM_USER + 221, 0, &mut place as *mut [i32; 2] as isize);
            // Switching drawing on again also shows a page that is hidden, such as the console
            // behind another tab. A hidden page draws nothing anyway.
            // SAFETY: a plain call.
            let shown = unsafe { IsWindowVisible(handle(self.0)) } != 0;
            if shown {
                self.send(WM_SETREDRAW, 0, 0);
            }
            let result = change();
            self.set_selection(selected.0, selected.1);
            match at_end {
                true => self.send(WM_VSCROLL, 7, 0), // all the way down
                false => self.send(WM_USER + 222, 0, &place as *const [i32; 2] as isize),
            };
            if shown {
                self.send(WM_SETREDRAW, 1, 0);
                self.redraw();
            }
            result
        })
    }

    pub fn to_end(self) {
        self.send(WM_VSCROLL, 7, 0);
    }

    pub fn is_at_end(self) -> bool {
        let size = std::mem::size_of::<ScrollInfo>() as u32;
        let mut info = ScrollInfo { size, mask: 0x17, min: 0, max: 0, page: 0, position: 0, track: 0 };
        // SAFETY: `info` is valid to write to. 1 is the vertical bar.
        let known = unsafe { GetScrollInfo(handle(self.0), 1, &mut info) };
        known == 0 || info.position + info.page as i32 + 24 >= info.max
    }
}

fn twentieths(points: f64) -> i32 {
    (points * 20.0).round() as i32
}

fn no_item() -> ListItem {
    ListItem {
        mask: 0,
        item: 0,
        column: 0,
        state: 0,
        state_mask: 0,
        text: null(),
        text_size: 0,
        image: 0,
        data: 0,
        indent: 0,
        group: 0,
        columns: 0,
        column_list: null_mut(),
        column_formats: null_mut(),
        group_index: 0,
    }
}

fn no_format() -> CharFormat {
    CharFormat {
        size: std::mem::size_of::<CharFormat>() as u32,
        mask: 0,
        effects: 0,
        height: 0,
        offset: 0,
        color: 0,
        charset: 0,
        pitch: 0,
        font: [0; 32],
        weight: 0,
        spacing: 0,
        paper: 0,
        language: 0,
        reserved: 0,
        style: 0,
        kerning: 0,
        underline: 0,
        animation: 0,
        author: 0,
        underline_color: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::size_of;

    /// A page behind another tab stays hidden when a line is added to it. The window is never
    /// shown, so it only says whether the page itself would be.
    #[test]
    fn a_hidden_page_stays_hidden() {
        let window = open("test");
        let page = page();
        let style = |control: Control| unsafe { GetWindowLongW(handle(control.0), -16) }; // GWL_STYLE
        arrange(&[(page, Some(Rect { left: 0, top: 0, right: 200, bottom: 100 }))]);
        assert!(style(page) & 0x1000_0000 != 0, "it should be shown at first"); // WS_VISIBLE
        arrange(&[(page, None)]);
        let ink = Ink {
            font: ("Consolas", 10.0),
            color: Color::default(),
            paper: None,
            bold: false,
            italic: false,
        };
        page.add_line(&[(ink, "Welcome back.")]);
        assert!(style(page) & 0x1000_0000 == 0, "adding a line showed the hidden page");
        let _ = window;
    }

    #[test]
    fn layouts_match_windows() {
        let sizes = [
            (size_of::<WindowClass>(), 80), // all on 64-bit Windows
            (size_of::<Message>(), 48),
            (size_of::<Notice>(), 24),
            (size_of::<Drawing>(), 88),
            (size_of::<DrawItem>(), 64),
            (size_of::<PlusInput>(), 24),
            (size_of::<Version>(), 276),
            (size_of::<ListNotice>(), 40),
            (size_of::<ListItem>(), 88),
            (size_of::<ListColumn>(), 56),
            (size_of::<CharFormat>(), 116),
            (size_of::<ParaFormat>(), 188),
            (size_of::<ScrollInfo>(), 28),
            (size_of::<Placement>(), 44),
            (size_of::<HighContrast>(), 16),
        ];
        for (number, (ours, theirs)) in sizes.into_iter().enumerate() {
            assert_eq!(ours, theirs, "{number}");
        }
    }

    #[test]
    fn keys_of_labels() {
        for (label, text, key, at) in [
            ("&Test a line", "Test a line", Some('T'), Some(0)),
            ("Tr&oubleshooting", "Troubleshooting", Some('o'), Some(2)),
            ("\u{e706}(&D)", "\u{e706}", Some('D'), None),
            ("\u{fc}&ber", "\u{fc}ber", Some('b'), Some(2)),
            ("Close", "Close", None, None),
            ("&Language: Me && you (old)", "Language: Me & you (old)", Some('L'), Some(0)),
        ] {
            assert_eq!(Label::parse(label), Label { text: text.into(), key, at });
        }
        assert_eq!(Label::parse(&plain("R&B")), Label { text: "R&B".into(), key: None, at: None });
        assert!(Label::parse("&Test").has_key('t') && !Label::parse("Test").has_key('t'));
    }

    #[test]
    fn colors() {
        assert_eq!(native(0x123456), 0x563412);
        assert_eq!(mix(0x000000, 0xffffff, 0), 0);
        assert_eq!(mix(0x000000, 0xff8000, 255), 0xff8000);
    }
}
