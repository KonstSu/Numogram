//! The window: a text view for the input. A line without the cursor shows its formula in the place of
//! its text; results stand on plates of their own, beside or below.
use crate::{
    bars::{self, List, Status},
    catalog::{self, Function},
    chart::{self, Part, Place},
    diagram::Diagram,
    expr::Ex,
    hotkey::HotKey,
    ink::*,
    layout::{Block, Layout, Mark, Measure, Style},
    julia::{self, Julia},
    maxima::{self, Maxima, Reply, choices},
    notebook::{self, Format, Windows},
    panel::{self, Keys, Side},
    plot::{self, Plot},
    sheet::{Row, Sheet, View, code, header, remark},
    suggest,
    theme::{self, Rgb, Theme},
    wires::{self, Scheme},
};
use objc2::{AnyThread, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained, runtime::{AnyObject, ProtocolObject, Sel}, sel};
use objc2_app_kit::*;
use objc2_foundation::*;
use serde::{Deserialize, Serialize};
use std::{
    cell::{Cell, OnceCell, RefCell},
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
    rc::Rc,
    time::Instant,
};

#[path = "drag.rs"]
mod drag;
#[path = "hand.rs"]
mod hand;
use hand::Hand;

const GUTTER: f64 = 52.0;
const RIGHT: f64 = 22.0;
const TOP: f64 = 16.0;
/// Of the lines of a diagram, in sizes of the text
const INDENT: f64 = 1.2;
const EXAMPLES: &str = "## Low-pass filter\nR_1 = 4.7 kΩ\nC = 100 nF\nf_0 = 1/(2π R_1 C)   # the corner\n\n## Light\nλ = 532 nm\nE = h_P c_0/λ -> eV\n\n## Symbols, by Maxima\nint(x^2 sin(x), x)\nsum_(k=1)^inf 1/k^2\nx^2 - 3x = 1\nM = (1, 2; 3, 4)\ninv(M)\n";

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Called frame before there was a panel; that size is too small now.
    window: Option<[f64; 4]>,
    pub digits: usize,
    size: f64,
    on_top: bool,
    theme: String,
    pub panel: bool,
    tab: usize,
    /// Lines without the cursor as formulas.
    formulas: bool,
    /// Stays in the background when its window closes, and comes with ⌃⌥N.
    ready: bool,
    /// The file of this notebook, and the mark of what was saved there last.
    file: Option<String>,
    saved: u64,
    recent: Vec<String>,
    windows: Windows,
    /// Blocks of diagrams that were moved
    places: notebook::Places,
    answers: BTreeMap<String, String>,
    cache: HashMap<String, Reply>,
}
impl Default for Settings {
    fn default() -> Settings {
        Settings { window: None, digits: 12, size: 15.0, on_top: false, theme: theme::K_SPACE.name.into(), panel: true, tab: 0, formulas: true, ready: true, file: None, saved: 0, recent: vec![], windows: Windows::new(), places: Default::default(), answers: BTreeMap::new(), cache: HashMap::new() }
    }
}

/// Something in the results that takes clicks.
#[derive(Clone, Debug, PartialEq)]
enum Hit {
    Copy,
    Answer(String, String),
    Forget(String),
}
/// A line as it is on the screen. Heights are measured from the baseline of its first line of text.
struct Shown {
    row: Row,
    input: Option<Block>,
    output: Option<Block>,
    plot: Option<Rc<Plot>>,
    diagram: Option<Rc<Diagram>>,
    scheme: Option<Rc<Scheme>>,
    small: Vec<(String, Option<Hit>)>,
    /// The result stands at the right end of the input.
    beside: bool,
    up: f64,
    down: f64,
    total: f64,
    /// Where its slider begins
    slide: Option<f64>,
    /// Lines of numbers that get a slider above the plot here
    knobs: Vec<usize>,
    /// When the answer of Maxima came: it appears out of noise.
    born: Option<Instant>,
}

pub struct App {
    folder: PathBuf,
    pub settings: RefCell<Settings>,
    pub theme: Cell<Theme>,
    sheet: RefCell<Sheet>,
    /// Systems that Julia was asked for
    asked: RefCell<HashSet<julia::Task>>,
    maxima: Maxima,
    has_maxima: bool,
    julia: Julia,
    pub functions: RefCell<Vec<Function>>,
    fonts: RefCell<Fonts>,
    shown: RefCell<Vec<Shown>>,
    /// Text and space of each line, as set in the text view.
    styled: RefCell<Vec<(String, f64, f64)>>,
    /// Baselines of the lines in the view.
    bases: RefCell<Vec<f64>>,
    /// Lines that hide their text behind a formula.
    dressed: RefCell<Vec<bool>>,
    before_first: Cell<f64>,
    /// The line being edited and where it ended when the sheet was last laid out.
    edited: Cell<Option<(usize, f64)>>,
    hits: RefCell<Vec<(NSRect, usize, Hit)>>,
    /// Plots on the screen; what the mouse made of their windows, by the text of the line.
    plots: RefCell<Vec<Place>>,
    windows: RefCell<Windows>,
    hover: Cell<Option<NSPoint>>,
    /// Height of the sheet with everything drawn below its last line
    least: Cell<f64>,
    hand: Hand,
    sliders: drag::Sliders,
    /// The wire under the pointer: line, block it comes from
    over: Cell<Option<(usize, usize, NSPoint)>>,
    drag: Cell<Option<(usize, Part, NSPoint)>>,
    /// Whether the running scroll belongs to an axis, and when it last moved.
    wheel: Cell<Option<(bool, Instant)>>,
    /// Exchange rates: whether they are being asked for, and when they last were.
    fetching: Cell<bool>,
    fetched: Cell<Option<Instant>>,
    hotkey: RefCell<Option<HotKey>>,
    copied: Cell<Option<usize>>,
    window: OnceCell<Retained<NSWindow>>,
    view: OnceCell<Retained<Paper>>,
    scroll: OnceCell<Retained<NSScrollView>>,
    side: OnceCell<(Retained<Side>, Retained<Keys>, Retained<NSSearchField>)>,
    status: OnceCell<Retained<Status>>,
    list: OnceCell<(Retained<NSPanel>, Retained<List>)>,
    delegate: Retained<Delegate>,
    pulse: RefCell<Option<Retained<NSTimer>>>,
    waiting: Cell<Option<Instant>>,
    typing: Cell<bool>,
    started: Instant,
    drawn: Cell<bool>,
    #[cfg(debug_assertions)]
    script: RefCell<Vec<String>>,
    /// For pictures: no line is being edited.
    #[cfg(debug_assertions)]
    calm: Cell<bool>,
}
thread_local!(static APP: OnceCell<Rc<App>> = const { OnceCell::new() });
pub fn app() -> Option<Rc<App>> {
    APP.with(|a| a.get().cloned())
}

define_class!(
    // SAFETY: NSTextView allows subclasses; the methods keep its rules.
    #[unsafe(super(NSTextView))]
    #[thread_kind = MainThreadOnly]
    #[name = "CalcPaper"]
    struct Paper;
    impl Paper {
        // AppKit puts minSize back to the height of the window whenever it likes (a scroller appears),
        // and it does not count the space below the last line. So the sheet itself insists on its height.
        #[unsafe(method(setFrameSize:))]
        fn set_frame_size(&self, s: NSSize) {
            let least = app().map_or(0.0, |a| a.least.get());
            let _: () = unsafe { msg_send![super(self), setFrameSize: NSSize::new(s.width, s.height.max(least))] };
        }
        #[unsafe(method(drawViewBackgroundInRect:))]
        fn draw_back(&self, dirty: NSRect) {
            if let Some(a) = app() { a.draw_back(self, dirty) }
        }
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, dirty: NSRect) {
            // The text view leaves its own clip behind.
            NSGraphicsContext::saveGraphicsState_class();
            let _: () = unsafe { msg_send![super(self), drawRect: dirty] };
            NSGraphicsContext::restoreGraphicsState_class();
            if let Some(a) = app() { a.draw(self, dirty) }
        }
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, e: &NSEvent) {
            let p = self.convertPoint_fromView(e.locationInWindow(), None);
            let Some(a) = app() else { return };
            if a.click(p) || a.slide_take(p, grain(e)) || a.take(p, e.clickCount()) || a.grab(p, e.clickCount()) { return }
            let place = a.place_in_formula(p);
            let _: () = unsafe { msg_send![super(self), mouseDown: e] };
            // A plain click on a formula: the cursor goes to about the same part of the text.
            if let Some(at) = place && selection(self).length == 0 { self.setSelectedRange(NSRange::new(at, 0)) }
        }
        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, e: &NSEvent) {
            let p = self.convertPoint_fromView(e.locationInWindow(), None);
            if app().is_some_and(|a| a.slide_to(p, grain(e)) || a.pull(p) || a.drag_to(p)) { return }
            let _: () = unsafe { msg_send![super(self), mouseDragged: e] };
        }
        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, e: &NSEvent) {
            if app().is_some_and(|a| a.slide_end() || a.release() || a.drag.take().is_some()) { return }
            let _: () = unsafe { msg_send![super(self), mouseUp: e] };
        }
        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, e: &NSEvent) {
            let p = self.convertPoint_fromView(e.locationInWindow(), None);
            if app().is_some_and(|a| a.slide_near(Some(p))) { return }
            if let Some(part) = app().and_then(|a| a.hovers(Some(p))) { return cursor_of(part).set() }
            if app().is_some_and(|a| a.near(Some(p))) { return }
            let _: () = unsafe { msg_send![super(self), mouseMoved: e] };
        }
        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, e: &NSEvent) {
            if let Some(a) = app() { let _ = a.hovers(None); a.near(None); a.slide_near(None); }
            let _: () = unsafe { msg_send![super(self), mouseExited: e] };
        }
        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, e: &NSEvent) {
            let p = self.convertPoint_fromView(e.locationInWindow(), None);
            if app().is_some_and(|a| a.wheel(p, e)) { return }
            let _: () = unsafe { msg_send![super(self), scrollWheel: e] };
        }
        #[unsafe(method(magnifyWithEvent:))]
        fn magnify(&self, e: &NSEvent) {
            let p = self.convertPoint_fromView(e.locationInWindow(), None);
            if app().is_some_and(|a| a.closer(p, (1.0 + e.magnification()).clamp(0.3, 3.0), e.modifierFlags().contains(NSEventModifierFlags::Option))) { return }
            let _: () = unsafe { msg_send![super(self), magnifyWithEvent: e] };
        }
        #[unsafe(method_id(readablePasteboardTypes))]
        fn readable(&self) -> Retained<NSArray<NSString>> { NSArray::from_slice(&[unsafe { NSPasteboardTypeString }]) }
        #[unsafe(method_id(writablePasteboardTypes))]
        fn writable(&self) -> Retained<NSArray<NSString>> { NSArray::from_slice(&[unsafe { NSPasteboardTypeString }]) }
        #[unsafe(method_id(menuForEvent:))]
        fn menu_for_event(&self, e: &NSEvent) -> Option<Retained<NSMenu>> {
            match self.result_menu(e) {
                Some(m) => Some(m),
                None => unsafe { msg_send![super(self), menuForEvent: e] },
            }
        }
        #[unsafe(method(textContainerOrigin))]
        fn origin(&self) -> NSPoint {
            NSPoint::new(GUTTER, TOP + app().map_or(0.0, |a| a.before_first.get()))
        }
        #[unsafe(method(becomeFirstResponder))]
        fn become_first(&self) -> bool {
            let yes: bool = unsafe { msg_send![super(self), becomeFirstResponder] };
            if let Some(a) = app() { a.focus_changed() }
            yes
        }
        #[unsafe(method(resetCursorRects))]
        fn cursors(&self) {
            let _: () = unsafe { msg_send![super(self), resetCursorRects] };
            if let Some(a) = app() {
                for h in a.hits.borrow().iter() { self.addCursorRect_cursor(h.0, &NSCursor::pointingHandCursor()) }
                for p in a.plots.borrow().iter() { for k in [Part::Field, Part::X, Part::Y] { self.addCursorRect_cursor(p.strip(k), &cursor_of(k)) } }
            }
        }
    }
);

impl Paper {
    fn result_menu(&self, e: &NSEvent) -> Option<Retained<NSMenu>> {
        let p = self.convertPoint_fromView(e.locationInWindow(), None);
        if let Some(m) = app()?.scheme_menu(p) { return Some(m) }
        if let Some(l) = app()?.plots.borrow().iter().find(|l| inside(p, l.outer)) {
            let m = NSMenu::new(self.mtm());
            let tag = l.line as isize + 1;
            item(&m, "Original View", sel!(plotReset:), "", tag);
            if !l.plot.signals { item(&m, "Write This View into the Line", sel!(plotWrite:), "", tag) }
            item(&m, "Copy Picture", sel!(plotCopy:), "", tag);
            return Some(m);
        }
        let line = app()?.hits.borrow().iter().find(|h| inside(p, h.0)).map(|h| h.1)?;
        let m = NSMenu::new(self.mtm());
        item(&m, "Copy Result", sel!(copyResult:), "", line as isize + 1);
        item(&m, "Copy as LaTeX", sel!(copyLatex:), "", line as isize + 1);
        Some(m)
    }
}
fn selection(v: &NSTextView) -> NSRange {
    NSTextInputClient::selectedRange(v)
}

define_class!(
    // SAFETY: NSObject has no rules for subclasses.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "CalcDelegate"]
    struct Delegate;
    unsafe impl NSObjectProtocol for Delegate {}
    unsafe impl NSApplicationDelegate for Delegate {
        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn last(&self, _: &NSApplication) -> bool { true }
        #[unsafe(method(applicationDidBecomeActive:))]
        fn active(&self, _: &NSNotification) {
            // A sheet left open since yesterday
            if let Some(a) = app() { a.ask_rates() }
        }
        #[unsafe(method(applicationWillTerminate:))]
        fn quit(&self, _: &NSNotification) {
            if let Some(a) = app() {
                a.save();
                a.maxima.quit();
                a.julia.quit();
            }
        }
        #[unsafe(method(applicationDidResignActive:))]
        fn away(&self, _: &NSNotification) {
            if let Some(a) = app() { a.save() }
        }
        #[unsafe(method(application:openURLs:))]
        fn open_urls(&self, _: &NSApplication, urls: &NSArray<NSURL>) {
            // By a double click in the Finder; also while the program starts.
            if let Some(a) = app() && let Some(p) = urls.iter().next().and_then(|u| u.path()) { a.come(); a.open(&p.to_string()) }
        }
        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn reopen(&self, _: &NSApplication, _: bool) -> bool {
            if let Some(a) = app() { a.come() }
            false
        }
        #[unsafe(method(applicationSupportsSecureRestorableState:))]
        fn secure(&self, _: &NSApplication) -> bool { true }
    }
    unsafe impl NSWindowDelegate for Delegate {
        #[unsafe(method(windowShouldClose:))]
        fn should_close(&self, _: &NSWindow) -> bool {
            // Without its key there would be no quick way back.
            let stays = app().filter(|a| a.hotkey.borrow().is_some());
            if let Some(a) = &stays { a.go() }
            stays.is_none()
        }
        #[unsafe(method(windowDidResize:))]
        fn resized(&self, _: &NSNotification) {
            if let Some(a) = app() { a.hide_list(); a.place() }
        }
        #[unsafe(method(windowDidMove:))]
        fn window_moved(&self, _: &NSNotification) {
            if let Some(a) = app() { a.hide_list() }
        }
        #[unsafe(method(windowDidBecomeKey:))]
        fn key(&self, _: &NSNotification) {
            if let Some(a) = app() { a.focus_changed() }
        }
        #[unsafe(method(windowDidResignKey:))]
        fn no_key(&self, _: &NSNotification) {
            if let Some(a) = app() { a.hide_list(); a.focus_changed() }
        }
    }
    unsafe impl NSTextDelegate for Delegate {
        #[unsafe(method(textDidChange:))]
        fn changed(&self, _: &NSNotification) {
            if let Some(a) = app() { a.changed() }
        }
        #[unsafe(method(textDidEndEditing:))]
        fn ended(&self, _: &NSNotification) {
            if let Some(a) = app() { a.focus_changed() }
        }
    }
    unsafe impl NSControlTextEditingDelegate for Delegate {
        #[unsafe(method(controlTextDidChange:))]
        fn search_changed(&self, _: &NSNotification) {
            if let Some(a) = app() { a.fill_panel() }
        }
        #[unsafe(method(control:textView:doCommandBySelector:))]
        fn search_command(&self, _: &NSControl, _: &NSTextView, c: Sel) -> bool {
            c == sel!(cancelOperation:) && app().is_some_and(|a| a.end_search())
        }
    }
    unsafe impl NSTextFieldDelegate for Delegate {}
    unsafe impl NSSearchFieldDelegate for Delegate {}
    unsafe impl NSTextViewDelegate for Delegate {
        #[unsafe(method(textViewDidChangeSelection:))]
        fn moved(&self, _: &NSNotification) {
            if let Some(a) = app() { a.moved() }
        }
        #[unsafe(method(textView:shouldChangeTextInRange:replacementString:))]
        fn may_change(&self, v: &NSTextView, r: NSRange, s: Option<&NSString>) -> bool {
            may_change(v, r, s)
        }
        #[unsafe(method(textView:doCommandBySelector:))]
        fn command(&self, _: &NSTextView, c: Sel) -> bool {
            app().is_some_and(|a| a.command(c))
        }
    }
    impl Delegate {
        #[unsafe(method(copyResult:))]
        fn copy_result(&self, s: &NSMenuItem) {
            if let Some(a) = app() { a.copy(a.line_of(s.tag()), false) }
        }
        #[unsafe(method(plotReset:))]
        fn plot_reset(&self, s: &NSMenuItem) {
            if let Some(a) = app() { a.original(s.tag() as usize - 1) }
        }
        #[unsafe(method(plotWrite:))]
        fn plot_write(&self, s: &NSMenuItem) {
            if let Some(a) = app() { a.write_window(s.tag() as usize - 1) }
        }
        #[unsafe(method(plotCopy:))]
        fn plot_copy(&self, s: &NSMenuItem) {
            if let Some(a) = app() { a.copy_plot(s.tag() as usize - 1) }
        }
        #[unsafe(method(schemeTool:))]
        fn scheme_tool(&self, s: &NSMenuItem) {
            if let Some(a) = app() { a.menu_tool(s.tag() as usize) }
        }
        #[unsafe(method(schemeDelete:))]
        fn scheme_delete(&self, _: &NSMenuItem) {
            if let Some(a) = app() { a.menu_delete() }
        }
        #[unsafe(method(schemeText:))]
        fn scheme_text(&self, _: &NSMenuItem) {
            if let Some(a) = app() { a.menu_text() }
        }
        #[unsafe(method(schemeTidy:))]
        fn scheme_tidy(&self, _: &NSMenuItem) {
            if let Some(a) = app() { a.tidy() }
        }
        #[unsafe(method(stayReady:))]
        fn stay_ready(&self, _: &NSMenuItem) {
            if let Some(a) = app() {
                let on = a.hotkey.borrow().is_none();
                a.settings.borrow_mut().ready = on;
                a.make_ready();
                if on && a.hotkey.borrow().is_none() { a.alert("⌃⌥N is taken", "Another program uses this key. Numogram quits when its window closes, as before.") }
            }
        }
        #[unsafe(method(copyLatex:))]
        fn copy_latex(&self, s: &NSMenuItem) {
            if let Some(a) = app() { a.copy(a.line_of(s.tag()), true) }
        }
        #[unsafe(method(greek:))]
        fn greek(&self, _: &NSMenuItem) {
            if let Some(a) = app() { a.greek() }
        }
        #[unsafe(method(togglePanel:))]
        fn toggle_panel(&self, _: &NSMenuItem) {
            if let Some(a) = app() { a.toggle_panel() }
        }
        #[unsafe(method(openTab:))]
        fn open_tab(&self, s: &NSMenuItem) {
            if let Some(a) = app() {
                if !a.settings.borrow().panel { a.toggle_panel() }
                a.tab(s.tag() as usize);
            }
        }
        #[unsafe(method(search:))]
        fn search(&self, _: &NSMenuItem) {
            if let Some(a) = app() {
                if !a.settings.borrow().panel { a.toggle_panel() }
                let w = a.window.get().unwrap();
                w.makeFirstResponder(Some(&a.side.get().unwrap().2));
            }
        }
        #[unsafe(method(theme:))]
        fn theme(&self, s: &NSMenuItem) {
            if let Some(a) = app() {
                a.settings.borrow_mut().theme = s.title().to_string();
                a.wear();
            }
        }
        #[unsafe(method(formulas:))]
        fn formulas(&self, _: &NSMenuItem) {
            if let Some(a) = app() {
                let on = !a.settings.borrow().formulas;
                a.settings.borrow_mut().formulas = on;
                a.arrange();
            }
        }
        #[unsafe(method(tick:))]
        fn tick(&self, _: &NSTimer) {
            if let Some(a) = app() { a.tick() }
        }
        #[unsafe(method(digits:))]
        fn digits(&self, s: &NSMenuItem) {
            if let Some(a) = app() {
                a.settings.borrow_mut().digits = s.tag() as usize;
                a.sheet.borrow_mut().digits = s.tag() as usize;
                a.refresh();
            }
        }
        #[unsafe(method(resize:))]
        fn resize(&self, s: &NSMenuItem) {
            if let Some(a) = app() { a.zoom(s.tag()) }
        }
        #[unsafe(method(onTop:))]
        fn on_top(&self, _: &NSMenuItem) {
            if let Some(a) = app() {
                let top = !a.settings.borrow().on_top;
                a.settings.borrow_mut().on_top = top;
                a.raise();
            }
        }
        #[unsafe(method(newSheet:))]
        fn new_sheet(&self, _: &NSMenuItem) {
            if let Some(a) = app() && a.leave() { a.load("", None) }
        }
        #[unsafe(method(examples:))]
        fn examples(&self, _: &NSMenuItem) {
            if let Some(a) = app() && a.leave() { a.load(EXAMPLES, None) }
        }
        #[unsafe(method(openSheet:))]
        fn open_sheet(&self, _: &NSMenuItem) {
            let Some(a) = app() else { return };
            let p = NSOpenPanel::openPanel(self.mtm());
            if p.runModal() == NSModalResponseOK && let Some(path) = p.URL().and_then(|u| u.path()) { a.open(&path.to_string()) }
        }
        #[unsafe(method(openRecent:))]
        fn open_recent(&self, s: &NSMenuItem) {
            let Some(a) = app() else { return };
            let path = a.settings.borrow().recent.get(s.tag() as usize).cloned();
            if let Some(p) = path { a.open(&p) }
        }
        #[unsafe(method(openOld:))]
        fn open_old(&self, _: &NSMenuItem) {
            let Some(a) = app() else { return };
            let p = NSOpenPanel::openPanel(self.mtm());
            let old = a.folder.join("Sheets");
            if old.is_dir() { p.setDirectoryURL(Some(&NSURL::fileURLWithPath(&NSString::from_str(&old.to_string_lossy())))) }
            if p.runModal() == NSModalResponseOK && let Some(path) = p.URL().and_then(|u| u.path()) { a.open(&path.to_string()) }
        }
        #[unsafe(method(saveSheet:))]
        fn save_sheet(&self, _: &NSMenuItem) {
            if let Some(a) = app() { a.save_file(false); }
        }
        #[unsafe(method(saveSheetAs:))]
        fn save_sheet_as(&self, _: &NSMenuItem) {
            if let Some(a) = app() { a.save_file(true); }
        }
        #[unsafe(method(exportSheet:))]
        fn export_sheet(&self, s: &NSMenuItem) {
            let Some(a) = app() else { return };
            let format = if s.tag() == 0 { Format::Markdown } else { Format::Latex };
            if a.busy() { return a.alert("Maxima is still at work", "Export again when all results are there.") }
            if let Some(path) = a.ask_path("Export", &a.name(), format.extension()) { a.export(&path, format) }
        }
        #[unsafe(method(validateMenuItem:))]
        fn validate(&self, i: &NSMenuItem) -> bool {
            validate(i)
        }
        #[cfg(debug_assertions)]
        #[unsafe(method(step:))]
        fn step(&self, _: &NSTimer) {
            if let Some(a) = app() { a.step() }
        }
        #[unsafe(method(uncopied))]
        fn uncopied(&self) {
            if let Some(a) = app() {
                a.copied.set(None);
                a.view().setNeedsDisplay(true);
            }
        }
    }
);

fn may_change(v: &NSTextView, r: NSRange, s: Option<&NSString>) -> bool {
    let Some(s) = s.map(|s| s.to_string()) else { return true };
    if let Some(a) = app() { a.typing.set(s.chars().count() <= 1) }
    // An operator on an empty line goes on with the last result.
    if !["*", "/", "^", "+"].contains(&&*s) || r.location == 0 || r.length > 0 { return true }
    let text: Vec<u16> = v.string().to_string().encode_utf16().collect();
    let line_break = |i: usize| text.get(i).is_none_or(|c| *c == 10);
    if !line_break(r.location - 1) || !line_break(r.location) { return true }
    unsafe { v.insertText_replacementRange(&NSString::from_str(&format!("ans {s} ")), r) };
    false
}
/// The new window for one axis, the old one for the other.
fn only(part: Part, old: plot::Window, new: plot::Window) -> plot::Window {
    match part { Part::Field => new, Part::X => [new[0], new[1], old[2], old[3]], Part::Y => [old[0], old[1], new[2], new[3]] }
}
#[allow(deprecated)]
fn cursor_of(part: Part) -> Retained<NSCursor> {
    match part { Part::Field => NSCursor::crosshairCursor(), Part::X => NSCursor::resizeLeftRightCursor(), Part::Y => NSCursor::resizeUpDownCursor() }
}
fn grain(e: &NSEvent) -> crate::slide::Grain {
    let f = e.modifierFlags();
    if f.contains(NSEventModifierFlags::Shift) { crate::slide::Grain::Whole } else if f.contains(NSEventModifierFlags::Option) { crate::slide::Grain::Fine } else { crate::slide::Grain::Usual }
}
fn validate(i: &NSMenuItem) -> bool {
    let Some(a) = app() else { return false };
    let on = |yes: bool| i.setState(if yes { NSControlStateValueOn } else { NSControlStateValueOff });
    match i.action() {
        Some(s) if s == sel!(digits:) => on(a.settings.borrow().digits == i.tag() as usize),
        Some(s) if s == sel!(onTop:) => on(a.settings.borrow().on_top),
        Some(s) if s == sel!(theme:) => on(a.settings.borrow().theme == i.title().to_string()),
        Some(s) if s == sel!(stayReady:) => on(a.hotkey.borrow().is_some()),
        Some(s) if s == sel!(formulas:) => on(a.settings.borrow().formulas),
        Some(s) if s == sel!(togglePanel:) => on(a.settings.borrow().panel),
        Some(s) if s == sel!(copyResult:) || s == sel!(copyLatex:) => return a.shown.borrow().get(a.line_of(i.tag())).is_some_and(|s| s.row.result.is_some()),
        _ => {}
    }
    true
}

fn units(s: &str) -> usize {
    s.encode_utf16().count()
}
impl App {
    fn view(&self) -> &Paper {
        self.view.get().expect("the view exists")
    }
    fn text(&self) -> String {
        self.view().string().to_string()
    }
    fn alert(&self, title: &str, text: &str) {
        let a = NSAlert::new(self.view().mtm());
        a.setMessageText(&NSString::from_str(title));
        a.setInformativeText(&NSString::from_str(text));
        a.runModal();
    }
    fn changed(&self) {
        let t = Instant::now();
        self.hand.let_go();
        self.refresh();
        time("results", t);
        // A slider saves when it is let go.
        if self.sliding() { self.typing.set(false) } else { self.save_text() }
        self.show_name();
        if self.typing.replace(false) { self.suggest() } else { self.hide_list() }
        self.hint();
        time("all of a change", t);
    }
    fn save_text(&self) {
        // First next to it, so that a crash leaves the old sheet whole.
        let new = self.folder.join("sheet.new");
        if let Err(e) = std::fs::write(&new, self.text()).and_then(|_| std::fs::rename(&new, self.folder.join("sheet.txt"))) { eprintln!("the sheet was not saved: {e}") }
    }
    fn save(&self) {
        self.save_text();
        let (_, wanted) = self.sheet.borrow().run(&self.text());
        let mut sheet = self.sheet.borrow_mut();
        sheet.forget_unused(&wanted.into_iter().collect());
        let mut s = self.settings.borrow_mut();
        (s.answers, s.cache) = (sheet.answers.clone(), sheet.cache.clone());
        // What failed for want of Maxima or of time deserves another try.
        s.cache.retain(|_, r| !matches!(r, Reply::Failed(_)));
        s.windows = self.used_windows();
        s.places = notebook::used_places(&self.text(), &self.hand.places.borrow());
        let f = self.window.get().unwrap().frame();
        s.window = Some([f.origin.x, f.origin.y, f.size.width, f.size.height]);
        let new = self.folder.join("settings.new");
        let _ = serde_json::to_vec(&*s).map_err(std::io::Error::from).and_then(|t| std::fs::write(&new, t)).and_then(|_| std::fs::rename(&new, self.folder.join("settings.json")));
    }
    /// Keeps the sheet of now in the folder of old sheets.
    fn archive(&self) -> bool {
        let text = self.text();
        if text.trim().is_empty() || text == EXAMPLES { return true }
        let f = NSDateFormatter::new();
        f.setDateFormat(Some(&NSString::from_str("yyyy-MM-dd HH.mm.ss")));
        let name = format!("{}.txt", f.stringFromDate(&NSDate::now()));
        let folder = self.folder.join("Sheets");
        match std::fs::create_dir_all(&folder).and_then(|_| std::fs::write(folder.join(name), text)) {
            Ok(()) => true,
            Err(e) => {
                self.alert("The old sheet could not be kept", &e.to_string());
                false
            }
        }
    }
    // ---- notebooks as files
    fn used_windows(&self) -> Windows {
        let text = self.text();
        self.windows.borrow().iter().filter(|(k, _)| text.split('\n').any(|l| code(l) == k.as_str())).map(|(k, w)| (k.clone(), *w)).collect()
    }
    fn contents(&self) -> String {
        notebook::to_file(&self.text(), &self.windows.borrow(), &self.hand.places.borrow())
    }
    fn name(&self) -> String {
        self.settings.borrow().file.as_ref().and_then(|f| Path::new(f).file_stem()).map_or("Notebook".into(), |s| s.to_string_lossy().into_owned())
    }
    fn changed_since_saved(&self) -> bool {
        let s = self.settings.borrow();
        s.file.is_some() && s.saved != notebook::mark(&self.contents())
    }
    /// Name and state of the file in the title.
    fn show_name(&self) {
        let Some(w) = self.window.get() else { return };
        let title = if self.settings.borrow().file.is_some() { self.name() } else { "Numogram".into() };
        if w.title().to_string() != title { w.setTitle(&NSString::from_str(&title)) }
        let edited = self.changed_since_saved();
        if w.isDocumentEdited() != edited { w.setDocumentEdited(edited) }
    }
    /// Before another sheet comes: true if this one is safe or not wanted.
    fn leave(&self) -> bool {
        if self.settings.borrow().file.is_none() { return self.archive() }
        if !self.changed_since_saved() { return true }
        let a = NSAlert::new(self.view().mtm());
        a.setMessageText(&NSString::from_str(&format!("Save the changes in “{}”?", self.name())));
        for b in ["Save", "Cancel", "Don’t Save"] { a.addButtonWithTitle(&NSString::from_str(b)); }
        match a.runModal() {
            r if r == NSAlertFirstButtonReturn => self.save_file(false),
            r if r == NSAlertThirdButtonReturn => self.archive(),
            _ => false,
        }
    }
    fn load(&self, contents: &str, file: Option<String>) {
        let (text, windows, places) = notebook::from_file(contents);
        *self.hand.places.borrow_mut() = places;
        *self.windows.borrow_mut() = windows;
        let named = file.is_some();
        self.settings.borrow_mut().file = file;
        self.replace(&text);
        // The text view may have changed a sign; what it holds now counts as saved.
        if named { self.now_saved() }
        self.save();
    }
    fn now_saved(&self) {
        let mark = notebook::mark(&self.contents());
        {
            let mut s = self.settings.borrow_mut();
            s.saved = mark;
            if let Some(f) = s.file.clone() {
                s.recent.retain(|r| *r != f);
                s.recent.insert(0, f);
                s.recent.truncate(10);
            }
        }
        self.show_name();
        self.fill_recent();
    }
    pub fn open(&self, path: &str) {
        let read = std::fs::read(path).map_err(|e| e.to_string()).and_then(|b| String::from_utf8(b).map_err(|_| "It is not a text.".into()));
        match read {
            Err(e) => self.alert("This file cannot be opened", &e),
            Ok(t) => if self.leave() {
                // Kept sheets are copies: they open without a name.
                let kept = Path::new(path).starts_with(self.folder.join("Sheets"));
                self.load(&t, if kept { None } else { Some(path.into()) });
            }
        }
    }
    fn ask_path(&self, title: &str, name: &str, extension: &str) -> Option<String> {
        let p = NSSavePanel::savePanel(self.view().mtm());
        p.setTitle(Some(&NSString::from_str(title)));
        // The panel adds the ending itself, so that it can also ask before it replaces a file.
        #[allow(deprecated)]
        p.setAllowedFileTypes(Some(&NSArray::from_retained_slice(&[NSString::from_str(extension)])));
        p.setExtensionHidden(false);
        p.setNameFieldStringValue(&NSString::from_str(&format!("{name}.{extension}")));
        if p.runModal() != NSModalResponseOK { return None }
        p.URL().and_then(|u| u.path()).map(|p| p.to_string())
    }
    fn save_file(&self, elsewhere: bool) -> bool {
        let old = self.settings.borrow().file.clone().filter(|_| !elsewhere);
        let Some(path) = old.clone().or_else(|| self.ask_path("Save Notebook", &self.name(), "numogram")) else { return false };
        // Another program may have written the file since.
        if old.is_some() && let Ok(there) = std::fs::read_to_string(&path) && let (t, w, p) = notebook::from_file(&there) && let there = notebook::to_file(&t, &w, &p) && notebook::mark(&there) != self.settings.borrow().saved && there != self.contents() {
            let a = NSAlert::new(self.view().mtm());
            a.setMessageText(&NSString::from_str(&format!("“{}” was changed outside of Numogram", self.name())));
            a.setInformativeText(&NSString::from_str("Replacing it loses those changes."));
            for b in ["Cancel", "Replace"] { a.addButtonWithTitle(&NSString::from_str(b)); }
            if a.runModal() != NSAlertSecondButtonReturn { return false }
        }
        self.save_to(&path)
    }
    fn save_to(&self, path: &str) -> bool {
        if let Err(e) = std::fs::write(path, self.contents()) {
            self.alert("The notebook was not saved", &e.to_string());
            return false;
        }
        self.settings.borrow_mut().file = Some(path.into());
        self.now_saved();
        self.save();
        true
    }
    fn fill_recent(&self) {
        let ns = NSApplication::sharedApplication(self.view().mtm());
        let Some(m) = ns.mainMenu().and_then(|m| m.itemAtIndex(1)).and_then(|i| i.submenu()).and_then(|m| m.itemWithTitle(&NSString::from_str("Open Recent"))).and_then(|i| i.submenu()) else { return };
        m.removeAllItems();
        for (i, f) in self.settings.borrow().recent.iter().enumerate() { item(&m, &Path::new(f).file_stem().unwrap_or_default().to_string_lossy(), sel!(openRecent:), "", i as isize) }
        line_between(&m);
        item(&m, "Kept Sheets…", sel!(openOld:), "", 0);
    }
    fn busy(&self) -> bool {
        self.shown.borrow().iter().any(|s| s.row.view == View::Pending)
    }
    fn export(&self, path: &str, format: Format) {
        let file = Path::new(path);
        let stem = file.file_stem().unwrap_or_default().to_string_lossy();
        let folder = notebook::folder(&stem);
        let text = self.text();
        let rows: Vec<Row> = self.shown.borrow().iter().map(|s| s.row.clone()).collect();
        let (document, plots) = notebook::export(&text, &rows, format, &folder);
        let result = (|| {
            let to = file.with_file_name(&folder);
            if !plots.is_empty() { std::fs::create_dir_all(&to)? }
            let v = self.view();
            let width = v.bounds().size.width - GUTTER - RIGHT;
            let shape = chart::height(width, self.settings.borrow().size) / width;
            for (n, line) in plots.iter().enumerate() {
                let (p, d) = match &rows[*line].view { View::Plot(p) => (p, None), View::Diagram(d, p) => (p, Some((d, self.moves(*line, d, 1.0)))), _ => continue };
                let window = text.split('\n').nth(*line).and_then(|l| self.windows.borrow().get(code(l)).copied()).unwrap_or(p.window);
                let data = chart::printed(p, d.as_ref().map(|d| (d.0, &d.1[..])), window, shape, format == Format::Latex, v.mtm()).ok_or_else(|| std::io::Error::other("A plot could not be drawn"))?;
                std::fs::write(to.join(format!("plot-{}.{}", n + 1, format.picture())), data.to_vec())?;
            }
            std::fs::write(file, document)
        })();
        match result {
            Err(e) => self.alert("The export failed", &e.to_string()),
            Ok(()) => self.say(Some(("exported".into(), format!("{}{}", file.file_name().unwrap_or_default().to_string_lossy(), match plots.len() { 0 => String::new(), 1 => format!(" and 1 plot in {folder}"), n => format!(" and {n} plots in {folder}") })))),
        }
    }
    fn replace(&self, text: &str) {
        let v = self.view();
        v.setString(&NSString::from_str(text));
        self.styled.borrow_mut().clear();
        v.setSelectedRange(NSRange::new(v.string().length(), 0));
        self.changed();
    }

    /// Works everything out again.
    fn refresh(&self) {
        let t = Instant::now();
        let (rows, wanted) = self.sheet.borrow().run(&self.text());
        time("  run", t);
        self.ask_rates();
        self.maxima.want(wanted.iter().cloned().collect());
        let mut sent = HashSet::new();
        {
            let sheet = self.sheet.borrow();
            for q in &wanted {
                if !sheet.cache.contains_key(q) && sent.insert(q) { self.maxima.ask(q.clone(), sheet.answers.clone()) }
            }
        }
        {
            let sheet = self.sheet.borrow();
            let tasks = sheet.tasks.borrow();
            self.julia.want(tasks.iter().cloned().collect());
            let mut asked = self.asked.borrow_mut();
            asked.retain(|t| tasks.contains(t));
            for t in tasks.iter() { if asked.insert(t.clone()) { self.julia.ask(t.clone()) } }
        }
        let busy = rows.iter().any(|r| r.view == View::Pending);
        if busy && self.waiting.get().is_none() { self.waiting.set(Some(Instant::now())) }
        if !busy { self.waiting.set(None) }
        let calm = NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
        let old = std::mem::take(&mut *self.shown.borrow_mut());
        let pictures: Vec<_> = old.iter().enumerate().filter_map(|(i, s)| Some((i, s.diagram.clone()?, s.plot.clone()?))).collect();
        let mut old = old.into_iter().enumerate();
        let mut fresh = false;
        let new = rows.into_iter().map(|row| {
            let (at, before) = old.next().map_or((usize::MAX, None), |(i, s)| (i, Some(s)));
            let born = before.as_ref().and_then(|b| if b.row.view == View::Pending && row.result.is_some() && !calm { fresh = true; Some(Instant::now()) } else { b.born });
            // The last result stays, faint, until the new one is there.
            // So does the last plot while its line is being typed.
            let plot = match &row.view {
                View::Plot(p) => Some(p.clone()),
                View::Pending | View::Error(_, true) => before.as_ref().and_then(|b| b.plot.clone()),
                _ => None,
            };
            let (diagram, plot) = match &row.view {
                View::Diagram(d, p) => (Some(d.clone()), Some(p.clone())),
                // While a line of the body is being typed; it may be a new one, below the old picture.
                _ if row.keeps => pictures.iter().min_by_key(|p| p.0.abs_diff(at)).filter(|p| p.0.abs_diff(at) < 3 || at == usize::MAX).map_or((None, None), |p| (Some(p.1.clone()), Some(p.2.clone()))),
                _ if row.within => (None, None),
                _ => (None, plot),
            };
            let output = if row.view == View::Pending { before.and_then(|b| b.output) } else { None };
            Shown { row, input: None, output, plot, diagram, scheme: None, small: vec![], slide: None, knobs: vec![], beside: false, up: 0.0, down: 0.0, total: 0.0, born }
        }).collect();
        *self.shown.borrow_mut() = new;
        self.arrange();
        if busy || fresh { self.animate() }
        if let Some(s) = self.status.get() { s.setNeedsDisplay(true) }
    }
    /// Gets the exchange rates of today, if this sheet needs them and has none.
    fn ask_rates(&self) {
        let fresh = matches!(&self.sheet.borrow().rates, Some(Ok(r)) if r.fresh());
        if !crate::money::used() || fresh || self.fetching.get() || self.fetched.get().is_some_and(|t| t.elapsed().as_secs() < 15) { return }
        self.fetching.set(true);
        std::thread::spawn(|| {
            let got = crate::money::fetch();
            dispatch2::DispatchQueue::main().exec_async(move || {
                let Some(a) = app() else { return };
                a.fetching.set(false);
                a.fetched.set(Some(Instant::now()));
                let failed = got.is_err();
                a.sheet.borrow_mut().rates = Some(got.map(Rc::new));
                a.refresh();
                // The connection may come back.
                if failed {
                    std::thread::spawn(|| {
                        std::thread::sleep(std::time::Duration::from_secs(20));
                        dispatch2::DispatchQueue::main().exec_async(|| if let Some(a) = app() { a.ask_rates() });
                    });
                }
            });
        });
    }
    fn animate(&self) {
        let mut p = self.pulse.borrow_mut();
        if p.is_none() {
            // SAFETY: the delegate lives as long as the app and has this method
            *p = Some(unsafe { NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(1.0 / 30.0, &self.delegate, sel!(tick:), None, true) });
        }
    }
    fn tick(&self) {
        let still = self.waiting.get().is_some() || self.shown.borrow().iter().any(|s| s.born.is_some_and(|b| b.elapsed().as_millis() < 400));
        if !still && let Some(p) = self.pulse.borrow_mut().take() { p.invalidate() }
        self.view().setNeedsDisplay(true);
        if let Some(s) = self.status.get() { s.setNeedsDisplay(true) }
    }

    /// Lays inputs and results out for the width of the window.
    fn arrange(&self) {
        let t = Instant::now();
        let v = self.view();
        let text = self.text();
        let size = self.settings.borrow().size;
        let width = v.bounds().size.width - GUTTER - RIGHT;
        let Some(manager) = (unsafe { v.layoutManager() }) else { return };
        let mut shown = self.shown.borrow_mut();
        {
            let fonts = self.fonts.borrow();
            let l = Layout { m: &*fonts };
            let digit = measure("0", &fonts.input);
            let line_height = manager.defaultLineHeightForFont(&fonts.input);
            let ascent = fonts.input.ascender();
            let big = size * 1.3;
            // Solutions stand below each other where the window is narrow.
            let lay = |e: &Ex, room: f64| {
                let b = l.lay(e, big);
                let b = match e {
                    Ex::List(items) if b.width > room => items.iter().map(|e| l.lay(e, big)).reduce(|a, b| below(a, b, size * 0.5)).unwrap_or(b),
                    _ => b,
                };
                if b.width > room { let k = (room / b.width).max(0.45); scaled(b, k) } else { b }
            };
            let lines: Vec<&str> = text.split('\n').collect();
            let can: Vec<bool> = crate::slide::useful(&text).into_iter().zip(shown.iter()).map(|(u, s)| u && drag::plain_number(&s.row)).collect();
            let knobs: Vec<_> = (0..shown.len()).map(|i| self.knobs(&lines, &shown, &can, i)).collect();
            for (s, k) in shown.iter_mut().zip(knobs) { s.knobs = k }
            for (row, (s, line)) in shown.iter_mut().zip(text.split('\n')).enumerate() {
                let used = line.chars().count() as f64 * digit;
                let wraps = (used / width).ceil().max(1.0);
                s.input = s.row.typed.as_ref().map(|e| lay(e, width));
                let room = width - size * 3.2;
                if s.row.view != View::Pending {
                    s.output = match (&s.row.view, s.row.plain) {
                        (View::Value(e) | View::Formula(e), false) => {
                            let sign = |t: &str| Block { width: fonts.width(t, Style::Sign, big) + size * 0.42, marks: vec![(0.0, 0.0, Mark::Text(t.into(), Style::Sign, big))], ..Default::default() };
                            let own = matches!(e, Ex::Eq(..)) || matches!(e, Ex::List(l) if l.iter().any(|e| matches!(e, Ex::Eq(..))));
                            let mut b = join(sign(if own { "⇒" } else { "=" }), lay(e, room));
                            if let Some(a) = &s.row.approx {
                                let about = join(sign("≈"), lay(a, room));
                                if b.width + size * 1.4 + about.width <= room {
                                    b.width += size * 1.4;
                                    b = join(b, about);
                                } else {
                                    b = below(b, about, size * 0.6);
                                }
                            }
                            Some(b)
                        }
                        _ => None,
                    };
                }
                s.small.clear();
                match &s.row.view {
                    View::Ask { question, text } => {
                        s.small.push((text.clone(), None));
                        for c in choices(question) { s.small.push((c.to_string(), Some(Hit::Answer(question.clone(), c.to_string())))) }
                    }
                    View::Error(e, _) => s.small.push((e.clone(), None)),
                    _ => {}
                }
                for (q, a) in &s.row.assumed { s.small.push((format!("{a}  ×"), Some(Hit::Forget(q.clone())))) }
                for n in &s.row.notes { s.small.push((n.clone(), None)) }

                let pad = size * 0.42;
                let title = line.starts_with("##");
                s.up = s.input.as_ref().map_or(0.0, |b| b.up).max(ascent) + pad + if title { size * 0.6 } else { 0.0 };
                s.down = s.input.as_ref().map_or(0.0, |b| b.down).max(line_height * wraps - ascent) + pad;
                let long = used.max(s.input.as_ref().map_or(0.0, |b| b.width) + remark(line).filter(|_| s.input.is_some()).map_or(0.0, |i| line[i..].chars().count() as f64 * size * 0.52 + size));
                s.beside = s.output.as_ref().is_some_and(|b| long + size * 3.2 + b.width <= width && b.height() < size * 4.2);
                let taken = s.output.as_ref().filter(|_| s.beside).map_or(0.0, |b| b.width + size * 2.7);
                let start = width - taken - size * (drag::TRACK + 0.6);
                s.slide = (can[row] && start > long + size * 1.5).then_some(GUTTER + start);
                let mut under = 0.0;
                match &s.output {
                    Some(b) if s.beside => {
                        s.up = s.up.max(b.up + pad * 1.5);
                        s.down = s.down.max(b.down + pad * 1.5);
                    }
                    Some(b) => under += b.height() + size * 1.15,
                    None if let (Some(d), Some(_)) = (&s.diagram, &s.plot) => {
                        let scheme = wires::arrange(&d.blocks, &|i| d.signals[i].shown(), &*fonts, size).moved(&self.moves(row, d, size), size, width);
                        under += size * hand::STRIP + scheme.height * scheme.scale(width) + size * 1.2 + chart::height(width, size) + size * 0.8;
                        s.scheme = Some(Rc::new(scheme));
                    }
                    None if s.plot.is_some() => under += chart::height(width, size) + size * 0.8,
                    None if s.row.view == View::Pending => under += size * 1.7,
                    _ => {}
                }
                if !s.small.is_empty() { under += size * 1.65 }
                s.total = s.up + s.down + under;
            }
            time("  layout", t);
            self.style(&text, &shown, ascent, line_height, width, digit);
            time("  style", t);
        }
        drop(shown);
        self.find_bases(&manager);
        self.reach();
        time("  bases", t);
        self.dress(true);
        time("  dress", t);
        self.hits.borrow_mut().clear();
        self.plots.borrow_mut().clear();
        self.forget_above();
        self.over.set(None);
        if self.hover.take().is_some() { self.hint() }
        v.setNeedsDisplay(true);
    }
    /// Space around the lines, only where something changed.
    fn style(&self, text: &str, shown: &[Shown], ascent: f64, line_height: f64, width: f64, digit: f64) {
        let v = self.view();
        let Some(store) = (unsafe { v.textStorage() }) else { return };
        let ink = self.theme.get().ink;
        let mut styled = self.styled.borrow_mut();
        let fonts = self.fonts.borrow();
        let a = attributes(&fonts.input, ink);
        let mut at = 0;
        let mut new = Vec::with_capacity(shown.len());
        store.beginEditing();
        for (i, (line, s)) in text.split('\n').zip(shown).enumerate() {
            let n = units(line);
            let wraps = (line.chars().count() as f64 * digit / width).ceil().max(1.0);
            let before = s.up - ascent;
            let after = s.total - s.up - (line_height * wraps - ascent);
            if i == 0 { self.before_first.set(before) }
            if styled.get(i).is_none_or(|o| o.0 != line || o.1 != before || o.2 != after) {
                let whole = NSRange::new(at, (n + 1).min(store.length() - at));
                let p = NSMutableParagraphStyle::new();
                // The first line gets its space from the origin of the text: here it would be ignored.
                p.setParagraphSpacingBefore(if i == 0 { 0.0 } else { before });
                p.setParagraphSpacing(after);
                unsafe {
                    store.setAttributes_range(Some(&a), whole);
                    store.addAttribute_value_range(NSParagraphStyleAttributeName, &p, whole);
                }
            }
            new.push((line.to_string(), before, after));
            at += n + 1;
        }
        store.endEditing();
        *styled = new;
        unsafe { v.setTypingAttributes(&a) };
    }
    fn find_bases(&self, manager: &NSLayoutManager) {
        let v = self.view();
        if let Some(c) = unsafe { v.textContainer() } { manager.ensureLayoutForTextContainer(&c) }
        let text = self.text();
        let origin = TOP + self.before_first.get();
        let ascent = self.fonts.borrow().input.ascender();
        let length = units(&text);
        let mut at = 0;
        let mut new = vec![];
        for line in text.split('\n') {
            let n = units(line);
            new.push(origin + if at >= length {
                // Behind the last line break there is no letter to ask for.
                let r = manager.extraLineFragmentRect();
                if r.size.height > 0.0 { r.origin.y + ascent } else { ascent }
            } else {
                let g = manager.glyphIndexForCharacterAtIndex(at);
                let f = unsafe { manager.lineFragmentRectForGlyphAtIndex_effectiveRange(g, std::ptr::null_mut()) };
                f.origin.y + manager.locationForGlyphAtIndex(g).y
            });
            at += n + 1;
        }
        *self.bases.borrow_mut() = new;
    }
    /// Where a line ends with everything that stands below it.
    fn foot(&self, line: usize) -> Option<f64> {
        let shown = self.shown.borrow();
        let s = shown.get(line)?;
        Some(self.bases.borrow().get(line)? + s.total - s.up)
    }
    /// Makes the sheet long enough for its last line. The text system leaves out the space
    /// below the last paragraph, and that is where its plot or result stands.
    fn reach(&self) {
        let (v, Some(scroll)) = (self.view(), self.scroll.get()) else { return };
        let seen = scroll.contentSize();
        let foot = self.bases.borrow().len().checked_sub(1).and_then(|i| self.foot(i)).unwrap_or(0.0);
        self.least.set(seen.height.max((foot + TOP).ceil()));
        v.sizeToFit();
        let now = v.frame().size;
        if now.height < self.least.get() { v.setFrameSize(NSSize::new(now.width, self.least.get())) }
        // What has just grown under the line being typed comes into sight, if the line itself is in sight.
        let line = *self.active().start();
        let grown = self.foot(line).map(|f| (line, f));
        let before = self.edited.replace(grown);
        if let (Some((l, f)), Some((k, old))) = (grown, before) && l == k && f > old + 1.0 {
            let base = self.bases.borrow()[l];
            let clip = scroll.contentView().bounds();
            if base > clip.origin.y && base < clip.origin.y + clip.size.height {
                let top = base - self.shown.borrow()[l].up;
                let tall = (f - top + 12.0).min(clip.size.height);
                v.scrollRectToVisible(rect(0.0, top, 1.0, tall));
            }
        }
    }
    /// Lines that the cursor or the selection touches; they show their text.
    fn active(&self) -> std::ops::RangeInclusive<usize> {
        #[cfg(debug_assertions)]
        if self.calm.get() { return 1..=0 }
        let v = self.view();
        let Some(w) = self.window.get() else { return 1..=0 };
        let mine = w.firstResponder().is_some_and(|r| std::ptr::eq(Retained::as_ptr(&r) as *const u8, v as *const Paper as *const u8));
        #[cfg(not(debug_assertions))]
        let mine = mine && w.isKeyWindow();
        if !mine { return 1..=0 }
        let r = selection(v);
        let text: Vec<u16> = self.text().encode_utf16().collect();
        let line = |at: usize| text[..at.min(text.len())].iter().filter(|c| **c == 10).count();
        line(r.location)..=line(r.location + r.length)
    }
    /// Hides the text of lines that show a formula, and colours the text of the others.
    fn dress(&self, all: bool) {
        let v = self.view();
        let Some(manager) = (unsafe { v.layoutManager() }) else { return };
        let active = self.active();
        let t = self.theme.get();
        let formulas = self.settings.borrow().formulas;
        let shown = self.shown.borrow();
        let text = self.text();
        let mut dressed = self.dressed.borrow_mut();
        dressed.resize(shown.len(), false);
        let clear = NSColor::clearColor();
        let mut at = 0;
        for (i, (line, s)) in text.split('\n').zip(shown.iter()).enumerate() {
            let n = units(line);
            let hide = formulas && !active.contains(&i) && (s.row.typed.is_some() || line.trim_start().starts_with('#'));
            if n > 0 && (all || dressed[i] != hide) {
                let r = NSRange::new(at, n);
                let paint = |c: &NSColor, from: usize, n: usize| unsafe { manager.addTemporaryAttribute_value_forCharacterRange(NSForegroundColorAttributeName, c, NSRange::new(at + from, n)) };
                unsafe { manager.removeTemporaryAttribute_forCharacterRange(NSForegroundColorAttributeName, r) };
                if hide {
                    paint(&clear, 0, n);
                } else {
                    for (from, len, c) in colours(line, &t) { paint(&c.color(), from, len) }
                }
            }
            dressed[i] = hide;
            at += n + 1;
        }
    }
    fn focus_changed(&self) {
        if self.view.get().is_none() || self.window.get().is_none() { return }
        self.dress(false);
        self.view().setNeedsDisplay(true);
    }
    fn moved(&self) {
        if self.view.get().is_none() { return }
        self.dress(false);
        if !self.typing.get() { self.hide_list() }
        self.hint();
        self.view().setNeedsDisplay(true);
    }

    fn draw_back(&self, v: &Paper, dirty: NSRect) {
        let t = self.theme.get();
        fill(dirty, t.back, 0.0);
        // A faint grid of dots
        let step = 24.0;
        t.line.color().setFill();
        let path = NSBezierPath::new();
        let (x1, y1) = (dirty.origin.x + dirty.size.width, dirty.origin.y + dirty.size.height);
        let mut y = (dirty.origin.y / step).floor() * step + 8.0;
        while y < y1 {
            let mut x = ((dirty.origin.x - GUTTER) / step).floor() * step + GUTTER;
            while x < x1 { if x >= GUTTER { path.appendBezierPathWithRect(rect(x, y, 1.0, 1.0)) } x += step }
            y += step;
        }
        path.fill();
        let Ok(shown) = self.shown.try_borrow() else { return };
        let bases = self.bases.borrow();
        let active = self.active();
        let width = v.bounds().size.width;
        for (i, (s, base)) in shown.iter().zip(bases.iter()).enumerate() {
            let top = base - s.up;
            if top > y1 || top + s.total < dirty.origin.y || !active.contains(&i) { continue }
            fill(rect(0.0, top, width, s.total), t.cell.fade(0.8), 0.0);
            glowing(t.signal, t.glow, || fill(rect(0.0, top, 2.0, s.total), t.signal, 0.0));
        }
        // Plates below the selection and the text
        let mut hits = vec![];
        for (i, (s, base)) in shown.iter().zip(bases.iter()).enumerate() {
            let top = base - s.up;
            if top > y1 || top + s.total < dirty.origin.y { continue }
            if let Some(r) = self.plate(s, *base, width) {
                fill(r, t.signal.fade(if t.dark { 0.055 } else { 0.07 }), 6.0);
                fill(rect(r.origin.x, r.origin.y + 5.0, 2.0, r.size.height - 10.0), t.signal.fade(if s.row.view == View::Pending { 0.3 } else { 0.85 }), 1.0);
                if s.row.result.is_some() { hits.push((r, i, Hit::Copy)) }
            }
        }
        // Only what is drawn again is found again.
        let again = |i: usize| shown.get(i).zip(bases.get(i)).is_none_or(|(s, b)| b - s.up <= y1 && b - s.up + s.total >= dirty.origin.y);
        self.hits.borrow_mut().retain(|h| h.2 != Hit::Copy || !again(h.1));
        self.hits.borrow_mut().extend(hits);
    }
    /// Where the result of a line stands.
    fn plate(&self, s: &Shown, base: f64, width: f64) -> Option<NSRect> {
        let b = s.output.as_ref()?;
        let size = self.settings.borrow().size;
        let (px, py) = (size * 0.75, size * 0.35);
        Some(if s.beside {
            rect(width - RIGHT - b.width - 2.0 * px, base - b.up - py, b.width + 2.0 * px, b.height() + 2.0 * py)
        } else {
            rect(GUTTER, base + s.down, b.width + 2.0 * px, b.height() + 2.0 * py)
        })
    }
    fn draw(&self, v: &Paper, dirty: NSRect) {
        let Ok(shown) = self.shown.try_borrow() else { return };
        let t = self.theme.get();
        let fonts = self.fonts.borrow();
        let size = self.settings.borrow().size;
        let text = self.text();
        let active = self.active();
        let dressed = self.dressed.borrow();
        let bases = self.bases.borrow();
        let width = v.bounds().size.width;
        let small = NSFont::systemFontOfSize(size * 0.78);
        let number = mono(size * 0.66);
        let mut hits: Vec<_> = self.hits.borrow().iter().filter(|h| h.2 == Hit::Copy || shown.get(h.1).zip(bases.get(h.1)).is_some_and(|(s, b)| b - s.up > dirty.origin.y + dirty.size.height || b - s.up + s.total < dirty.origin.y)).cloned().collect();
        let beat = (self.started.elapsed().as_millis() / 60) as u64;
        for (i, ((line, s), base)) in text.split('\n').zip(shown.iter()).zip(bases.iter()).enumerate() {
            let base = *base;
            let top = base - s.up;
            if top > dirty.origin.y + dirty.size.height || top + s.total < dirty.origin.y { continue }
            let here = active.contains(&i);
            let wrong = matches!(s.row.view, View::Error(_, unfinished) if !(here || unfinished && i + 1 == shown.len()));
            if !line.trim().is_empty() {
                let n = format!("{:02}", i + 1);
                let c = if wrong { t.error } else if here { t.signal } else { t.dim.fade(0.75) };
                write(&n, &number, c, GUTTER - 16.0 - measure(&n, &number), base);
            }
            let mut end = GUTTER + units(line) as f64 * measure("0", &fonts.input);
            if dressed.get(i) == Some(&true) {
                end = GUTTER;
                if let Some(b) = &s.input {
                    if s.row.within {
                        end += size * INDENT;
                        fill(rect(GUTTER + 2.0, top + 2.0, 1.0, s.up + s.down - 4.0), t.dim.fade(0.6), 0.0);
                    }
                    formula(b, &fonts, &t, Paint::Input, end, base);
                    end += b.width;
                    if let Some(r) = remark(line) {
                        let r = line[r..].trim_start_matches(['#', '/', ' ']);
                        let r = &fit(r, &small, width - RIGHT - end - size);
                        write(r, &small, t.dim, end + size, base);
                        end += size + measure(r, &small);
                    }
                } else if let Some(title) = line.trim_start().strip_prefix("##") {
                    let title = title.trim();
                    let f = fonts.get(Style::Roman, size * 1.45);
                    write(title, &f, t.ink, GUTTER, base);
                    let from = GUTTER + measure(title, &f) + size;
                    fill(rect(from, base - size * 0.36, (width - RIGHT - from).max(0.0), 1.0), t.line, 0.0);
                } else {
                    write(line.trim_start().trim_start_matches('#').trim(), &NSFont::systemFontOfSize(size * 0.88), t.unit, GUTTER, base);
                }
            }
            if s.slide.is_some() { self.draw_own_slider(i, &t, size) }
            if let (Some(r), Some(b)) = (self.plate(s, base, width), &s.output) {
                let (x, y) = (r.origin.x + size * 0.75, r.origin.y + size * 0.35 + b.up);
                if s.beside && r.origin.x - end > size * 2.0 {
                    // Dots lead from the question to the answer.
                    t.dim.fade(0.5).color().setFill();
                    let path = NSBezierPath::new();
                    let mut dot = r.origin.x - size * 0.8;
                    while dot > end + size * 0.8 { path.appendBezierPathWithRect(rect(dot, base - size * 0.28, 1.2, 1.2)); dot -= 6.0 }
                    path.fill();
                }
                if s.row.view == View::Pending {
                    formula(b, &fonts, &t, Paint::One(t.signal.fade(0.3)), x, y);
                } else {
                    // The answer appears out of the noise, from left to right.
                    let part = s.born.map_or(1.0, |b| b.elapsed().as_secs_f64() / 0.26).min(1.0);
                    NSGraphicsContext::saveGraphicsState_class();
                    if part < 1.0 {
                        let edge = r.size.width * part;
                        NSBezierPath::clipRect(rect(r.origin.x, r.origin.y - 8.0, edge, r.size.height + 16.0));
                    }
                    glowing(t.signal, t.glow, || formula(b, &fonts, &t, Paint::Output, x, y));
                    NSGraphicsContext::restoreGraphicsState_class();
                    if part < 1.0 {
                        let noise = bars::noise_line(beat + i as u64, 5);
                        let f = mono(size * 0.95);
                        let at = (r.origin.x + r.size.width * part).min(r.origin.x + r.size.width - 20.0);
                        write(&noise, &f, t.signal.fade(0.5), at, y);
                    }
                    if self.copied.get() == Some(i) {
                        let w = measure("COPIED", &number);
                        let cx = if s.beside { r.origin.x - w - 10.0 } else { r.origin.x + r.size.width + 10.0 };
                        write("COPIED", &number, t.question, cx, y);
                    }
                }
            } else if let Some(p) = &s.plot {
                let key = code(line);
                let window = self.windows.borrow().get(key).copied().unwrap_or_else(|| self.calm_window(i, p.window));
                let w = width - GUTTER - RIGHT;
                let mut from = base + s.down;
                let faint = !matches!(s.row.view, View::Plot(_) | View::Diagram(..));
                if let (Some(d), Some(scheme)) = (&s.diagram, &s.scheme) {
                    let k = scheme.scale(w);
                    let place = rect(GUTTER, from + size * hand::STRIP, scheme.width * k, scheme.height * k);
                    let hover = self.over.get().filter(|o| o.0 == i).map(|o| o.1);
                    wires::draw(scheme, d, p, place.origin, k, &wires::Look { t: &t, fonts: &fonts, size, hover, faint });
                    if !faint { self.draw_hand(&hand::Scene { line: i, place, k, scheme: scheme.clone(), diagram: d.clone() }, &t, &fonts, size) }
                    from += place.size.height + size * (1.2 + hand::STRIP);
                }
                let outer = rect(GUTTER, from, w, chart::height(w, size));
                let look = chart::Look { t: &t, fonts: &fonts, size, hover: self.hover.get(), faint, sliders: !s.knobs.is_empty() };
                let place = chart::draw(i, key, p, window, outer, &look);
                self.draw_knobs(i, &s.knobs, place.free, place.field, &t, &fonts, size);
                let mut plots = self.plots.borrow_mut();
                plots.retain(|o| o.line != i);
                plots.push(place);
            } else if s.row.view == View::Pending && self.waiting.get().is_some_and(|w| w.elapsed().as_millis() > 90) {
                write(&bars::noise_line(beat + i as u64 * 7, 9), &mono(size * 0.9), t.signal.fade(0.45), GUTTER + 4.0, base + s.down + size * 0.9);
            }
            if s.small.is_empty() || matches!(s.row.view, View::Error(_, true)) && !wrong { continue }
            let mut x = GUTTER + 2.0;
            let y = top + s.total - size * 0.72;
            for (word, hit) in &s.small {
                let w = measure(word, &small);
                if let Some(h) = hit {
                    let r = rect(x, y - size * 0.95, w + size * 1.1, size * 1.35);
                    fill(r, t.question.fade(0.12), size * 0.67);
                    frame(r, t.question.fade(0.45), size * 0.67);
                    hits.push((r, i, h.clone()));
                    write(word, &small, t.question, x + size * 0.55, y);
                    x += w + size * 1.1 + size * 0.5;
                } else {
                    let c = match s.row.view { View::Error(..) => if wrong { t.error } else { t.dim }, View::Ask { .. } => t.question, _ => t.dim };
                    write(word, &small, c, x, y);
                    x += w + size;
                }
            }
        }
        // Above everything else: the signal under the pointer
        if let Some((line, net, p)) = self.over.get() && let Some(s) = shown.get(line) && let (Some(d), Some(scheme)) = (&s.diagram, &s.scheme) && let Some(signal) = scheme.nets[net].signal {
            wires::glance(d, signal, p, rect(GUTTER, 0.0, width - GUTTER - RIGHT, 0.0), &wires::Look { t: &t, fonts: &fonts, size, hover: None, faint: false });
        }
        let new = *self.hits.borrow() != hits;
        *self.hits.borrow_mut() = hits;
        if new && let Some(w) = v.window() { w.invalidateCursorRectsForView(v) }
        if !self.drawn.replace(true) { time("first picture", self.started) }
    }
    /// The place in the text that belongs to a point in a formula.
    fn place_in_formula(&self, p: NSPoint) -> Option<usize> {
        let shown = self.shown.borrow();
        let text = self.text();
        let mut at = 0;
        for (i, (line, s)) in text.split('\n').zip(shown.iter()).enumerate() {
            let top = self.bases.borrow().get(i)? - s.up;
            if p.y >= top && p.y < top + s.total {
                let b = s.input.as_ref().filter(|_| self.dressed.borrow()[i])?;
                let code: Vec<char> = line.chars().take(line[..remark(line).unwrap_or(line.len())].trim_end().chars().count()).collect();
                let shift = if s.row.within { self.settings.borrow().size * INDENT } else { 0.0 };
                let k = (((p.x - GUTTER - shift) / b.width).clamp(0.0, 1.0) * code.len() as f64).round() as usize;
                return Some(at + units(&code[..k].iter().collect::<String>()));
            }
            at += units(line) + 1;
        }
        None
    }
    /// Only after a click: it may load something from the net.
    fn set_up_julia(&self) {
        self.sheet.borrow_mut().julia = julia::State::SettingUp;
        self.refresh();
        let folder = self.folder.join("julia");
        std::thread::spawn(move || {
            let done = julia::set_up(&folder);
            dispatch2::DispatchQueue::main().exec_async(move || if let Some(a) = app() {
                a.sheet.borrow_mut().julia = match done { Ok(()) => julia::State::Ready, Err(e) => julia::State::Failed(e) };
                a.refresh();
            });
        });
    }
    fn click(&self, p: NSPoint) -> bool {
        let Some((_, line, hit)) = self.hits.borrow().iter().rev().find(|h| inside(p, h.0)).cloned() else { return false };
        match hit {
            Hit::Copy => self.copy(line, false),
            Hit::Answer(q, _) if q == julia::SET_UP => self.set_up_julia(),
            Hit::Answer(q, a) => {
                self.sheet.borrow_mut().answer(&q, Some(&a));
                self.refresh();
            }
            Hit::Forget(q) => {
                self.sheet.borrow_mut().answer(&q, None);
                self.refresh();
            }
        }
        true
    }
    // ---- plots under the mouse
    fn plot_at(&self, p: NSPoint) -> Option<Place> {
        self.plots.borrow().iter().find(|l| l.part(p).is_some()).cloned()
    }
    fn plot_of(&self, line: usize) -> Option<Place> {
        self.plots.borrow().iter().find(|l| l.line == line).cloned()
    }
    fn look_at(&self, place: &Place, w: plot::Window) {
        self.windows.borrow_mut().insert(place.code.clone(), w);
        // The mouse may ask again before the next picture.
        for l in self.plots.borrow_mut().iter_mut().filter(|l| l.code == place.code) {
            l.window = w;
            self.view().setNeedsDisplayInRect(l.outer);
        }
        self.show_name();
    }
    fn original(&self, line: usize) {
        let Some(l) = self.plot_of(line) else { return };
        self.look_at(&l, l.plot.window);
        self.windows.borrow_mut().remove(&l.code);
        self.show_name();
    }
    fn grab(&self, p: NSPoint, clicks: isize) -> bool {
        let Some(l) = self.plot_at(p) else { return false };
        let part = l.part(p).unwrap_or(Part::Field);
        match (clicks, part) {
            (2, Part::Field) => self.original(l.line),
            (2, part) => self.look_at(&l, only(part, l.window, l.plot.window)),
            _ => self.drag.set(Some((l.line, part, p))),
        }
        true
    }
    fn drag_to(&self, p: NSPoint) -> bool {
        let Some((line, part, from)) = self.drag.get() else { return false };
        if let Some(l) = self.plot_of(line) {
            self.look_at(&l, only(part, l.window, l.moved(p.x - from.x, p.y - from.y)));
            self.hover.set(Some(p));
            self.drag.set(Some((line, part, p)));
        }
        true
    }
    fn closer(&self, p: NSPoint, k: f64, only_x: bool) -> bool {
        let Some(l) = self.plot_at(p) else { return false };
        let (x, y) = l.at(p);
        let (kx, ky) = match l.part(p) { Some(Part::X) => (k, 1.0), Some(Part::Y) => (1.0, k), _ => (k, if only_x { 1.0 } else { k }) };
        if let Some(w) = Plot::zoomed(&l.window, x, y, kx, ky) { self.look_at(&l, w) }
        true
    }
    /// Wheel or two fingers. Over the numbers of an axis they work on it; elsewhere they scroll the sheet, with ⌘ they zoom.
    fn wheel(&self, p: NSPoint, e: &NSEvent) -> bool {
        let keys = e.modifierFlags();
        let command = keys.contains(NSEventModifierFlags::Command);
        let part = self.plot_at(p).and_then(|l| l.part(p));
        // A scroll keeps its meaning to its end: an axis that comes under the pointer must not catch the sheet.
        let begins = e.phase().contains(NSEventPhase::Began) || self.wheel.get().is_none_or(|w| w.1.elapsed().as_millis() > 350);
        let ours = if begins { part.is_some_and(|k| k != Part::Field || command) } else { self.wheel.get().is_some_and(|w| w.0) };
        self.wheel.set(Some((ours, Instant::now())));
        if !ours { return false }
        // No gliding on after the fingers have left.
        if !e.momentumPhase().is_empty() { return true }
        let (dx, dy) = (e.scrollingDeltaX(), e.scrollingDeltaY());
        if part == Some(Part::X) && dx.abs() > dy.abs() {
            if let Some(l) = self.plot_at(p) { self.look_at(&l, l.moved(dx, 0.0)) }
            return true;
        }
        let k = (dy * if e.hasPreciseScrollingDeltas() { 0.006 } else { 0.12 }).clamp(-0.7, 0.7).exp();
        self.closer(p, k, keys.contains(NSEventModifierFlags::Option));
        true
    }
    /// The part of a plot under the pointer.
    fn wire_at(&self, p: NSPoint) -> Option<(usize, usize, NSPoint)> {
        self.scenes().iter().find_map(|s| {
            let (r, k) = (s.place, s.k);
            if !inside(p, rect(r.origin.x - 6.0, r.origin.y, r.size.width + 12.0, r.size.height)) { return None }
            s.scheme.net_at(((p.x - r.origin.x) / k, (p.y - r.origin.y) / k), 7.0 / k).map(|n| (s.line, n, p))
        })
    }
    fn hovers(&self, p: Option<NSPoint>) -> Option<Part> {
        let wire = p.and_then(|p| self.wire_at(p));
        let was = self.over.replace(wire);
        if wire != was {
            let size = self.settings.borrow().size;
            for (line, ..) in wire.iter().chain(&was) {
                if let Some(r) = self.scenes().iter().find(|s| s.line == *line).map(|s| s.place) {
                    self.view().setNeedsDisplayInRect(rect(0.0, r.origin.y - 4.0, self.view().bounds().size.width, r.size.height + size * 8.0));
                }
            }
        }
        let now = p.and_then(|p| self.plot_at(p));
        let old = self.hover.replace(p.filter(|_| now.is_some()));
        let before = old.and_then(|p| self.plot_at(p));
        let part = |l: &Option<Place>, p: Option<NSPoint>| l.as_ref().zip(p).and_then(|(l, p)| l.part(p));
        let (here, there) = (part(&now, p), part(&before, old));
        for l in [&now, &before].into_iter().flatten() { self.view().setNeedsDisplayInRect(l.outer) }
        if here != there {
            let say = |name: &str, text: &str| self.say(Some((name.into(), text.into())));
            match here {
                Some(Part::Field) => say("plot", "pinch or ⌘ scroll zooms, ⌥ only x · drag moves · double click: original view"),
                Some(Part::X) => say("axis x", "scroll or pinch zooms x · drag or swipe moves it · double click: original range"),
                Some(Part::Y) => say("axis y", "scroll or pinch zooms y · drag moves it · double click: original range"),
                None => self.hint(),
            }
        }
        here
    }
    fn write_window(&self, line: usize) {
        // The window of a diagram is its time, and that stands in its head.
        let Some(l) = self.plot_of(line).filter(|l| !l.plot.signals) else { return };
        let text = self.text();
        let Some(old) = text.split('\n').nth(line) else { return };
        let Some(new) = plot::with_arguments(old, &l.plot.arguments(&l.window)) else { return };
        let at = text.split('\n').take(line).map(|t| units(t) + 1).sum();
        self.put(&new, NSRange::new(at, units(old)));
    }
    fn copy_plot(&self, line: usize) {
        let Some(l) = self.plot_of(line) else { return };
        self.hovers(None);
        let v = self.view();
        // With the blocks above it
        let all = self.scenes().iter().find(|s| s.line == line).map_or(l.outer, |s| rect(l.outer.origin.x, s.place.origin.y, l.outer.size.width, l.outer.origin.y + l.outer.size.height - s.place.origin.y));
        let Some(rep) = v.bitmapImageRepForCachingDisplayInRect(all) else { return };
        v.cacheDisplayInRect_toBitmapImageRep(all, &rep);
        // SAFETY: no properties are needed for PNG
        let Some(png) = (unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }) else { return };
        let b = NSPasteboard::generalPasteboard();
        b.clearContents();
        b.setData_forType(Some(&png), unsafe { NSPasteboardTypePNG });
    }

    // ---- always ready
    fn make_ready(&self) {
        let on = self.settings.borrow().ready;
        // Given back first: the same key cannot be taken twice.
        self.hotkey.take();
        if on { *self.hotkey.borrow_mut() = HotKey::new() }
    }
    fn go(&self) {
        self.save();
        self.hide_list();
        NSApplication::sharedApplication(self.view().mtm()).hide(None);
    }
    fn come(&self) {
        let ns = NSApplication::sharedApplication(self.view().mtm());
        ns.unhide(None);
        let w = self.window.get().unwrap();
        if w.isMiniaturized() { w.deminiaturize(None) }
        w.makeKeyAndOrderFront(None);
        #[allow(deprecated)]
        ns.activateIgnoringOtherApps(true);
    }
    /// ⌃⌥N
    pub fn called(&self) {
        let ns = NSApplication::sharedApplication(self.view().mtm());
        if ns.isActive() && self.window.get().unwrap().isVisible() { self.go() } else { self.come() }
    }

    /// The tag of a menu item: a line counted from one, or 0 for the line of the cursor.
    fn line_of(&self, tag: isize) -> usize {
        if tag > 0 { return tag as usize - 1 }
        let caret = selection(self.view()).location;
        self.text().encode_utf16().take(caret).filter(|c| *c == 10).count()
    }
    fn copy(&self, line: usize, latex: bool) {
        let Some(t) = self.shown.borrow().get(line).and_then(|s| if latex { s.row.result.as_ref().map(|r| r.latex()) } else { s.row.text() }) else { return };
        let b = NSPasteboard::generalPasteboard();
        b.clearContents();
        b.setString_forType(&NSString::from_str(&t), unsafe { NSPasteboardTypeString });
        self.copied.set(Some(line));
        self.view().setNeedsDisplay(true);
        if let Some(d) = self.view().delegate() { let _: () = unsafe { msg_send![&*d, performSelector: sel!(uncopied), withObject: None::<&AnyObject>, afterDelay: 1.0f64] }; }
    }
    fn zoom(&self, by: isize) {
        let size = if by == 0 { 15.0 } else { (self.settings.borrow().size + by as f64).clamp(10.0, 36.0) };
        self.settings.borrow_mut().size = size;
        *self.fonts.borrow_mut() = Fonts::new(size);
        self.styled.borrow_mut().clear();
        self.arrange();
    }
    fn raise(&self) {
        let top = self.settings.borrow().on_top;
        self.window.get().unwrap().setLevel(if top { NSFloatingWindowLevel } else { NSNormalWindowLevel });
    }

    // ---- entering

    /// Puts text at the cursor; what is selected goes into the first □.
    pub fn insert(&self, text: &str) {
        let v = self.view();
        self.window.get().unwrap().makeFirstResponder(Some(v));
        let r = selection(v);
        let all = v.string();
        let chosen = all.substringWithRange(r).to_string();
        let mut text = if !chosen.is_empty() && chosen != "□" { text.replacen('□', &chosen, 1) } else { text.to_string() };
        let before = if r.location > 0 { all.substringWithRange(NSRange::new(r.location - 1, 1)).to_string().chars().next() } else { None };
        let word = text.chars().count() > 1 && text.starts_with(|c: char| c.is_alphabetic() || c == '[') && before.is_some_and(|c| c.is_alphanumeric() || c == ')');
        let unit = before.is_some_and(|c| c.is_ascii_digit()) && crate::units::known(&text) && text != "°";
        if word || unit { text.insert(0, ' ') }
        self.put(&text, r);
    }
    fn put(&self, text: &str, r: NSRange) {
        let v = self.view();
        self.typing.set(false);
        // Lines that read as before lose their spaces with the rest.
        if text.contains('\n') { self.styled.borrow_mut().clear() }
        unsafe { v.insertText_replacementRange(&NSString::from_str(text), r) };
        self.typing.set(false);
        self.hide_list();
        if let Some(i) = text.find('□') { v.setSelectedRange(NSRange::new(r.location + units(&text[..i]), 1)) }
    }
    /// The next □ of the line, or else the first.
    fn next_place(&self) -> bool {
        let v = self.view();
        let text: Vec<u16> = self.text().encode_utf16().collect();
        let r = selection(v);
        let start = text[..r.location].iter().rposition(|c| *c == 10).map_or(0, |i| i + 1);
        let end = text[r.location..].iter().position(|c| *c == 10).map_or(text.len(), |i| r.location + i);
        let find = |a: usize, b: usize| (a..b).find(|i| text[*i] == 0x25A1);
        let Some(i) = find((r.location + r.length).min(end), end).or_else(|| find(start, r.location)) else { return false };
        v.setSelectedRange(NSRange::new(i, 1));
        true
    }
    fn greek(&self) {
        let v = self.view();
        let r = selection(v);
        if r.location == 0 || r.length > 0 { return }
        let last = NSRange::new(r.location - 1, 1);
        let Some(g) = v.string().substringWithRange(last).to_string().chars().next().and_then(catalog::greek_for) else { return };
        self.put(g, last);
    }
    /// Keys with a meaning of their own.
    fn command(&self, c: Sel) -> bool {
        if self.hand_key(c) { return true }
        let list = self.list.get().filter(|l| l.0.isVisible());
        if let Some((_, l)) = list {
            let state = objc2::DefinedClass::ivars(&**l);
            if c == sel!(moveDown:) { l.step(1); return true }
            if c == sel!(moveUp:) { l.step(-1); return true }
            if c == sel!(cancelOperation:) || c == sel!(complete:) { self.hide_list(); return true }
            if c == sel!(insertTab:) || (c == sel!(insertNewline:) && state.chosen.get()) { self.accept(); return true }
            if c == sel!(insertNewline:) { self.hide_list(); return false }
        }
        if c == sel!(insertTab:) {
            // To the next place to fill, then out of the brackets.
            if self.next_place() { return true }
            let end = self.end_of_line();
            let v = self.view();
            let rest = v.string().substringWithRange(NSRange::new(selection(v).location, end - selection(v).location)).to_string();
            if rest.trim_start().starts_with([')', ']', ',']) { v.setSelectedRange(NSRange::new(end, 0)) } else { self.suggest() }
            return true;
        }
        // Return works out the whole line, wherever the cursor is in it; ⌥↩ splits the line.
        if c == sel!(insertNewline:) && !self.before_cursor().trim().is_empty() {
            self.view().setSelectedRange(NSRange::new(self.end_of_line(), 0));
            // The body of a diagram goes on by itself, and ends with an empty line.
            let line = self.before_cursor();
            let row = self.text()[..].encode_utf16().take(selection(self.view()).location).filter(|c| *c == 10).count();
            let within = self.shown.borrow().get(row).is_some_and(|s| s.row.within);
            if within || header(code(&line)).is_some() {
                unsafe { self.view().insertText_replacementRange(&NSString::from_str("\n  "), selection(self.view())) };
                return true;
            }
        } else if c == sel!(insertNewline:) && !self.before_cursor().is_empty() {
            let n = units(&self.before_cursor());
            let at = selection(self.view()).location;
            unsafe { self.view().insertText_replacementRange(&NSString::from_str(""), NSRange::new(at - n, n)) };
            return true;
        }
        c == sel!(complete:) && { self.suggest(); true }
    }
    fn end_of_line(&self) -> usize {
        let r = selection(self.view());
        let at = r.location + r.length;
        self.text().encode_utf16().skip(at).position(|c| c == 10).map_or(self.view().string().length(), |i| at + i)
    }
    /// The text of the line up to the cursor.
    fn before_cursor(&self) -> String {
        let r = selection(self.view());
        let text: Vec<u16> = self.text().encode_utf16().take(r.location).collect();
        let start = text.iter().rposition(|c| *c == 10).map_or(0, |i| i + 1);
        String::from_utf16_lossy(&text[start..])
    }
    fn suggest(&self) {
        let v = self.view();
        let (window, list) = self.list.get_or_init(|| bars::list(v.mtm()));
        let before = self.before_cursor();
        let Some((_, word, number)) = suggest::word(&before).filter(|_| selection(v).length == 0) else { return self.hide_list() };
        let own: Vec<String> = self.shown.borrow().iter().filter_map(|s| s.row.defines.clone()).collect();
        let items = suggest::find(&word, number, &own, &self.functions.borrow());
        // A finished word needs no list.
        if items.is_empty() || own.contains(&word) || (number && crate::units::known(&word)) { return self.hide_list() }
        let state = objc2::DefinedClass::ivars(&**list);
        *state.items.borrow_mut() = items;
        state.at.set(0);
        state.chosen.set(false);
        let at = NSRange::new(selection(v).location - units(&word), 1);
        // SAFETY: NSTextView has this method of NSTextInputClient
        let place: NSRect = unsafe { msg_send![v, firstRectForCharacterRange: at, actualRange: std::ptr::null_mut::<NSRange>()] };
        let size = list.size();
        let screen = self.window.get().unwrap().screen().map(|s| s.visibleFrame());
        let mut y = place.origin.y - size.height - 8.0;
        if screen.is_some_and(|s| y < s.origin.y) { y = place.origin.y + place.size.height + 8.0 }
        window.setFrame_display(rect(place.origin.x - 16.0, y, size.width, size.height), true);
        list.setNeedsDisplay(true);
        if !window.isVisible() { unsafe { self.window.get().unwrap().addChildWindow_ordered(window, NSWindowOrderingMode::Above) } }
    }
    fn hide_list(&self) {
        if let Some((w, _)) = self.list.get() && w.isVisible() {
            self.window.get().unwrap().removeChildWindow(w);
            w.orderOut(None);
        }
    }
    pub fn accept(&self) {
        let Some((_, list)) = self.list.get() else { return };
        let state = objc2::DefinedClass::ivars(&**list);
        let Some(s) = state.items.borrow().get(state.at.get()).cloned() else { return };
        let Some((_, word, _)) = suggest::word(&self.before_cursor()) else { return self.hide_list() };
        let end = selection(self.view()).location;
        let n = units(&word);
        // The bracket may be there already.
        let next = self.text().encode_utf16().nth(end);
        let text = if next == Some(40) { s.insert.split('(').next().unwrap() } else { &s.insert };
        self.put(text, NSRange::new(end - n, n));
        self.hint();
    }

    // ---- around the sheet

    /// Shows what a key of the panel means.
    pub fn say(&self, hint: Option<(String, String)>) {
        let Some(s) = self.status.get() else { return };
        *objc2::DefinedClass::ivars(&**s).hint.borrow_mut() = hint;
        s.setNeedsDisplay(true);
    }
    /// The function around the cursor, for the status line.
    fn hint(&self) {
        let Some(s) = self.status.get() else { return };
        let call = suggest::inside_call(&self.before_cursor()).and_then(|(name, arg)| {
            let same = |f: &&Function| f.name == name || crate::expr::canonical(&f.name) == crate::expr::canonical(&name);
            self.functions.borrow().iter().find(|f| f.name == name).or(self.functions.borrow().iter().find(same)).map(|f| (f.call.clone(), f.about.clone(), arg))
        });
        *objc2::DefinedClass::ivars(&**s).call.borrow_mut() = call;
        s.setNeedsDisplay(true);
    }
    pub fn zone(&self) -> Option<(u32, String)> {
        self.shown.borrow().iter().rev().find_map(|s| theme::zone(&s.row.text()?))
    }
    pub fn maxima_state(&self, t: &Theme) -> (String, Rgb) {
        let (setting_up, julia) = { let s = self.sheet.borrow(); (s.julia == julia::State::SettingUp, !s.tasks.borrow().is_empty()) };
        if (setting_up || julia) && let Some(w) = self.waiting.get() {
            return (format!("JULIA {}{:.1} s", if setting_up { "SETS UP " } else { "" }, w.elapsed().as_secs_f64()), t.question);
        }
        if !self.has_maxima { return ("NO MAXIMA".into(), t.error) }
        match self.waiting.get() {
            Some(w) => (format!("MAXIMA {:.1} s", w.elapsed().as_secs_f64()), t.question),
            None if self.julia.awake() => (if self.maxima.awake() { "MAXIMA · JULIA" } else { "JULIA" }.into(), t.signal),
            None if self.maxima.awake() => ("MAXIMA".into(), t.signal),
            None => ("MAXIMA ASLEEP".into(), t.dim),
        }
    }
    pub fn search_text(&self) -> String {
        self.side.get().map(|s| s.2.stringValue().to_string()).unwrap_or_default()
    }
    fn end_search(&self) -> bool {
        self.side.get().unwrap().2.setStringValue(&NSString::from_str(""));
        self.fill_panel();
        self.window.get().unwrap().makeFirstResponder(Some(self.view()));
        true
    }
    fn fill_panel(&self) {
        if !self.settings.borrow().panel || !self.drawn.get() { return }
        let Some((side, keys, _)) = self.side.get() else { return };
        let tab = self.settings.borrow().tab;
        objc2::DefinedClass::ivars(&**side).tab.set(tab);
        keys.arrange(tab, &self.search_text());
        side.setNeedsDisplay(true);
    }
    pub fn tab(&self, i: usize) {
        self.settings.borrow_mut().tab = i;
        self.side.get().unwrap().2.setStringValue(&NSString::from_str(""));
        self.fill_panel();
    }
    pub fn toggle_panel(&self) {
        let on = !self.settings.borrow().panel;
        self.settings.borrow_mut().panel = on;
        self.place();
        self.fill_panel();
    }
    /// Shares the window between sheet, panel and status line.
    fn place(&self) {
        let (Some(w), Some(scroll), Some(side), Some(status)) = (self.window.get(), self.scroll.get(), self.side.get(), self.status.get()) else { return };
        let b = w.contentView().unwrap().bounds().size;
        let panel = self.settings.borrow().panel;
        let right = if panel { panel::WIDTH } else { 0.0 };
        side.0.setHidden(!panel);
        side.0.setFrame(rect(b.width - panel::WIDTH, bars::STATUS, panel::WIDTH, b.height - bars::STATUS));
        scroll.setFrame(rect(0.0, bars::STATUS, b.width - right, b.height - bars::STATUS));
        status.setFrame(rect(0.0, 0.0, b.width, bars::STATUS));
        self.view().setFrameSize(NSSize::new(scroll.contentSize().width, self.view().frame().size.height));
        self.arrange();
        status.setNeedsDisplay(true);
    }
    /// Puts the colours of the theme on.
    fn wear(&self) {
        let t = theme::by_name(&self.settings.borrow().theme);
        self.theme.set(t);
        let w = self.window.get().unwrap();
        // SAFETY: names of AppKit
        w.setAppearance(NSAppearance::appearanceNamed(unsafe { if t.dark { NSAppearanceNameDarkAqua } else { NSAppearanceNameAqua } }).as_deref());
        w.setBackgroundColor(Some(&t.panel.color()));
        let v = self.view();
        v.setBackgroundColor(&t.back.color());
        self.scroll.get().unwrap().setBackgroundColor(&t.back.color());
        v.setInsertionPointColor(Some(&t.signal.color()));
        let chosen = t.signal.fade(0.25).color();
        unsafe { v.setSelectedTextAttributes(&NSDictionary::from_slices(&[NSBackgroundColorAttributeName], &[&*chosen as &AnyObject])) };
        self.styled.borrow_mut().clear();
        self.arrange();
        self.fill_panel();
        self.status.get().unwrap().setNeedsDisplay(true);
    }
    /// The functions of Maxima are read from its manual, away from the main thread.
    fn read_manual(&self) {
        let Some(program) = maxima::program() else { return };
        let kept = self.folder.join("manual.txt");
        std::thread::spawn(move || {
            let all = catalog::maxima_functions(&program, &kept);
            dispatch2::DispatchQueue::main().exec_async(move || {
                let Some(a) = app() else { return };
                a.sheet.borrow_mut().external = Rc::new(all.iter().map(|f| (f.name.clone(), f.package.clone())).collect());
                let own = catalog::own();
                let more = all.into_iter().filter(|f| !own.iter().any(|o| crate::expr::canonical(&o.name) == crate::expr::canonical(&f.name)));
                *a.functions.borrow_mut() = own.iter().cloned().chain(more).collect();
                a.refresh();
                a.fill_panel();
                time("manual", a.started);
            });
        });
    }

    /// Checks from outside: lines of commands, one every 0.15 s. Not in the released app.
    #[cfg(debug_assertions)]
    fn step(&self) {
        let Some(c) = (if self.script.borrow().is_empty() { None } else { Some(self.script.borrow_mut().remove(0)) }) else { return };
        let (word, rest) = c.split_once(' ').unwrap_or((&c, ""));
        let v = self.view();
        match word {
            "set" => self.replace(&rest.replace("\\n", "\n")),
            "type" => rest.replace("\\n", "\n").chars().for_each(|c| unsafe { v.insertText_replacementRange(&NSString::from_str(&c.to_string()), selection(v)) }),
            "caret" => v.setSelectedRange(NSRange::new(rest.parse().unwrap(), 0)),
            "do" => {
                let i = NSMenuItem::new(v.mtm());
                let _: bool = unsafe { msg_send![&NSApplication::sharedApplication(v.mtm()), sendAction: Sel::register(&std::ffi::CString::new(rest).unwrap()), to: None::<&AnyObject>, from: &*i] };
            }
            "zoom" => self.zoom(rest.parse().unwrap()),
            "width" => {
                let w = self.window.get().unwrap();
                w.setContentSize(NSSize::new(rest.parse().unwrap(), w.frame().size.height));
            }
            "click" => {
                let (line, n) = rest.split_once(' ').unwrap();
                let (line, n): (usize, usize) = (line.parse().unwrap(), n.parse().unwrap());
                let p = self.hits.borrow().iter().filter(|h| h.1 == line).nth(n).map(|h| NSPoint::new(h.0.origin.x + 5.0, h.0.origin.y + 5.0));
                println!("click {}", p.is_some_and(|p| self.click(p)));
            }
            "print" => {
                for s in self.shown.borrow().iter() { println!("{:?} | {} | {:?}", std::mem::discriminant(&s.row.view), s.row.text().unwrap_or_default(), s.small.iter().map(|s| &s.0).collect::<Vec<_>>()) }
                println!("text {:?}", self.text());
            }
            "pasteboard" => println!("{:?}", NSPasteboard::generalPasteboard().stringForType(unsafe { NSPasteboardTypeString }).map(|s| s.to_string())),
            "shot" => picture_of(&self.window.get().unwrap().contentView().unwrap(), rest),
            "" => {}
            "calm" => { self.calm.set(rest == "on"); self.dress(false); v.setNeedsDisplay(true) }
            "press" => {
                // Real key events: ⇥ ↩ ⎋ ↓ ↑ ← stand for their keys
                let w = self.window.get().unwrap();
                for c in rest.chars() {
                    let (s, code) = match c { '⇥' => ("\t", 48), '↩' => ("\r", 36), '⎋' => ("\u{1b}", 53), '↓' => ("\u{f701}", 125), '↑' => ("\u{f700}", 126), '←' => ("\u{f702}", 123), _ => ("", 0) };
                    let s = NSString::from_str(&if s.is_empty() { c.to_string() } else { s.to_string() });
                    let e = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(NSEventType::KeyDown, NSPoint::ZERO, NSEventModifierFlags::empty(), 0.0, w.windowNumber(), None, &s, &s, false, code);
                    if let Some(e) = e { w.sendEvent(&e) }
                }
            }
            "mouse" => {
                let (x, y) = rest.split_once(' ').unwrap();
                let w = self.window.get().unwrap();
                let p = NSPoint::new(x.parse().unwrap(), w.contentView().unwrap().bounds().size.height - y.parse::<f64>().unwrap());
                let event = |t| NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(t, p, NSEventModifierFlags::empty(), 0.0, w.windowNumber(), None, 0, 1, 1.0).unwrap();
                NSApplication::sharedApplication(v.mtm()).postEvent_atStart(&event(NSEventType::LeftMouseUp), false);
                w.sendEvent(&event(NSEventType::LeftMouseDown));
                println!("cursor {:?}", selection(v));
            }
            // Events for the view, as an inactive window would swallow them: hover line x y, drag line x y dx dy, double line x y; x and y from 0 to 1 in the field of the plot
            "hover" | "drag" | "double" => {
                let mut n: Vec<f64> = rest.split(' ').map(|n| n.parse().unwrap()).collect();
                let w = self.window.get().unwrap();
                let high = w.contentView().unwrap().bounds().size.height;
                let f = self.plot_of(n.remove(0) as usize).unwrap().field;
                let p = v.convertPoint_toView(NSPoint::new(f.origin.x + f.size.width * n[0], f.origin.y + f.size.height * n[1]), None);
                (n[0], n[1]) = (p.x, high - p.y);
                let send = |t, x: f64, y: f64, clicks| { let e = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(t, NSPoint::new(x, high - y), NSEventModifierFlags::empty(), 0.0, w.windowNumber(), None, 0, clicks, 1.0).unwrap(); match t { NSEventType::LeftMouseDown => v.mouseDown(&e), NSEventType::LeftMouseUp => v.mouseUp(&e), _ => v.mouseDragged(&e) } };
                if word == "hover" { v.mouseMoved(&NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(NSEventType::MouseMoved, NSPoint::new(n[0], high - n[1]), NSEventModifierFlags::empty(), 0.0, w.windowNumber(), None, 0, 0, 0.0).unwrap()) }
                if word == "drag" {
                    send(NSEventType::LeftMouseDown, n[0], n[1], 1);
                    for k in 1..=10 { send(NSEventType::LeftMouseDragged, n[0] + n[2] * k as f64 / 10.0, n[1] + n[3] * k as f64 / 10.0, 1) }
                    send(NSEventType::LeftMouseUp, n[0] + n[2], n[1] + n[3], 1);
                }
                if word == "double" { send(NSEventType::LeftMouseDown, n[0], n[1], 2); send(NSEventType::LeftMouseUp, n[0], n[1], 2) }
            }
            // A wheel without phases: scroll line x y dx dy
            "scroll" => {
                let n: Vec<f64> = rest.split(' ').map(|n| n.parse().unwrap()).collect();
                let f = self.plot_of(n[0] as usize).unwrap().field;
                let p = NSPoint::new(f.origin.x + f.size.width * n[1], f.origin.y + f.size.height * n[2]);
                let e = objc2_core_graphics::CGEvent::new_scroll_wheel_event2(None, objc2_core_graphics::CGScrollEventUnit::Pixel, 2, n[4] as i32, n[3] as i32, 0).unwrap();
                println!("scroll {}", self.wheel(p, &NSEvent::eventWithCGEvent(&e).unwrap()));
            }
            "closer" => {
                let n: Vec<f64> = rest.split(' ').map(|n| n.parse().unwrap()).collect();
                let l = self.plot_of(n[0] as usize).unwrap();
                let p = NSPoint::new(l.field.origin.x + l.field.size.width * n[2], l.field.origin.y + l.field.size.height * n[3]);
                println!("closer {}", self.closer(p, n[1], false));
            }
            "ready" => { self.settings.borrow_mut().ready = rest == "on"; self.make_ready(); println!("key taken {}", self.hotkey.borrow().is_some()) }
            "saveto" => println!("saved {} title {:?}", self.save_to(rest), self.window.get().unwrap().title()),
            "open" => { self.open(rest); println!("title {:?} edited {}", self.window.get().unwrap().title(), self.window.get().unwrap().isDocumentEdited()) }
            "export" => self.export(rest, if rest.ends_with(".md") { Format::Markdown } else { Format::Latex }),
            "called" => self.called(),
            "close" => self.window.get().unwrap().performClose(None),
            "bottom" => {
                // How far the sheet goes, how far its last line goes, and what the window shows of it.
                let clip = self.scroll.get().unwrap().contentView().bounds();
                println!("sheet {:.0} last line {:.0} seen {:.0}..{:.0}", v.frame().size.height, self.foot(self.shown.borrow().len() - 1).unwrap_or(0.0), clip.origin.y, clip.origin.y + clip.size.height);
            }
            "over" => {
                // over LINE SIGNAL: the pointer on its block
                let (line, name) = rest.split_once(' ').unwrap();
                let hand::Scene { place: r, k, scheme: s, .. } = self.scenes().into_iter().find(|s| s.line == line.parse::<usize>().unwrap()).unwrap();
                let d = self.shown.borrow()[line.parse::<usize>().unwrap()].diagram.clone().unwrap();
                let i = d.blocks.iter().position(|b| b.signal.is_some_and(|x| d.signals[x].name == name)).unwrap();
                let _ = self.hovers(Some(NSPoint::new(r.origin.x + s.blocks[i].x * k, r.origin.y + s.blocks[i].y * k)));
                println!("over {:?}", self.over.get());
            }
            "text" => println!("{:?} chosen {:?}", self.text(), selection(v)),
            "undo" => if let Some(u) = v.undoManager() { println!("undo {}", u.canUndo()); u.undo() },
            // menu LINE what TOOL: the tool of the menu that opens there
            "menu" => {
                let w: Vec<&str> = rest.split(' ').collect();
                let m = self.scheme_menu(self.point_of(w[0].parse().unwrap(), w[1])).unwrap();
                println!("menu {:?}", m.itemArray().iter().map(|i| i.title().to_string()).collect::<Vec<_>>());
                match w[2] { "tidy" => self.tidy(), "text" => self.menu_text(), "delete" => self.menu_delete(), n => self.menu_tool(n.parse().unwrap()) }
            }
            // slide LINE from to [hold]: drags its slider, from 0 to 1; slidenear LINE: the pointer on it
            "slide" => {
                let w: Vec<&str> = rest.split(' ').collect();
                let line = w[0].parse().unwrap();
                let (a, b): (f64, f64) = (w[1].parse().unwrap(), w[2].parse().unwrap());
                let send = |t, p: NSPoint| { let e = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(t, v.convertPoint_toView(p, None), NSEventModifierFlags::empty(), 0.0, self.window.get().unwrap().windowNumber(), None, 0, 1, 1.0).unwrap(); match t { NSEventType::LeftMouseDown => v.mouseDown(&e), NSEventType::LeftMouseUp => v.mouseUp(&e), _ => v.mouseDragged(&e) } };
                let (p, q) = (self.slider_point(line, a), self.slider_point(line, b));
                send(NSEventType::LeftMouseDown, p);
                let t = Instant::now();
                for k in 1..=20 { send(NSEventType::LeftMouseDragged, NSPoint::new(p.x + (q.x - p.x) * k as f64 / 20.0, p.y)) }
                println!("slide {:.1} ms a step", t.elapsed().as_secs_f64() * 50.0);
                if w.get(3) != Some(&"hold") { send(NSEventType::LeftMouseUp, q) }
            }
            "slidenear" => println!("near {}", self.slide_near(Some(self.slider_point(rest.parse().unwrap(), 0.5)))),
            "contents" => println!("{}", self.contents()),
            // Ends the event, as every click does: what can be undone is grouped by events
            "event" => if let Some(e) = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(NSEventType::ApplicationDefined, NSPoint::ZERO, NSEventModifierFlags::empty(), 0.0, 0, None, 0, 0, 0) { NSApplication::sharedApplication(v.mtm()).postEvent_atStart(&e, false) },
            // On a diagram: pull LINE from to, pick LINE what, twice LINE what, point LINE what, key NAME, blocks LINE
            "pull" | "hold" | "pick" | "twice" | "point" => {
                let w: Vec<&str> = rest.split(' ').collect();
                let line = w[0].parse().unwrap();
                let (a, b) = (self.point_of(line, w[1]), w.get(2).map(|b| self.point_of(line, b)));
                let send = |t, p: NSPoint, clicks| { let e = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(t, v.convertPoint_toView(p, None), NSEventModifierFlags::empty(), 0.0, self.window.get().unwrap().windowNumber(), None, 0, clicks, 1.0).unwrap(); match t { NSEventType::LeftMouseDown => v.mouseDown(&e), NSEventType::LeftMouseUp => v.mouseUp(&e), NSEventType::MouseMoved => v.mouseMoved(&e), _ => v.mouseDragged(&e) } };
                if word == "point" { return send(NSEventType::MouseMoved, a, 0) }
                send(NSEventType::LeftMouseDown, a, if word == "twice" { 2 } else { 1 });
                if let Some(b) = b { let t = Instant::now(); for k in 1..=10 { let k = k as f64 / 10.0; send(NSEventType::LeftMouseDragged, NSPoint::new(a.x + (b.x - a.x) * k, a.y + (b.y - a.y) * k), 1) } println!("{word} {:.1} ms a step", t.elapsed().as_secs_f64() * 100.0) }
                if word != "hold" { send(NSEventType::LeftMouseUp, b.unwrap_or(a), 1) }
            }
            "blocks" => { let s = self.scenes(); let s = s.iter().find(|s| s.line == rest.parse::<usize>().unwrap()).unwrap(); for (i, b) in s.diagram.blocks.iter().enumerate() { println!("{i} {:?} {:?} {}", b.kind, b.inputs, s.diagram.key(i)) } }
            "state" => println!("hidden {} active {}", NSApplication::sharedApplication(v.mtm()).isHidden(), NSApplication::sharedApplication(v.mtm()).isActive()),
            "write" => self.write_window(rest.parse().unwrap()),
            "copyplot" => { self.copy_plot(rest.parse().unwrap()); println!("png {:?}", NSPasteboard::generalPasteboard().dataForType(unsafe { NSPasteboardTypePNG }).map(|d| d.len())) }
            "windows" => for l in self.plots.borrow().iter() { println!("{} {:?} at {:?}", l.line, l.window, l.field) },
            "tab" => self.tab(rest.parse().unwrap()),
            "panel" => self.toggle_panel(),
            // Scrollers as they are with a mouse, or if the system always shows them
            "wide" => { let s = self.side.get().unwrap().1.enclosingScrollView().unwrap(); s.setScrollerStyle(objc2_app_kit::NSScrollerStyle::Legacy); println!("room {}", s.contentSize().width) }
            "theme" => { self.settings.borrow_mut().theme = rest.into(); self.wear() }
            "search" => { self.side.get().unwrap().2.setStringValue(&NSString::from_str(rest)); self.fill_panel() }
            "insert" => self.insert(rest),
            "key" => { if !self.command(Sel::register(&std::ffi::CString::new(rest).unwrap())) { println!("not taken: {rest}") } }
            "greek" => self.greek(),
            "list" => println!("{:?} {:?}", self.list.get().unwrap().0.isVisible(), objc2::DefinedClass::ivars(&*self.list.get().unwrap().1).items.borrow().iter().take(6).map(|s| s.insert.clone()).collect::<Vec<_>>()),
            "listshot" => picture_of(&self.list.get().unwrap().1, rest),
            "quit" => NSApplication::sharedApplication(v.mtm()).terminate(None),
            _ => panic!("unknown step {word}"),
        }
    }
}
#[cfg(debug_assertions)]
fn picture_of(v: &NSView, path: &str) {
    let rep = v.bitmapImageRepForCachingDisplayInRect(v.bounds()).unwrap();
    v.cacheDisplayInRect_toBitmapImageRep(v.bounds(), &rep);
    let png = unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }.unwrap();
    std::fs::write(path, png.to_vec()).unwrap();
}
/// Colours for the text of a line: start, length in UTF-16, colour.
fn colours(line: &str, t: &Theme) -> Vec<(usize, usize, Rgb)> {
    let mut out = vec![];
    let end = remark(line).unwrap_or(line.len());
    let c: Vec<char> = line[..end].chars().collect();
    let mut at = 0;
    let mut i = 0;
    while i < c.len() {
        let from = i;
        let color = if c[i].is_alphabetic() || c[i] == '_' {
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') { i += 1 }
            if c[i..].iter().find(|c| **c != ' ') == Some(&'(') && i - from > 1 { t.function } else { t.name_ink }
        } else {
            i += 1;
            if c[from].is_ascii_digit() || c[from] == '.' { t.ink } else if c[from] == '□' { t.question } else { t.sign }
        };
        let n = units(&c[from..i].iter().collect::<String>());
        if color != t.ink { out.push((at, n, color)) }
        at += n;
    }
    if end < line.len() { out.push((at, units(&line[end..]), t.dim)) }
    out
}

/// With NUMOGRAM_TIME set, says how long things take.
fn time(what: &str, since: Instant) {
    if std::env::var_os("NUMOGRAM_TIME").is_some() { eprintln!("{what}: {:.1} ms", since.elapsed().as_secs_f64() * 1000.0) }
}
fn item(m: &NSMenu, title: &str, action: Sel, key: &str, tag: isize) {
    // SAFETY: the actions exist in the delegate or in the responders of AppKit
    let i = unsafe { m.addItemWithTitle_action_keyEquivalent(&NSString::from_str(title), Some(action), &NSString::from_str(key)) };
    i.setTag(tag);
}
fn line_between(m: &NSMenu) {
    m.addItem(&NSMenuItem::separatorItem(m.mtm()));
}
fn menus(mtm: MainThreadMarker) -> Retained<NSMenu> {
    let bar = NSMenu::new(mtm);
    let menu = |title: &str| {
        let m = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(title));
        let i = NSMenuItem::new(mtm);
        i.setSubmenu(Some(&m));
        bar.addItem(&i);
        m
    };
    let line = |m: &NSMenu| m.addItem(&NSMenuItem::separatorItem(mtm));
    let m = menu("Numogram");
    item(&m, "About Numogram", sel!(orderFrontStandardAboutPanel:), "", 0);
    line(&m);
    item(&m, "Stay Ready, Call with ⌃⌥N", sel!(stayReady:), "", 0);
    line(&m);
    item(&m, "Hide Numogram", sel!(hide:), "h", 0);
    item(&m, "Quit Numogram", sel!(terminate:), "q", 0);
    let m = menu("File");
    item(&m, "New Notebook", sel!(newSheet:), "n", 0);
    item(&m, "Open…", sel!(openSheet:), "o", 0);
    let recent = NSMenuItem::new(mtm);
    recent.setTitle(&NSString::from_str("Open Recent"));
    recent.setSubmenu(Some(&NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str("Open Recent"))));
    m.addItem(&recent);
    line(&m);
    item(&m, "Save", sel!(saveSheet:), "s", 0);
    item(&m, "Save As…", sel!(saveSheetAs:), "S", 0);
    line(&m);
    item(&m, "Export to Markdown…", sel!(exportSheet:), "", 0);
    item(&m, "Export to LaTeX…", sel!(exportSheet:), "", 1);
    line(&m);
    item(&m, "Close", sel!(performClose:), "w", 0);
    let m = menu("Edit");
    item(&m, "Undo", sel!(undo:), "z", 0);
    item(&m, "Redo", sel!(redo:), "Z", 0);
    line(&m);
    for (t, s, k) in [("Cut", sel!(cut:), "x"), ("Copy", sel!(copy:), "c"), ("Paste", sel!(paste:), "v"), ("Select All", sel!(selectAll:), "a")] { item(&m, t, s, k, 0) }
    line(&m);
    item(&m, "Copy Result", sel!(copyResult:), "C", 0);
    item(&m, "Copy Result as LaTeX", sel!(copyLatex:), "", 0);
    let m = menu("Insert");
    for (i, (_, name)) in panel::TABS.iter().enumerate() { item(&m, name, sel!(openTab:), &(i + 1).to_string(), i as isize) }
    line(&m);
    item(&m, "Search…", sel!(search:), "f", 0);
    let greek = NSMenuItem::new(mtm);
    greek.setTitle(&NSString::from_str("Letter to Greek"));
    unsafe { greek.setAction(Some(sel!(greek:))) };
    greek.setKeyEquivalent(&NSString::from_str("g"));
    greek.setKeyEquivalentModifierMask(NSEventModifierFlags::Control);
    m.addItem(&greek);
    let m = menu("View");
    item(&m, "Panel", sel!(togglePanel:), "\\", 0);
    item(&m, "Formulas in the Place of Text", sel!(formulas:), "/", 0);
    line(&m);
    for t in [theme::K_SPACE, theme::PAPER] { item(&m, t.name, sel!(theme:), "", 0) }
    line(&m);
    for d in [6, 12, 20, 30, 50] { item(&m, &format!("{d} Digits"), sel!(digits:), "", d) }
    line(&m);
    item(&m, "Bigger", sel!(resize:), "+", 1);
    item(&m, "Smaller", sel!(resize:), "-", -1);
    item(&m, "Actual Size", sel!(resize:), "0", 0);
    line(&m);
    item(&m, "Keep on Top", sel!(onTop:), "t", 0);
    let m = menu("Window");
    item(&m, "Minimize", sel!(performMiniaturize:), "m", 0);
    let m = menu("Help");
    item(&m, "Sheet with Examples", sel!(examples:), "", 0);
    bar
}

pub fn run() {
    let started = Instant::now();
    // The first text of a process loads the fonts of the system: done here while AppKit gets up.
    std::thread::spawn(|| objc2::rc::autoreleasepool(|_| {
        let f = Fonts::new(15.0);
        measure("0", &f.input);
        for style in [Style::Roman, Style::Italic] { f.width("x∫≔Ω", style, 19.5); }
    }));
    let mtm = MainThreadMarker::new().expect("the main thread");
    let folder = std::env::var_os("NUMOGRAM_FOLDER").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").expect("a home folder")).join("Library/Application Support/local.numogram"));
    std::fs::create_dir_all(&folder).expect("a folder for the sheet");
    let settings: Settings = std::fs::read(folder.join("settings.json")).ok().and_then(|t| serde_json::from_slice(&t).ok()).unwrap_or_default();
    let text = std::fs::read_to_string(folder.join("sheet.txt")).unwrap_or_else(|_| EXAMPLES.into());

    time("files", started);
    let ns = NSApplication::sharedApplication(mtm);
    time("AppKit", started);
    ns.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    time("policy", started);
    ns.setMainMenu(Some(&menus(mtm)));
    time("menus", started);
    // SAFETY: init of NSObject
    let delegate: Retained<Delegate> = unsafe { msg_send![Delegate::alloc(mtm), init] };
    ns.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));

    let maxima = Maxima::new(folder.join("maxima"), |query, reply| {
        dispatch2::DispatchQueue::main().exec_async(move || {
            if let Some(a) = app() {
                a.sheet.borrow_mut().learn(query, reply);
                a.refresh();
            }
        });
    });
    let julia = Julia::new(folder.join("julia"), |task, reply| {
        dispatch2::DispatchQueue::main().exec_async(move || if let Some(a) = app() {
            {
                let mut s = a.sheet.borrow_mut();
                // A slider asks for hundreds; those of this text stay.
                if s.courses.len() > 30 { s.courses.clear() }
                s.courses.insert(task, reply);
            }
            a.refresh();
        });
    });
    let a = Rc::new(App {
        julia, asked: RefCell::default(),
        sheet: RefCell::new(Sheet { julia: julia::state(&folder.join("julia")), digits: settings.digits, answers: settings.answers.clone(), cache: settings.cache.clone(), ..Default::default() }),
        fonts: RefCell::new(Fonts::new(settings.size)),
        theme: Cell::new(theme::by_name(&settings.theme)),
        functions: RefCell::new(catalog::own()),
        has_maxima: maxima::program().is_some(),
        folder, maxima, started,
        shown: RefCell::default(), styled: RefCell::default(), bases: RefCell::default(), dressed: RefCell::default(), before_first: Cell::new(0.0), edited: Cell::new(None),
        plots: RefCell::default(), windows: RefCell::new(settings.windows.clone()), hover: Cell::new(None), least: Cell::new(0.0), hand: Hand::new(settings.places.clone()), sliders: Default::default(), over: Cell::new(None), drag: Cell::new(None), wheel: Cell::new(None), fetching: Cell::new(false), fetched: Cell::new(None), hotkey: RefCell::new(None),
        hits: RefCell::default(), copied: Cell::new(None), pulse: RefCell::default(), waiting: Cell::new(None), typing: Cell::new(false),
        window: OnceCell::new(), view: OnceCell::new(), scroll: OnceCell::new(), side: OnceCell::new(), status: OnceCell::new(), list: OnceCell::new(),
        drawn: Cell::new(false), delegate: delegate.clone(),
        #[cfg(debug_assertions)]
        script: RefCell::new(std::env::var("NUMOGRAM_SCRIPT").ok().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| t.lines().map(str::to_string).collect()).unwrap_or_default()),
        #[cfg(debug_assertions)]
        calm: Cell::new(false),
        settings: RefCell::new(settings),
    });
    APP.with(|c| drop(c.set(a.clone())));

    let style = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable | NSWindowStyleMask::Resizable;
    let rect = NSRect::new(NSPoint::ZERO, NSSize::new(1000.0, 720.0));
    let window = unsafe { NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(mtm), rect, style, NSBackingStoreType::Buffered, false) };
    unsafe { window.setReleasedWhenClosed(false) };
    time("frame", started);
    window.setTitle(&NSString::from_str("Numogram"));
    window.setMinSize(NSSize::new(560.0, 300.0));
    window.setTitlebarAppearsTransparent(true);
    window.setTabbingMode(NSWindowTabbingMode::Disallowed);
    window.center();
    let frame = a.settings.borrow().window;
    if let Some([x, y, w, h]) = frame {
        let f = NSRect::new(NSPoint::new(x, y), NSSize::new(w, h));
        // A display that is gone must not take the window along.
        let seen = NSScreen::screens(mtm).iter().any(|s| { let s = s.visibleFrame(); x + 60.0 < s.origin.x + s.size.width && x + w > s.origin.x + 60.0 && y + h > s.origin.y + 40.0 && y + h <= s.origin.y + s.size.height + 40.0 });
        if seen { window.setFrame_display(f, false) }
    }
    window.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));

    let scroll = NSScrollView::initWithFrame(NSScrollView::alloc(mtm), rect);
    scroll.setHasVerticalScroller(true);
    scroll.setAutohidesScrollers(true);
    let inner = scroll.contentSize();
    time("scroll", started);
    // The older text system: its line fragments say where to draw.
    let storage = NSTextStorage::new();
    let manager = NSLayoutManager::new();
    storage.addLayoutManager(&manager);
    let container = NSTextContainer::initWithSize(NSTextContainer::alloc(), NSSize::new(inner.width - GUTTER - RIGHT, 1e7));
    container.setLineFragmentPadding(0.0);
    container.setWidthTracksTextView(true);
    manager.addTextContainer(&container);
    // SAFETY: the designated initialiser of NSTextView
    let v: Retained<Paper> = unsafe { msg_send![Paper::alloc(mtm), initWithFrame: NSRect::new(NSPoint::ZERO, inner), textContainer: &*container] };
    time("text view", started);
    v.setMinSize(inner);
    v.setMaxSize(NSSize::new(1e7, 1e7));
    v.setVerticallyResizable(true);
    v.setHorizontallyResizable(false);
    v.setTextContainerInset(NSSize::new((GUTTER + RIGHT) / 2.0, 90.0));
    // setRichText(false) costs 15 ms of the start; Paper takes and gives only plain text instead.
    v.setImportsGraphics(false);
    v.setAllowsUndo(true);
    v.setAutomaticQuoteSubstitutionEnabled(false);
    v.setAutomaticDashSubstitutionEnabled(false);
    v.setAutomaticTextReplacementEnabled(false);
    v.setAutomaticSpellingCorrectionEnabled(false);
    v.setContinuousSpellCheckingEnabled(false);
    v.setAutomaticTextCompletionEnabled(false);
    v.setSmartInsertDeleteEnabled(false);
    v.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    scroll.setDocumentView(Some(&v));
    let content = NSView::initWithFrame(NSView::alloc(mtm), rect);
    time("text view set", started);
    let side = panel::make(mtm, rect.size.height);
    time("side", started);
    unsafe { side.2.setDelegate(Some(ProtocolObject::from_ref(&*delegate))) };
    let status = bars::status(mtm, rect.size.width);
    content.addSubview(&scroll);
    content.addSubview(&side.0);
    content.addSubview(&status);
    window.setContentView(Some(&content));
    time("window", started);
    let _ = a.view.set(v.clone());
    let _ = a.window.set(window.clone());
    let _ = a.scroll.set(scroll);
    let _ = a.side.set(side);
    let _ = a.status.set(status);
    // The list of completions waits for the first letter.

    v.setString(&NSString::from_str(&text));
    v.setSelectedRange(NSRange::new(v.string().length(), 0));
    a.wear();
    time("wear", started);
    a.place();
    time("place", started);
    a.refresh();
    time("sheet", started);
    a.raise();
    window.makeFirstResponder(Some(&v));
    window.makeKeyAndOrderFront(None);
    v.scrollRangeToVisible(selection(&v));
    time("front", started);
    // Shows the sheet now, not after AppKit has finished its launch.
    window.displayIfNeeded();
    // SAFETY: a class method without arguments
    if let Some(c) = objc2::runtime::AnyClass::get(c"CATransaction") { let _: () = unsafe { msg_send![c, flush] }; }
    time("shown", started);
    ns.activate();
    // What is not needed for the first line comes behind the first picture.
    dispatch2::DispatchQueue::main().exec_async(|| if let Some(a) = app() {
        a.fill_panel();
        a.show_name();
        a.fill_recent();
        let v = a.view();
        let track = NSTrackingAreaOptions::MouseMoved | NSTrackingAreaOptions::MouseEnteredAndExited | NSTrackingAreaOptions::ActiveInKeyWindow | NSTrackingAreaOptions::InVisibleRect;
        // SAFETY: the view owns the area and answers its messages
        let area = unsafe { NSTrackingArea::initWithRect_options_owner_userInfo(NSTrackingArea::alloc(), NSRect::ZERO, track, Some(v), None) };
        v.addTrackingArea(&area);
        #[cfg(debug_assertions)]
        let testing = std::env::var_os("NUMOGRAM_SCRIPT").is_some();
        #[cfg(not(debug_assertions))]
        let testing = false;
        if !testing { a.make_ready() }
        a.read_manual();
    });
    time("ready", started);
    #[cfg(debug_assertions)]
    let _timer = unsafe { NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(0.15, &delegate, sel!(step:), None, true) };
    ns.run();
}
