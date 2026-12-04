//! The small floating suggestion bubble: a borderless, *non-activating*
//! NSPanel, so clicking it never steals focus from the app you type in.
#![allow(unused_unsafe)]

use std::cell::RefCell;
use std::sync::Arc;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{define_class, msg_send, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSEvent, NSFont, NSLineBreakMode, NSPanel, NSScreen, NSTextAlignment, NSTextField,
    NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView,
    NSWindowCollectionBehavior, NSWindowStyleMask, NSWritingDirection,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use crate::shared::{PopupAction, Rect, Shared};

const CLOSE_ZONE: f64 = 30.0;
const PAD: f64 = 14.0;
/// kCGStatusWindowLevel — above normal and floating windows.
const LEVEL: isize = 25;

type ActionHandler = Box<dyn Fn(PopupAction)>;

thread_local! {
    static ON_ACTION: RefCell<Option<ActionHandler>> = const { RefCell::new(None) };
}

define_class!(
    /// Transparent view on top of the bubble that receives all clicks.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "GibberishFixPopupHitView"]
    struct HitView;

    impl HitView {
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            let p = self.convertPoint_fromView(event.locationInWindow(), None);
            let action = if p.x >= self.bounds().size.width - CLOSE_ZONE {
                PopupAction::Dismiss
            } else {
                PopupAction::Accept
            };
            ON_ACTION.with(|cb| {
                if let Some(cb) = cb.borrow().as_ref() {
                    cb(action);
                }
            });
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }
    }
);

pub struct Popup {
    mtm: MainThreadMarker,
    panel: Retained<NSPanel>,
    effect: Retained<NSVisualEffectView>,
    title: Retained<NSTextField>,
    body: Retained<NSTextField>,
    close: Retained<NSTextField>,
    hit: Retained<HitView>,
    shared: Arc<Shared>,
}

fn label(mtm: MainThreadMarker, text: &str, font: &NSFont, color: &NSColor) -> Retained<NSTextField> {
    let l = unsafe { NSTextField::labelWithString(&NSString::from_str(text), mtm) };
    unsafe {
        l.setFont(Some(font));
        l.setTextColor(Some(color));
        l.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        l.setMaximumNumberOfLines(1);
    }
    l
}

impl Popup {
    pub fn new(shared: Arc<Shared>, on_action: impl Fn(PopupAction) + 'static) -> Self {
        let mtm = MainThreadMarker::new().expect("popup must be created on the main thread");
        ON_ACTION.with(|cb| *cb.borrow_mut() = Some(Box::new(on_action)));

        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(300.0, 56.0));
        let panel = unsafe {
            NSPanel::initWithContentRect_styleMask_backing_defer(
                NSPanel::alloc(mtm),
                frame,
                NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe {
            panel.setFloatingPanel(true);
            panel.setLevel(LEVEL);
            panel.setOpaque(false);
            panel.setBackgroundColor(Some(&NSColor::clearColor()));
            panel.setHasShadow(true);
            panel.setHidesOnDeactivate(false);
            panel.setReleasedWhenClosed(false);
            panel.setBecomesKeyOnlyIfNeeded(true);
            panel.setCollectionBehavior(
                NSWindowCollectionBehavior::CanJoinAllSpaces
                    | NSWindowCollectionBehavior::FullScreenAuxiliary
                    | NSWindowCollectionBehavior::Stationary
                    | NSWindowCollectionBehavior::IgnoresCycle,
            );
        }

        let effect = unsafe { NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(mtm), frame) };
        unsafe {
            effect.setMaterial(NSVisualEffectMaterial::Popover);
            effect.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
            effect.setState(NSVisualEffectState::Active);
            effect.setWantsLayer(true);
            let layer: Option<Retained<AnyObject>> = msg_send![&*effect, layer];
            if let Some(layer) = layer {
                let _: () = msg_send![&*layer, setCornerRadius: 12.0f64];
                let _: () = msg_send![&*layer, setMasksToBounds: true];
            }
        }

        let (small, big) = unsafe { (NSFont::systemFontOfSize(11.0), NSFont::boldSystemFontOfSize(15.0)) };
        let (secondary, primary) = unsafe { (NSColor::secondaryLabelColor(), NSColor::labelColor()) };
        let title = label(mtm, "", &small, &secondary);
        let body = label(mtm, "", &big, &primary);
        let close = label(mtm, "✕", &small, &secondary);
        let hit: Retained<HitView> = unsafe { msg_send![HitView::alloc(mtm), initWithFrame: frame] };

        unsafe {
            effect.addSubview(&title);
            effect.addSubview(&body);
            effect.addSubview(&close);
            effect.addSubview(&hit); // last = topmost: gets the clicks
            panel.setContentView(Some(&effect));
        }

        Self { mtm, panel, effect, title, body, close, hit, shared }
    }

    /// Show the bubble near `anchor` (caret rect, event coordinates) or, if
    /// unknown, near the mouse pointer.
    pub fn show(&mut self, title: &str, body: &str, rtl: bool, anchor: Option<Rect>) {
        unsafe {
            self.title.setStringValue(&NSString::from_str(title));
            self.body.setStringValue(&NSString::from_str(body));
            let (align, dir) = if rtl {
                (NSTextAlignment::Right, NSWritingDirection::RightToLeft)
            } else {
                (NSTextAlignment::Left, NSWritingDirection::LeftToRight)
            };
            self.body.setAlignment(align);
            self.body.setBaseWritingDirection(dir);
        }
        let (ts, bs, cs) = unsafe { (self.title.fittingSize(), self.body.fittingSize(), self.close.fittingSize()) };

        let text_w = ts.width.max(bs.width).ceil();
        let w = (text_w + PAD * 2.0 + CLOSE_ZONE).clamp(220.0, 560.0);
        let inner_w = w - PAD * 2.0 - CLOSE_ZONE + 8.0;
        let vpad = PAD * 0.75;
        let h = (vpad * 2.0 + ts.height + 2.0 + bs.height).ceil();

        unsafe {
            self.title.setFrame(NSRect::new(NSPoint::new(PAD, h - vpad - ts.height), NSSize::new(inner_w, ts.height)));
            self.body.setFrame(NSRect::new(NSPoint::new(PAD, vpad), NSSize::new(inner_w, bs.height)));
            self.close.setFrame(NSRect::new(
                NSPoint::new(w - CLOSE_ZONE + (CLOSE_ZONE - cs.width) / 2.0 - 4.0, (h - cs.height) / 2.0),
                cs,
            ));
            let bounds = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(w, h));
            self.effect.setFrame(bounds);
            self.hit.setFrame(bounds);
        }

        let origin = self.position(w, h, anchor);
        let primary_h = self.primary_height();
        unsafe {
            self.panel.setFrame_display(NSRect::new(origin, NSSize::new(w, h)), true);
            self.panel.invalidateShadow();
            self.panel.orderFrontRegardless();
        }
        self.shared.set_popup_rect(Some(Rect { x: origin.x, y: primary_h - (origin.y + h), w, h }));
    }

    pub fn hide(&mut self) {
        unsafe { self.panel.orderOut(None) };
        self.shared.set_popup_rect(None);
    }

    fn primary_height(&self) -> f64 {
        unsafe { NSScreen::screens(self.mtm).firstObject() }.map(|s| s.frame().size.height).unwrap_or(0.0)
    }

    /// Bottom-left origin (AppKit coordinates) for a w×h bubble.
    fn position(&self, w: f64, h: f64, anchor: Option<Rect>) -> NSPoint {
        let primary_h = self.primary_height();
        // (point we attach to, y of the anchor's top edge) in AppKit coords.
        let (x, below_y, above_y) = match anchor {
            Some(r) => {
                let bottom = primary_h - (r.y + r.h);
                let top = primary_h - r.y;
                (r.x - PAD, bottom - 8.0 - h, top + 8.0)
            }
            None => {
                let m = unsafe { NSEvent::mouseLocation() };
                (m.x + 12.0, m.y - 28.0 - h, m.y + 16.0)
            }
        };
        let probe = NSPoint::new(x + PAD, below_y + h);
        let screens = unsafe { NSScreen::screens(self.mtm) };
        let visible = screens
            .iter()
            .find(|s| {
                let f = s.frame();
                probe.x >= f.origin.x
                    && probe.x <= f.origin.x + f.size.width
                    && probe.y >= f.origin.y - h
                    && probe.y <= f.origin.y + f.size.height
            })
            .or_else(|| screens.firstObject())
            .map(|s| s.visibleFrame());
        let Some(v) = visible else {
            return NSPoint::new(x, below_y);
        };
        let min_x = v.origin.x + 4.0;
        let max_x = v.origin.x + v.size.width - w - 4.0;
        let x = x.clamp(min_x, max_x.max(min_x));
        let y = if below_y >= v.origin.y + 4.0 { below_y } else { above_y };
        let y = y.clamp(v.origin.y + 4.0, (v.origin.y + v.size.height - h - 4.0).max(v.origin.y + 4.0));
        NSPoint::new(x, y)
    }
}
