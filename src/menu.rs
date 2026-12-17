//! Rows for the menu that take a click without closing it, like the ones in
//! macOS's own Sound and Wi-Fi menus. The layout is in design/menubar/ADVICE.md.

use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{
    ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send,
};
use objc2_app_kit::*;
use objc2_foundation::*;

const WIDTH: f64 = 296.0;
const INSET: f64 = 14.0;
const ICON: f64 = 20.0;
const KNOB: f64 = 16.0;

// Key codes, the same on every keyboard layout.
const RETURN: u16 = 36;
const ENTER: u16 = 76;
const SPACE: u16 = 49;
const LEFT: u16 = 123;
const RIGHT: u16 = 124;

#[derive(Default)]
pub struct RowState {
    /// Close the menu first, for rows that open something else.
    closes: Cell<bool>,
    pressed: Cell<bool>,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = RowState]
    pub struct RowView;

    impl RowView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> Option<Retained<NSView>> {
            self.clicked_view(unsafe { msg_send![super(self), hitTest: point] })
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {
            self.press_down(true);
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            self.press_down(false);
            let at = self.convertPoint_fromView(event.locationInWindow(), None);
            if NSPointInRect(at, self.bounds()) {
                self.choose();
            }
        }

        #[unsafe(method(accessibilityPerformPress))]
        fn accessibility_press(&self) -> bool {
            self.choose()
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            if !self.enclosingMenuItem().is_some_and(|i| i.isHighlighted() && i.isEnabled()) {
                return;
            }
            let shade = if self.ivars().pressed.get() { 0.16 } else { 0.08 };
            NSColor::labelColor().colorWithAlphaComponent(shade).setFill();
            let area = NSInsetRect(self.bounds(), 5.0, 0.0);
            NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(area, 7.0, 7.0).fill();
        }
    }
);

define_class!(
    /// Looks like a macOS switch. The real one turns grey in a menu, because the
    /// menu belongs to an app that isn't active, and then on looks like off.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Cell<bool>]
    pub struct SwitchView;

    impl SwitchView {
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            let on = self.ivars().get();
            let track = if on {
                NSColor::controlAccentColor()
            } else {
                NSColor::labelColor().colorWithAlphaComponent(0.2)
            };
            let bounds = self.bounds();
            track.setFill();
            fill_round(bounds);
            let size = bounds.size.height - 4.0;
            let x = if on { bounds.size.width - size - 2.0 } else { 2.0 };
            NSColor::whiteColor().setFill();
            fill_round(NSRect::new(NSPoint::new(x, 2.0), NSSize::new(size, size)));
        }
    }
);

fn fill_round(area: NSRect) {
    let radius = area.size.height / 2.0;
    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(area, radius, radius).fill();
}

define_class!(
    /// A slider that keeps its color in a menu, unlike the real one. Only the
    /// drawing is different.
    #[unsafe(super(NSSlider))]
    #[thread_kind = MainThreadOnly]
    pub struct SliderView;

    impl SliderView {
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            let bounds = self.bounds();
            let middle = bounds.size.height / 2.0;
            let range = self.maxValue() - self.minValue();
            let space = bounds.size.width - KNOB;
            let center = |share: f64| KNOB / 2.0 + share * space;
            let bar = |from: f64, to: f64| {
                fill_round(NSRect::new(NSPoint::new(from, middle - 2.0), NSSize::new(to - from, 4.0)));
            };
            let knob = center((self.doubleValue() - self.minValue()) / range);

            NSColor::labelColor().colorWithAlphaComponent(0.2).setFill();
            bar(2.0, bounds.size.width - 2.0);
            let ticks = self.numberOfTickMarks();
            for i in 0..ticks {
                let x = center(i as f64 / (ticks - 1) as f64);
                let at = NSPoint::new(x - 1.0, middle + 9.0);
                fill_round(NSRect::new(at, NSSize::new(2.0, 2.0)));
            }
            NSColor::controlAccentColor().setFill();
            bar(2.0, knob);
            let at = NSPoint::new(knob - KNOB / 2.0, middle - KNOB / 2.0);
            let shadow = NSShadow::new();
            shadow.setShadowOffset(NSSize::new(0.0, -0.5));
            shadow.setShadowBlurRadius(1.5);
            shadow.setShadowColor(Some(&NSColor::blackColor().colorWithAlphaComponent(0.35)));
            shadow.set();
            NSColor::whiteColor().setFill();
            fill_round(NSRect::new(at, NSSize::new(KNOB, KNOB)));
        }
    }
);

impl SliderView {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}

impl SwitchView {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Cell::new(false));
        unsafe { msg_send![super(this), init] }
    }

    fn set_on(&self, on: bool) {
        self.ivars().set(on);
        self.setNeedsDisplay(true);
    }
}

impl RowView {
    fn new(mtm: MainThreadMarker, height: f64) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(RowState::default());
        let frame = NSRect::new(NSPoint::ZERO, NSSize::new(WIDTH, height));
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        this.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable);
        this
    }

    /// The whole row is the button, except for a slider.
    fn clicked_view(&self, hit: Option<Retained<NSView>>) -> Option<Retained<NSView>> {
        let hit = hit?;
        // A slider can be made of smaller views.
        let is_slider = self.slider().is_some_and(|slider| hit.isDescendantOf(&slider));
        Some(if is_slider { hit } else { Retained::into_super(self.retain()) })
    }

    fn press_down(&self, on: bool) {
        self.ivars().pressed.set(on);
        self.setNeedsDisplay(true);
    }

    fn slider(&self) -> Option<Retained<NSSlider>> {
        self.subviews().iter().find_map(|view| view.downcast::<NSSlider>().ok())
    }

    /// Moves the row's slider by a number of ticks, if it has one.
    fn slide(&self, ticks: f64) -> bool {
        let Some(slider) = self.slider() else { return false };
        let range = slider.maxValue() - slider.minValue();
        let step = range / (slider.numberOfTickMarks() - 1) as f64;
        slider.setDoubleValue(slider.doubleValue() + ticks * step);
        unsafe { slider.sendAction_to(slider.action(), slider.target().as_deref()) }
    }

    fn press_key(&self, key: u16) -> bool {
        match key {
            RETURN | ENTER | SPACE => self.choose(),
            LEFT => self.slide(-1.0),
            RIGHT => self.slide(1.0),
            _ => false,
        }
    }

    /// Does what the row is for. Returns whether it has anything to do.
    fn choose(&self) -> bool {
        let Some(item) = self.enclosingMenuItem().filter(|item| item.isEnabled()) else {
            return false;
        };
        let (Some(action), Some(target)) = (item.action(), item.target()) else { return false };
        if self.ivars().closes.get() {
            if let Some(menu) = unsafe { item.menu() } {
                menu.cancelTracking();
            }
            // Runs once the menu is gone, or a window would open underneath it.
            let _: () = unsafe {
                msg_send![&*target, performSelector: action, withObject: &*item, afterDelay: 0.0f64]
            };
        } else {
            let app = NSApplication::sharedApplication(self.mtm());
            unsafe { app.sendAction_to_from(action, Some(&target), Some(&item)) };
        }
        true
    }

    fn place(&self, view: &NSView, x: f64, width: f64, height: f64) {
        let y = ((self.frame().size.height - height) / 2.0).round();
        self.place_at(view, x, y, width, height);
    }

    fn place_at(&self, view: &NSView, x: f64, y: f64, width: f64, height: f64) {
        view.setFrame(NSRect::new(NSPoint::new(x, y), NSSize::new(width, height)));
        self.addSubview(view);
    }

    /// Against the right edge, also when the menu turns out wider.
    fn place_right(&self, view: &NSView, size: NSSize) {
        self.place(view, WIDTH - INSET - size.width, size.width, size.height);
        view.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinXMargin);
    }
}

fn symbol(name: &str, size: f64) -> Option<Retained<NSImage>> {
    let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(name),
        None,
    )?;
    let config = NSImageSymbolConfiguration::configurationWithPointSize_weight(size, unsafe {
        NSFontWeightRegular
    });
    image.imageWithSymbolConfiguration(&config)
}

fn label(
    mtm: MainThreadMarker,
    text: &str,
    size: f64,
    weight: NSFontWeight,
) -> Retained<NSTextField> {
    let label = NSTextField::labelWithString(&NSString::from_str(text), mtm);
    label.setFont(Some(&NSFont::systemFontOfSize_weight(size, weight)));
    label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    label
}

/// What shows at a row's right edge.
pub enum Mark {
    None,
    Switch,
    Tick,
    Text(&'static str),
}

enum MarkView {
    None,
    Switch(Retained<SwitchView>),
    Tick(Retained<NSImageView>),
}

pub struct Row {
    pub item: Retained<NSMenuItem>,
    view: Retained<RowView>,
    title: Retained<NSTextField>,
    mark: MarkView,
}

impl Row {
    pub fn new(
        mtm: MainThreadMarker,
        height: f64,
        title: &str,
        icon: Option<Retained<NSImage>>,
        mark: Mark,
    ) -> Row {
        let view = RowView::new(mtm, height);
        let mut left = INSET;
        if let Some(icon) = icon {
            let image = NSImageView::imageViewWithImage(&icon, mtm);
            image.setContentTintColor(Some(&NSColor::labelColor()));
            view.place(&image, left, ICON, ICON);
            left += ICON + 8.0;
        }
        let label = label(mtm, title, 13.0, unsafe { NSFontWeightRegular });
        view.place(&label, left, WIDTH - INSET - 44.0 - left, 16.0);
        let mark = match mark {
            Mark::None => MarkView::None,
            Mark::Switch => {
                let switch = SwitchView::new(mtm);
                view.place(&switch, WIDTH - INSET - 34.0, 32.0, 18.0);
                switch.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinXMargin);
                MarkView::Switch(switch)
            }
            Mark::Tick => {
                let tick = NSImageView::new(mtm);
                view.place_right(&tick, NSSize::new(ICON, ICON));
                MarkView::Tick(tick)
            }
            Mark::Text(text) => {
                let hint = self::label(mtm, text, 13.0, unsafe { NSFontWeightRegular });
                hint.setTextColor(Some(&NSColor::secondaryLabelColor()));
                hint.setAlignment(NSTextAlignment::Right);
                view.place_right(&hint, NSSize::new(40.0, 16.0));
                MarkView::None
            }
        };
        let role = match mark {
            MarkView::None => unsafe { NSAccessibilityButtonRole },
            _ => unsafe { NSAccessibilityCheckBoxRole },
        };
        view.setAccessibilityElement(true);
        view.setAccessibilityRole(Some(role));
        view.setAccessibilityLabel(Some(&NSString::from_str(title)));
        unsafe { view.setAccessibilityChildren(Some(&NSArray::new())) };
        Row { item: item(mtm, title, &view), view, title: label, mark }
    }

    /// Calls `action` on a click, and leaves the menu open.
    pub fn does(self, target: &AnyObject, action: Sel) -> Row {
        unsafe {
            self.item.setTarget(Some(target));
            self.item.setAction(Some(action));
        }
        self.set_enabled(true);
        self
    }

    /// Closes the menu, then calls `action`.
    pub fn closes_and_does(self, target: &AnyObject, action: Sel) -> Row {
        self.view.ivars().closes.set(true);
        self.does(target, action)
    }

    pub fn set_enabled(&self, on: bool) {
        self.item.setEnabled(on);
        self.view.setAccessibilityEnabled(on);
        self.view.setAlphaValue(if on { 1.0 } else { 0.4 });
    }

    pub fn set_on(&self, on: bool) {
        match &self.mark {
            MarkView::None => return,
            MarkView::Switch(switch) => switch.set_on(on),
            MarkView::Tick(tick) => {
                let (name, color) = if on {
                    ("checkmark.circle.fill", NSColor::controlAccentColor())
                } else {
                    ("circle", NSColor::tertiaryLabelColor())
                };
                tick.setImage(symbol(name, 16.0).as_deref());
                tick.setContentTintColor(Some(&color));
            }
        }
        unsafe { self.view.setAccessibilityValue(Some(&NSNumber::new_bool(on))) };
    }
}

fn item(mtm: MainThreadMarker, title: &str, view: &NSView) -> Retained<NSMenuItem> {
    let item = NSMenuItem::new(mtm);
    item.setTitle(&NSString::from_str(title));
    item.setView(Some(view));
    item.setEnabled(false);
    item
}

/// The app's name, what it's doing, and its main switch.
pub struct Header {
    pub row: Row,
    status: Retained<NSTextField>,
    voice: Retained<NSImageView>,
}

impl Header {
    pub fn new(mtm: MainThreadMarker, target: &AnyObject, action: Sel) -> Header {
        let row = Row::new(mtm, 46.0, "Undertone", None, Mark::Switch).does(target, action);
        row.title
            .setFont(Some(&NSFont::systemFontOfSize_weight(14.0, unsafe { NSFontWeightSemibold })));
        row.title.setFrame(NSRect::new(NSPoint::new(INSET, 5.0), NSSize::new(200.0, 18.0)));
        let status = label(mtm, "", 12.0, unsafe { NSFontWeightRegular });
        status.setTextColor(Some(&NSColor::secondaryLabelColor()));
        row.view.place_at(&status, INSET, 24.0, 0.0, 16.0);
        let voice = NSImageView::new(mtm);
        voice.setImage(symbol("waveform", 12.0).as_deref());
        voice.setContentTintColor(Some(&NSColor::controlAccentColor()));
        row.view.place_at(&voice, INSET, 24.0, 16.0, 16.0);
        Header { row, status, voice }
    }

    pub fn set_status(&self, text: &str, speaking: bool) {
        let text = NSString::from_str(text);
        self.status.setStringValue(&text);
        self.voice.setHidden(!speaking);
        let left = INSET + if speaking { 20.0 } else { 0.0 };
        let size = NSSize::new(WIDTH - INSET - 44.0 - left, 16.0);
        self.status.setFrame(NSRect::new(NSPoint::new(left, 24.0), size));
        self.row.view.setAccessibilityHelp(Some(&text));
    }
}

/// How far the music drops.
pub struct Level {
    pub item: Retained<NSMenuItem>,
    slider: Retained<SliderView>,
    value: Retained<NSTextField>,
}

impl Level {
    pub fn new(mtm: MainThreadMarker, levels: &[isize], target: &AnyObject, action: Sel) -> Level {
        let title = "Lower music to";
        let view = RowView::new(mtm, 50.0);
        let label = self::label(mtm, title, 13.0, unsafe { NSFontWeightRegular });
        view.place_at(&label, INSET, 4.0, 180.0, 16.0);
        let value = self::label(mtm, "", 13.0, unsafe { NSFontWeightMedium });
        value.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(13.0, unsafe {
            NSFontWeightMedium
        })));
        value.setAlignment(NSTextAlignment::Right);
        view.place_at(&value, WIDTH - INSET - 70.0, 4.0, 70.0, 16.0);
        value.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinXMargin);

        let slider = SliderView::new(mtm);
        slider.setMinValue(levels[0] as f64);
        slider.setMaxValue(levels[levels.len() - 1] as f64);
        slider.setNumberOfTickMarks(levels.len() as isize);
        slider.setAllowsTickMarkValuesOnly(true);
        slider.setContinuous(true);
        slider.setAccessibilityLabel(Some(&NSString::from_str(title)));
        unsafe {
            slider.setTarget(Some(target));
            slider.setAction(Some(action));
        }
        view.place_at(&slider, INSET, 22.0, WIDTH - 2.0 * INSET, 26.0);
        slider.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable);
        let item = item(mtm, title, &view);
        item.setEnabled(true);
        Level { item, slider, value }
    }

    pub fn set(&self, level: isize) {
        let text = if level == 0 { "Silent".into() } else { format!("{level}%") };
        let text = NSString::from_str(&text);
        self.value.setStringValue(&text);
        self.slider.setAccessibilityValueDescription(Some(&text));
        if self.slider.integerValue() != level {
            self.slider.setIntegerValue(level);
        }
        NSView::setNeedsDisplay(&self.slider, true);
    }
}

/// A small heading over a group of rows.
pub fn caption(mtm: MainThreadMarker, title: &str) -> Retained<NSMenuItem> {
    let view = RowView::new(mtm, 24.0);
    let label = label(mtm, title, 12.0, unsafe { NSFontWeightSemibold });
    label.setTextColor(Some(&NSColor::secondaryLabelColor()));
    view.place(&label, INSET, WIDTH - 2.0 * INSET, 16.0);
    item(mtm, title, &view)
}

/// A symbol for a row's icon slot.
pub fn row_symbol(name: &str) -> Option<Retained<NSImage>> {
    symbol(name, 14.0)
}

define_class!(
    /// A menu ignores Return and Space on a row with a view, and leaves on the
    /// side arrows. So this takes those keys out of the events a menu reads.
    #[unsafe(super(NSApplication))]
    #[thread_kind = MainThreadOnly]
    pub struct App;

    impl App {
        #[unsafe(method_id(nextEventMatchingMask:untilDate:inMode:dequeue:))]
        fn next_event(
            &self,
            mask: NSEventMask,
            until: Option<&NSDate>,
            mode: &NSString,
            dequeue: bool,
        ) -> Option<Retained<NSEvent>> {
            loop {
                let event: Option<Retained<NSEvent>> = unsafe {
                    msg_send![
                        super(self),
                        nextEventMatchingMask: mask,
                        untilDate: until,
                        inMode: mode,
                        dequeue: dequeue
                    ]
                };
                if !(dequeue && event.as_deref().is_some_and(|event| self.press_key(event))) {
                    break event;
                }
            }
        }
    }
);

impl App {
    /// The app itself. The first call has to come before any other use of it.
    pub fn shared(mtm: MainThreadMarker) -> Retained<NSApplication> {
        let _ = mtm;
        unsafe { msg_send![Self::class(), sharedApplication] }
    }

    /// Gives a key to the highlighted row. Returns whether the row used it.
    fn press_key(&self, event: &NSEvent) -> bool {
        if event.r#type() != NSEventType::KeyDown {
            return false;
        }
        let key = event.keyCode();
        OPEN_MENU
            .with_borrow(|menu| {
                let item = menu.as_ref().and_then(|menu| menu.highlightedItem());
                item.and_then(|item| item.view()?.downcast::<RowView>().ok())
            })
            .is_some_and(|row| row.press_key(key))
    }
}

thread_local! {
    static OPEN_MENU: RefCell<Option<Retained<NSMenu>>> = const { RefCell::new(None) };
}

/// Tells the keyboard which menu is open.
pub fn set_open(menu: Option<&NSMenu>) {
    OPEN_MENU.set(menu.map(|menu| menu.retain()));
}
