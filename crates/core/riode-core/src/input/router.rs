// Single responsibility: Routing pointer events through the hit chain to per-node handlers.

use super::selection::{current_selection, selectable, ActiveSelection, PendingPress};
use crate::foundation::Key;
use crate::foundation::Point;
use crate::input::clipboard_payload::ClipboardPayload;
use crate::input::event::TrackerChange;
use crate::input::event::{
    CancelInfo, ClickInfo, ContextInfo, CursorIcon, GesturePhase, HoverInfo, LongPressInfo,
    PinchInfo, PointerButton, PointerEvent, PointerKind, PointerPhase, WheelInfo,
};
use crate::input::handler::Handler;
use crate::input::handlers::Propagation;
use crate::input::hit::{hit_chain, HitNode, HitTest};
use crate::input::keyboard::{KeyCode, KeyEvent};
use crate::input::tracker::PointerTracker;
use crate::tree::NodeId;
use crate::tree::TreeArena;

#[derive(Default, Debug)]
pub struct PointerOutcome {
    pub hovered: Option<Key>,
    pub captured: Option<NodeId>,
    pub dragging: bool,
    pub handled: bool,
}

pub struct PointerRouter {
    pub(crate) tracker: PointerTracker,
    pub(crate) chain: Vec<HitNode>,
    pub(crate) hovered: Option<NodeId>,
    /// Where the pointer was on the last event that had it inside a hovered box.
    ///
    /// A leave fires on the move that *exits*, so the event's own position is already outside the
    /// box. A handler answering "which edge did I exit by" needs the point it was still inside, and
    /// this is that point.
    hover_position: Option<Point>,
    pub(crate) press_chain: Vec<NodeId>,
    /// The chain nodes a live press already handed their click to, at the press.
    ///
    /// Recorded rather than re-derived at the release: `Activation::Auto` asks the chain, and a
    /// handler that ran at the press can change which handlers that chain carries. A click already
    /// delivered is a fact, not an opinion to recompute.
    activated: Vec<NodeId>,
    /// Whether an ancestor claimed the live press through the capture pass.
    ///
    /// A claimed press is not a press as far as anything downstream is concerned: the release that
    /// ends it delivers no `pointer-up` and no `click`, because a scrim or a modal that swallowed
    /// the press would otherwise hand the button underneath a click when the user let go.
    press_claimed: bool,
    /// The chain nodes a live press turned `pressed` on, which is not the same list as the press
    /// chain: see [`Self::answer_press_axes`].
    pressed_axes: Vec<NodeId>,
    /// The node a live multi-contact gesture belongs to: the common ancestor of
    /// the two contacts' targets, decided when the gesture starts.
    gesture_target: Option<NodeId>,
    /// The press a long-press deadline is owed for, as `(started at, position)`.
    /// Clear means no press can become a hold.
    hold: Option<(f32, Point)>,
    pub(crate) clock: f32,
    pub(crate) wall_now: f32,
    pub(crate) active_selection: Option<ActiveSelection>,
    pub(crate) focused: Option<NodeId>,
    pub(crate) last_press: Option<(Option<Key>, NodeId)>,
    pub(crate) pending_press: Option<PendingPress>,
    pub(crate) key_goal_x: Option<f32>,
    /// What the last copy put here. One payload: a copy of an image replaces copied text, the way
    /// every platform clipboard does.
    pub(crate) clipboard: Option<ClipboardPayload>,
    /// X11's PRIMARY: the last thing selected, kept after the band is gone. See [`Self::primary`].
    pub(crate) primary: Option<String>,
    /// A selection being dragged as text, once the drag is real. See [`Self::drag_source`].
    pub(crate) drag_source: Option<DragSource>,
    pub(crate) pending_collapse: Option<(NodeId, usize)>,
    pub(crate) last_extend_trace: Option<(NodeId, NodeId, usize, usize)>,
    pub(crate) root: Option<NodeId>,
}

/// A selection the user is dragging as text (§13.5, item 6).
///
/// A drag that starts *inside* a band drags the text, not a new selection. Nothing has moved until it
/// is dropped, so this is the payload and not the effect: [`PointerRouter::drag_source`] publishes it
/// while the drag is live, and the release decides where — or whether — it lands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DragSource {
    /// The text to move.
    pub text: String,
    /// The run it came from, which must be editable for the move to be possible.
    pub node: NodeId,
    /// Its byte range in that run, normalized.
    pub span: (usize, usize),
}

#[derive(Clone, Copy)]
struct DeliverState {
    position: Point,
    held: bool,
}

impl PointerRouter {
    pub fn new() -> Self {
        Self {
            tracker: PointerTracker::new(),
            chain: Vec::new(),
            hovered: None,
            hover_position: None,
            press_chain: Vec::new(),
            activated: Vec::new(),
            press_claimed: false,
            pressed_axes: Vec::new(),
            gesture_target: None,
            hold: None,
            clock: 0.0,
            wall_now: 0.0,
            active_selection: None,
            focused: None,
            last_press: None,
            pending_press: None,
            key_goal_x: None,
            clipboard: None,
            primary: None,
            drag_source: None,
            pending_collapse: None,
            last_extend_trace: None,
            root: None,
        }
    }

    /// Points the router at the tree it dispatches into, without an event.
    ///
    /// Needed by programmatic entry points (a menu's Select All) that must act before anything has
    /// been clicked: `dispatch` and `dispatch_key` set this themselves, which is why the omission
    /// only ever showed up as a call that quietly returned `false`.
    #[inline]
    pub(crate) fn set_root(&mut self, root: NodeId) {
        self.root = Some(root);
    }

    #[inline]
    pub fn cursor(&self) -> Option<Point> {
        self.tracker.cursor
    }

    #[inline]
    pub fn captured(&self) -> Option<NodeId> {
        self.tracker.capture()
    }

    #[inline]
    pub fn is_dragging(&self) -> bool {
        self.tracker.is_dragging()
    }

    #[inline]
    pub fn velocity(&self) -> Point {
        self.tracker.velocity()
    }

    /// The cursor for the current pointer situation.
    ///
    /// While a drag is in flight the *captured* node decides, not whatever the pointer is over: a
    /// hand panning a map must stay a hand when it leaves the map's box, which is the same rule that
    /// routes the events.
    ///
    /// Resolution walks the hit chain outward and stops at the first declaration, in this order:
    /// an explicit `cursor` on the node, then "this node holds selectable content" (the I-beam),
    /// then the parent. The arrow is what is left when nothing on the chain speaks. Nearest wins, so
    /// a text run inside a clickable card keeps its I-beam while the card's padding keeps the hand.
    pub fn cursor_icon(&self, arena: &TreeArena) -> CursorIcon {
        let node = if self.tracker.is_dragging() {
            self.tracker.capture()
        } else {
            self.hovered
        };
        let Some(start) = node.filter(|id| arena.is_valid(*id)) else {
            return CursorIcon::Default;
        };
        let chain = std::iter::successors(Some(start), |id| arena.parent(*id))
            .take_while(|id| arena.is_valid(*id))
            .map(|id| (arena.get(id).style.cursor, selectable(arena, id)));
        resolve_cursor(chain)
    }

    #[inline]
    pub fn focused(&self) -> Option<NodeId> {
        self.focused
    }

    /// The payload the last copy left, whatever kind it was.
    pub fn clipboard(&self) -> Option<&ClipboardPayload> {
        self.clipboard.as_ref()
    }

    /// The copied text, if the payload is text. What typed editing pastes.
    pub fn clipboard_text(&self) -> Option<&str> {
        self.clipboard.as_ref().and_then(ClipboardPayload::text)
    }

    /// Replaces the internal clipboard, the way an explicit copy path does.
    pub fn set_clipboard(&mut self, payload: impl Into<ClipboardPayload>) {
        self.clipboard = Some(payload.into());
    }

    /// X11's PRIMARY selection: whatever was selected most recently, kept after the band is gone.
    ///
    /// Refreshed from the live selection whenever input arrives, *before* that input can clear it —
    /// which is exactly the X11 rule. PRIMARY holds the last thing selected, not the current band, so
    /// middle-click paste keeps working after a click that merely placed a caret.
    pub fn primary(&self) -> Option<&str> {
        self.primary.as_deref()
    }

    /// The selection currently being dragged as text, once the drag has passed its threshold.
    ///
    /// Published so a drop target outside this router can take it: moving text *inside* one run is
    /// the router's own business (it owns the edit path), and everything else is a drop target's.
    pub fn drag_source(&self) -> Option<&DragSource> {
        self.drag_source.as_ref()
    }

    pub fn advance_clock(&mut self, dt: f32) {
        self.clock += dt;
    }
    pub fn advance_wall(&mut self, dt: f32) {
        self.wall_now += dt;
    }
    pub fn clear_hover(&mut self) {
        self.hovered = None;
    }

    /// Gives up a gesture the pointer never finished, and says so.
    ///
    /// Called on focus loss, a pointer leaving the surface, or a compositor grab.
    /// The state is cleared either way — that was never the gap; the gap was that
    /// the *views* were never told, so a row that follows the pointer stayed
    /// pinned where it was abandoned. The `pointer-cancel` report goes out before
    /// the chains are dropped, because the chain is how it finds its listeners.
    pub fn cancel_gesture(&mut self, arena: &mut TreeArena) -> bool {
        let position = self.tracker.cursor.unwrap_or(Point::ZERO);
        let cancelled = self.tracker.cancel_gesture();
        let mut handled = false;
        if let Some(info) = cancelled {
            // A pinch that was taken away reports its own cancellation first:
            // the geometry handler commits or unwinds before the press does.
            handled |= self.pinch_event(arena, &info);
        }
        handled |= self.cancel_event(arena, position);
        self.hold = None;
        self.clear_hover();
        handled |= self.release_press(arena);
        self.chain.clear();
        self.pending_collapse = None;
        self.pending_press = None;
        handled
    }

    /// Offers a `context-menu` to whatever is under the press.
    ///
    /// The press is still a press — focus, the selection ladder and a drag can all
    /// follow it, as in the DOM — so this is a report, not a claim.
    fn context_event(&mut self, arena: &mut TreeArena, position: Point) -> bool {
        let info = ContextInfo { position };
        let Some(target) = self
            .chain
            .first()
            .map(|hit| hit.id)
            .filter(|id| arena.is_valid(*id))
        else {
            return false;
        };
        let mut handled = self.typed_claims(&*arena, Some(target), &info);
        if !handled {
            let mut id = Some(target);
            while let Some(node) = id {
                let slot = arena
                    .get(node)
                    .state
                    .input
                    .handlers
                    .get()
                    .map_or_else(Handler::default, |handlers| handlers.context_menu.clone());
                if slot.is_some() {
                    let _eval_node = crate::reactive::context::enter_node(node, &*arena);
                    let propagation =
                        crate::runtime::callback_budget::measure("input:context", || {
                            slot.invoke(&info)
                        });
                    handled = true;
                    if propagation == Propagation::Stop {
                        break;
                    }
                }
                id = arena.parent(node);
            }
        }
        handled
    }

    /// Disarms a hold whose pointer has travelled past the drag threshold.
    ///
    /// A hold is a press that stayed put. Travel makes it something else,
    /// *whether or not* a handler wants the drag — a press on content with no drag
    /// slot never becomes one, and its hold must still be disarmed.
    fn hold_moved_to(&mut self, position: Point) {
        let Some((_, origin)) = self.hold else {
            return;
        };
        let travel = (position.x - origin.x).hypot(position.y - origin.y);
        if travel > crate::input::tracker::DRAG_THRESHOLD {
            self.hold = None;
        }
    }

    /// Fires the hold's deadline if it has passed, and answers whether it did.
    ///
    /// Called every frame, because **a still press produces no pointer events**:
    /// the only thing that can notice a hold is the clock. That is precisely what
    /// a handler armed in `on:pointer-down` cannot do — it has no way to learn the
    /// press was released or dragged.
    pub fn poll_long_press(&mut self, arena: &mut TreeArena) -> bool {
        let Some((started, position)) = self.hold else {
            return false;
        };
        let held = self.clock - started;
        if held < crate::input::tracker::LONG_PRESS_SECS {
            return false;
        }
        self.hold = None;
        self.long_press_event(arena, position, held)
    }

    /// Offers a `long-press` to the chain that is holding the press.
    fn long_press_event(&mut self, arena: &mut TreeArena, position: Point, duration: f32) -> bool {
        let info = LongPressInfo { position, duration };
        let origin = self
            .press_chain
            .first()
            .copied()
            .or_else(|| self.chain.first().map(|hit| hit.id));
        let Some(target) = origin.filter(|id| arena.is_valid(*id)) else {
            return false;
        };
        let mut handled = self.typed_claims(&*arena, Some(target), &info);
        if !handled {
            let mut id = Some(target);
            while let Some(node) = id {
                let slot = arena
                    .get(node)
                    .state
                    .input
                    .handlers
                    .get()
                    .map_or_else(Handler::default, |handlers| handlers.long_press.clone());
                if slot.is_some() {
                    let _eval_node = crate::reactive::context::enter_node(node, &*arena);
                    let propagation =
                        crate::runtime::callback_budget::measure("input:long-press", || {
                            slot.invoke(&info)
                        });
                    handled = true;
                    if propagation == Propagation::Stop {
                        break;
                    }
                }
                id = arena.parent(node);
            }
        }
        handled
    }

    /// Reports an abandoned gesture to the chain that was holding it.
    ///
    /// From the topmost node of the press outward — the same walk `pinch` uses, so
    /// a handler that bubbled before bubbles here.
    fn cancel_event(&mut self, arena: &mut TreeArena, position: Point) -> bool {
        let info = CancelInfo { position };
        let origin = self
            .press_chain
            .first()
            .copied()
            .or_else(|| self.chain.first().map(|hit| hit.id));
        let Some(target) = origin.filter(|id| arena.is_valid(*id)) else {
            return false;
        };
        let mut handled = self.typed_claims(&*arena, Some(target), &info);
        if !handled {
            let mut id = Some(target);
            while let Some(node) = id {
                let slot = arena
                    .get(node)
                    .state
                    .input
                    .handlers
                    .get()
                    .map_or_else(Handler::default, |handlers| handlers.pointer_cancel.clone());
                if slot.is_some() {
                    let _eval_node = crate::reactive::context::enter_node(node, &*arena);
                    let propagation =
                        crate::runtime::callback_budget::measure("input:cancel", || {
                            slot.invoke(&info)
                        });
                    handled = true;
                    if propagation == Propagation::Stop {
                        break;
                    }
                }
                id = arena.parent(node);
            }
        }
        handled
    }

    pub fn dispatch(
        &mut self,
        arena: &mut TreeArena,
        root: NodeId,
        event: &PointerEvent,
    ) -> PointerOutcome {
        self.chain = hit_chain(&*arena, root, event.position);
        self.root = Some(root);
        let captured = self.tracker.capture();
        let change = self.tracker.feed(event, self.clock, self.wall_now);

        let mut handled = false;
        match change {
            TrackerChange::Pressed => {
                // The menu convention, stated once. A press that landed while a
                // button was already held never reaches `Pressed` at all, so this
                // cannot fire in the middle of a drag.
                if event.button == PointerButton::Secondary {
                    handled |= self.context_event(arena, event.position);
                }
                // Armed here and disarmed by everything that ends the press or
                // moves it past the drag threshold — the disarm is the half a
                // hand-rolled timeout forgets.
                self.hold = Some((self.clock, event.position));
                handled |= self.handle_press(arena, event);
            }
            TrackerChange::Moved => {
                self.hold_moved_to(event.position);
                handled |= self.pointer_move(arena, event);
                if self.tracker.is_dragging() {
                    handled |= self.drag_event(
                        &*arena,
                        captured,
                        DeliverState {
                            position: event.position,
                            held: true,
                        },
                        |h, info| h.drag_step.is_some().then(|| h.drag_step.invoke(info)),
                    );
                    self.extend_active_selection(arena, event.position);
                }
            }
            TrackerChange::DragStarted => {
                self.hold = None;
                self.start_selection_drag(arena);
                handled |= self.drag_event(
                    &*arena,
                    captured,
                    DeliverState {
                        position: event.position,
                        held: true,
                    },
                    |h, drag| h.drag_start.is_some().then(|| h.drag_start.invoke(drag)),
                );
                // A selected editable band becomes a text drag only after the tracker
                // crosses its threshold; a plain click leaves collapse pending for release.
                self.extend_active_selection(arena, event.position);
            }
            TrackerChange::Dragged => {
                handled |= self.drag_event(
                    &*arena,
                    captured,
                    DeliverState {
                        position: event.position,
                        held: true,
                    },
                    |h, drag| h.drag_step.is_some().then(|| h.drag_step.invoke(drag)),
                );
                self.extend_active_selection(arena, event.position);
            }
            TrackerChange::Pinched(info) => {
                self.hold = None;
                handled |= self.dispatch_gesture(arena, &info);
            }
            TrackerChange::GestureHeld => {}
            TrackerChange::Released { click, contacts } => {
                self.hold = None;
                handled |= self.handle_release(arena, event, click, contacts);
            }
            TrackerChange::DragEnded => {
                self.hold = None;
                let position = event.position;
                handled |= self.swipe_from_drag(arena, position);
                handled |= self.drag_event(
                    &*arena,
                    captured,
                    DeliverState {
                        position,
                        held: false,
                    },
                    |h, drag| h.drag_end.is_some().then(|| h.drag_end.invoke(drag)),
                );
                handled |= self.release_press(arena);
                self.pending_collapse = None;
                // The drag is over: a selection dragged as text lands here, or not at all.
                handled |= self.drop_drag_source(arena, position);
                handled |= self.update_hover(arena, event);
            }
        }

        // Queued focus requests resolve here, at the end of the dispatch that
        // queued them: handlers run above, focus lands below, one frame.
        handled |= super::focus_request::drain(arena, self);
        PointerOutcome {
            hovered: self
                .chain
                .first()
                .and_then(|hit| arena.get(hit.id).key.clone()),
            captured: self.tracker.capture(),
            dragging: self.tracker.is_dragging(),
            handled,
        }
    }

    /// Delivers a wheel to the hit chain, topmost first, until a handler stops it.
    ///
    /// `Propagation` is honoured here for the same reason a press honours it: a viewport pinned at an
    /// edge, or one with no range of its own, has to let the wheel through to whatever encloses it.
    /// Stopping at the first node that merely *declares* a handler is how a nested viewport with
    /// nothing to scroll could disable the page behind it.
    pub fn dispatch_wheel(
        &mut self,
        arena: &mut TreeArena,
        root: NodeId,
        info: &WheelInfo,
    ) -> bool {
        let chain = hit_chain(&*arena, root, info.position);
        if self.typed_claims(&*arena, chain.first().map(|hit| hit.id), info) {
            return true;
        }
        for hit in &chain {
            if !arena.is_valid(hit.id) {
                continue;
            }
            let slot = arena
                .get(hit.id)
                .state
                .input
                .handlers
                .get()
                .map_or_else(Handler::default, |handlers| handlers.wheel.clone());
            if !slot.is_some() {
                continue;
            }
            let _eval_node = crate::reactive::context::enter_node(hit.id, &*arena);
            let propagation =
                crate::runtime::callback_budget::measure("input:wheel", || slot.invoke(info));
            if propagation == Propagation::Stop {
                return true;
            }
        }
        false
    }

    /// Walks one key along the focus chain, to the slot its end of the press belongs to.
    ///
    /// `released` picks `key-up` over `key` (`HandlerSet::key_slot`), which is why the walk takes a
    /// bool rather than existing twice: a focus chain that fired the wrong end on a release is
    /// exactly the bug two copies of this loop would let through.
    fn fire_key_chain(&mut self, arena: &mut TreeArena, key: &KeyEvent, released: bool) -> bool {
        // A key with no focus owner still rises from the root: an application-level
        // shortcut layer lives there, and gating the walk on a focused node would put
        // every global binding behind a pointer press.
        let start = match self.focused.filter(|n| arena.is_valid(*n)) {
            Some(focused) => Some(focused),
            None => self.root.filter(|n| arena.is_valid(*n)),
        };
        let budget = if released {
            "input:key-up"
        } else {
            "input:key"
        };
        let mut id = start;
        while let Some(n) = id {
            let slot = arena
                .get(n)
                .state
                .input
                .handlers
                .get()
                .map_or_else(Handler::default, |handlers| handlers.key_slot(released));
            if slot.is_some() {
                let _eval_node = crate::reactive::context::enter_node(n, &*arena);
                let propagation =
                    crate::runtime::callback_budget::measure(budget, || slot.invoke(key));
                // A handler that bubbles is not a handler that consumed: a scroll viewport on the
                // focus path used to swallow every key — Ctrl+C included — by virtue of merely
                // having a key slot, so the walk now continues and the key can still be typed,
                // edited, or seen by the app's own shortcut layer.
                if propagation == Propagation::Stop {
                    return true;
                }
            }
            id = arena.parent(n);
        }
        false
    }

    /// Runs the typed walk for one event before any handler slot sees it.
    ///
    /// One walk, from the event's own origin. The typed channel rides the same parent chain the slots
    /// walk, so firing typed listeners per node would deliver an ancestor's event once per descendant
    /// that happened to be in the chain; one walk is the same bubble, said once. `true` means a
    /// listener claimed it: the event is handled and no slot runs.
    /// Delivers the press to `capture-press` handlers, outermost first.
    ///
    /// The press chain is stored topmost-first (the target, then its ancestors), so the walk runs
    /// backwards: the outermost declaration is asked first, and it is the one that wins. Returns
    /// whether an ancestor claimed the press.
    fn press_capture(&self, arena: &TreeArena, event: &PointerEvent) -> bool {
        for index in (0..self.press_chain.len()).rev() {
            let id = self.press_chain[index];
            let (_, stopped) = fire(arena, id, |h| h.fire_capture_press(event));
            if stopped {
                return true;
            }
        }
        false
    }

    fn typed_claims<T: 'static>(
        &self,
        arena: &TreeArena,
        origin: Option<NodeId>,
        event: &T,
    ) -> bool {
        let Some(origin) = origin else {
            return false;
        };
        crate::event::dispatch_up(arena, origin, event) == Propagation::Stop
    }

    /// Offers one drag event on the typed channel, then to its handler slot.
    ///
    /// All four drag dispatches are the same shape — build the info, let a typed listener claim it,
    /// otherwise hand it to the slot the phase names — so the shape is written once and the caller
    /// picks the slot. `held` is the one thing the info itself has to know: an ended drag reports no
    /// buttons, which is what tells a listener the gesture is over.
    fn drag_event(
        &mut self,
        arena: &TreeArena,
        captured: Option<NodeId>,
        state: DeliverState,
        invoke: fn(
            &crate::input::handlers::HandlerSet,
            &crate::input::event::DragInfo,
        ) -> Option<Propagation>,
    ) -> bool {
        let info = self.tracker.drag_info(state.position, state.held);
        if self.typed_claims(arena, captured, &info) {
            return true;
        }
        self.deliver_to(arena, captured, invoke, state)
    }

    /// Turns `pressed` on for every box the press passes through that declares the axis.
    ///
    /// `pressed` is a fact a box can *answer* without catching the press: `<g if @pressed {
    /// self-align="end" }>` holds no handler and absorbs nothing, yet the pointer is on it, and
    /// writing the axis only on the catching target left that gate a fact nobody ever wrote. The
    /// rule here is the one [`Self::update_hover`] already states for `hovered` — a declaration is
    /// participation — and it is CSS's `:active`, which reaches every element the press walks.
    ///
    /// The written nodes are kept apart from the press chain on purpose: capture, focus, drag and
    /// click delivery stay the catching node's business, so a box that merely themes itself on the
    /// press cannot claim the press.
    fn answer_press_axes(&mut self, arena: &mut TreeArena) -> bool {
        self.pressed_axes = self
            .chain
            .iter()
            .map(|hit| hit.id)
            .filter(|id| presses(arena, *id))
            .collect();
        let mut handled = false;
        for &id in &self.pressed_axes {
            handled |= write_axis_bit(arena, id, AxisTarget::Pressed, true);
        }
        handled
    }

    /// Turns `pressed` off wherever a press turned it on, and drops both chains.
    ///
    /// Every way a press can end lands here — the release, a cancelled gesture, a drag that ends
    /// without one — because a press that is dropped without its axis write leaves `if @pressed`
    /// holding forever.
    fn release_press(&mut self, arena: &mut TreeArena) -> bool {
        let mut handled = false;
        for &id in &self.press_chain {
            handled |= write_axis_bit(arena, id, AxisTarget::Pressed, false);
        }
        for &id in &self.pressed_axes {
            handled |= write_axis_bit(arena, id, AxisTarget::Pressed, false);
        }
        self.press_chain.clear();
        self.pressed_axes.clear();
        self.activated.clear();
        handled
    }

    fn handle_press(&mut self, arena: &mut TreeArena, event: &PointerEvent) -> bool {
        // Before a press can clear the band: PRIMARY holds the last thing selected (X11), so it has to
        // be read while that is still true. Deliberately here and not on every pointer sample — a walk
        // of every selectable leaf per move would be paid on the hottest path in the engine.
        self.refresh_primary(arena);
        if self.paste_primary(arena, event) {
            return true;
        }
        let mut handled = false;
        handled |= self.answer_press_axes(arena);
        let Some(index) = self.chain.iter().position(|hit| absorbs(&*arena, hit.id)) else {
            self.tracker.set_drag_enabled(true);
            self.clear_active_selection(arena);
            self.pending_collapse = None;
            self.pending_press = None;
            self.set_focus(arena, None);
            self.tracker.reset_burst();
            self.last_press = None;
            return handled;
        };
        let target = self.chain[index].id;
        self.tracker.set_capture(Some(target));
        let target_key = arena.get(target).key.clone();
        let same_target = match (&self.last_press, &target_key) {
            (Some((Some(previous), _)), Some(current)) => previous == current,
            (Some((None, previous)), None) => *previous == target,
            _ => false,
        };
        if !same_target {
            self.tracker.reset_burst();
        }
        self.last_press = Some((target_key, target));
        let mut press_chain: Vec<NodeId> = Vec::new();
        let mut absorbed = false;
        for hit in &self.chain[index..] {
            press_chain.push(hit.id);
            if arena.get(hit.id).style.hit_test == HitTest::Opaque {
                absorbed = true;
                break;
            }
        }
        self.press_chain = press_chain;
        // The capture pass, and the only walk in the engine that goes root-first. An ancestor that
        // wants to decide what a press *means* has to see it before the box it landed on does, and
        // a claim ends the press here: no descendant handler runs, and focus and the selection
        // ladder below are the defaults that claim skips.
        if self.press_capture(&*arena, event) {
            self.press_claimed = true;
            // Nothing inside a claimed press may turn into a drag either: the ancestor took the
            // gesture, and the drag ladder is the last thing that could still hand it back.
            self.tracker.set_drag_enabled(false);
            return true;
        }
        let draggable = self.press_chain.iter().any(|id| {
            let handlers = &arena.get(*id).state.input.handlers;
            handlers.handles_drag() || handlers.handles_swipe() || selectable(&*arena, *id)
        });
        self.tracker.set_drag_enabled(draggable);
        let has_pointer_down = self.press_chain.iter().any(|id| {
            arena
                .get(*id)
                .state
                .input
                .handlers
                .get()
                .is_some_and(|handlers| handlers.pointer_down.is_some())
        });
        if self.typed_claims(&*arena, Some(target), event) {
            // A listener claimed the press: no `on_pointer_down` runs, but focus and the selection
            // ladder still do — a prevented-down widget is still clickable, as in the DOM.
            handled = true;
        } else {
            let mut taken = false;
            if has_pointer_down {
                for &id in &self.press_chain {
                    let (fired, stopped) = fire(&*arena, id, |h| h.fire_pointer_down(event));
                    handled |= fired;
                    if stopped {
                        taken = true;
                        break;
                    }
                }
            } else {
                handled |= absorbed;
            }
            if !taken {
                handled |= self.activate_press(&*arena, event);
            }
        }
        self.press_selection(arena, event);
        handled
    }

    /// Fires the `click` of every press-activated box in the press chain, now.
    ///
    /// The click half of [`Self::handle_release`] at the other end of the same press, and
    /// deliberately the same walk: content handlers before the node's own set, innermost first, and
    /// a box that answers [`Propagation::Stop`] ends it. So activating at the press moves the *moment*
    /// of a click and changes nothing else about it — the payload is the release's, with the count
    /// this press will land as, and the press is otherwise an ordinary press (the `pressed` axis,
    /// focus, the selection ladder and every `on:pointer-down` handler all still run).
    ///
    /// Which boxes these are is [`Activation`]'s answer, and for the default it is the chain's: a
    /// press nothing can take back is a click already, so it is fired rather than held.
    fn activate_press(&mut self, arena: &TreeArena, event: &PointerEvent) -> bool {
        // The release only delivers a click for a press the tracker armed — the primary button, no
        // gesture in progress. The moment moves; what *qualifies* as a click does not, or a
        // right-click would open the panel that a left-click opens.
        if !self.tracker.click_armed() {
            return false;
        }
        let cancellable = press_cancellable(arena, &self.press_chain, event);
        self.activated = self
            .press_chain
            .iter()
            .copied()
            .filter(|id| arena.is_valid(*id) && activates_now(arena, *id, cancellable))
            .collect();
        if self.activated.is_empty() {
            return false;
        }
        let info = ClickInfo {
            position: event.position,
            click_count: self.tracker.pending_click(),
            // One contact: a box answered on the way down is answered by the first finger that
            // touched it, and a second finger that lands while one is held is not a new press.
            contacts: 1,
            alt: event.alt,
            shift: event.shift,
            ctrl: event.ctrl,
            meta: event.meta,
        };
        let mut handled = false;
        for &id in &self.activated {
            handled |= content_click(arena, id, &info);
            let (fired, stopped) = fire(arena, id, |h| h.fire_click(&info));
            handled |= fired;
            if stopped {
                break;
            }
        }
        handled
    }

    fn handle_release(
        &mut self,
        arena: &mut TreeArena,
        event: &PointerEvent,
        click: u32,
        contacts: u8,
    ) -> bool {
        if std::mem::take(&mut self.press_claimed) {
            // The press was claimed on the way in, so the release is only housekeeping: give back
            // the `pressed` axes and the hover, and hand nobody a click they never earned.
            let handled = self.release_press(arena);
            let handled = handled | self.update_hover(arena, event);
            return handled;
        }
        let mut handled = false;
        let origin = self.press_chain.first().copied();
        let released = self.typed_claims(&*arena, origin, event);
        handled |= released;
        let click_info = ClickInfo {
            position: event.position,
            click_count: click,
            contacts,
            alt: event.alt,
            shift: event.shift,
            ctrl: event.ctrl,
            meta: event.meta,
        };
        let clicked = click > 0 && self.typed_claims(&*arena, origin, &click_info);
        handled |= clicked;
        for &id in self.press_chain.iter() {
            let (fired_up, stopped_up) = if released {
                (false, true)
            } else {
                fire(&*arena, id, |h| h.fire_pointer_up(event))
            };
            handled |= fired_up;
            if stopped_up {
                break;
            }
            // A box that already received its click at the press is not asked again: `activated`
            // is the record of that, so a handler that changed the chain's handlers at the press
            // cannot make the release disagree with what was delivered.
            if click > 0
                && !clicked
                && self.chain.iter().any(|hit| hit.id == id)
                && !self.activated.contains(&id)
            {
                let info = ClickInfo {
                    position: event.position,
                    click_count: click,
                    contacts,
                    alt: event.alt,
                    shift: event.shift,
                    ctrl: event.ctrl,
                    meta: event.meta,
                };
                // Content clicks (span handlers, T5.3) fire innermost-first,
                // before the node's own handler set — the DOM order.
                handled |= content_click(&*arena, id, &info);
                let (fired_click, stopped_click) = fire(&*arena, id, |h| h.fire_click(&info));
                handled |= fired_click;
                if stopped_click {
                    break;
                }
            }
        }
        handled |= self.release_press(arena);
        self.release_selection(arena, click);
        handled |= self.update_hover(arena, event);
        handled
    }

    fn deliver_to(
        &mut self,
        arena: &TreeArena,
        target: Option<NodeId>,
        invoke: fn(
            &crate::input::handlers::HandlerSet,
            &crate::input::event::DragInfo,
        ) -> Option<Propagation>,
        state: DeliverState,
    ) -> bool {
        let DeliverState { position, held } = state;
        let Some(target) = target else {
            return false;
        };
        if !arena.is_valid(target) {
            self.tracker.set_capture(None);
            return false;
        }
        let Some(start) = self.press_chain.iter().position(|id| *id == target) else {
            self.tracker.set_capture(None);
            return false;
        };
        let info = self.tracker.drag_info(position, held);
        for &id in &self.press_chain[start..] {
            if !arena.is_valid(id) {
                continue;
            }
            let slot = match arena.get(id).state.input.handlers.get() {
                Some(handlers) => {
                    let _eval_node = crate::reactive::context::enter_node(id, arena);
                    invoke(handlers, &info)
                }
                None => None,
            };
            if slot.is_some() {
                return true;
            }
        }
        false
    }

    /// Delivers one plain move: hover first, then the typed channel, then the
    /// `pointer-move` slots along the chain.
    ///
    /// A separate body because it is entirely independent of the gesture state
    /// around it — the same walk runs whether or not a button is held.
    fn pointer_move(&mut self, arena: &mut TreeArena, event: &PointerEvent) -> bool {
        let mut handled = self.update_hover(arena, event);
        let origin = self.chain.first().map(|hit| hit.id);
        if self.typed_claims(&*arena, origin, event) {
            return true;
        }
        for hit in &self.chain {
            let (fired, stopped) = fire(&*arena, hit.id, |h| h.fire_pointer_move(event));
            handled |= fired;
            if stopped {
                break;
            }
        }
        handled
    }

    /// Dispatches one multi-contact sample: the geometry, and the swipe the
    /// gesture's end may have earned.
    ///
    /// Two events from one sample on purpose — a pinch reports where the contacts
    /// are, a swipe reports that the gesture was thrown — and the order is the one
    /// a handler wants: commit the zoom, then react to the throw.
    fn dispatch_gesture(&mut self, arena: &mut TreeArena, info: &PinchInfo) -> bool {
        let mut handled = self.pinch_event(arena, info);
        if info.phase.is_end() {
            let distance = self.tracker.gesture_distance();
            handled |= self.swipe_event(arena, &info.velocity, distance, info.contacts);
        }
        handled
    }

    /// The one-finger half of the swipe decision, read from the drag the primary
    /// tracker already measured.
    fn swipe_from_drag(&mut self, arena: &mut TreeArena, position: Point) -> bool {
        let drag = self.tracker.drag_info(position, false);
        let distance = drag.delta.x.hypot(drag.delta.y);
        self.swipe_event(arena, &drag.velocity, distance, 1)
    }

    /// Offers a pinch on the typed channel, then to the `pinch` slot above the
    /// gesture's target.
    ///
    /// The target is the **common ancestor** of the two contacts' press targets,
    /// decided once when the gesture starts: two fingers landing on two sibling
    /// rows is a pinch of the list, and choosing either row would be arbitrary.
    /// The walk from there is a bubble, like every other event — an ancestor with
    /// no slot is skipped, and `Propagation::Stop` ends it.
    fn pinch_event(&mut self, arena: &mut TreeArena, info: &PinchInfo) -> bool {
        if info.phase == GesturePhase::Started {
            self.gesture_target = self.gesture_origin(arena);
        }
        let Some(target) = self.gesture_target.filter(|id| arena.is_valid(*id)) else {
            self.gesture_target = None;
            return false;
        };
        let mut handled = self.typed_claims(&*arena, Some(target), info);
        if !handled {
            let mut id = Some(target);
            while let Some(node) = id {
                let slot = arena
                    .get(node)
                    .state
                    .input
                    .handlers
                    .get()
                    .map_or_else(Handler::default, |handlers| handlers.pinch.clone());
                if slot.is_some() {
                    let _eval_node = crate::reactive::context::enter_node(node, &*arena);
                    let propagation =
                        crate::runtime::callback_budget::measure("input:pinch", || {
                            slot.invoke(info)
                        });
                    handled = true;
                    if propagation == Propagation::Stop {
                        break;
                    }
                }
                id = arena.parent(node);
            }
        }
        if info.phase.is_end() {
            self.gesture_target = None;
        }
        handled
    }

    /// Offers a swipe to the chain that owns the gesture it closed.
    ///
    /// The decision itself is [`crate::input::gesture::swipe`] — one rule, so a
    /// one-finger flick and a two-finger one cannot disagree. What is local is
    /// *where* it lands: a two-contact gesture's target (the common ancestor it
    /// started on), or, for a single finger, the press that threw it.
    fn swipe_event(
        &mut self,
        arena: &mut TreeArena,
        velocity: &Point,
        distance: f32,
        contacts: u8,
    ) -> bool {
        let Some(info) = crate::input::gesture::swipe(*velocity, distance, contacts) else {
            return false;
        };
        let origin = self
            .gesture_target
            .or_else(|| self.press_chain.first().copied())
            .or_else(|| self.chain.first().map(|hit| hit.id));
        let Some(target) = origin.filter(|id| arena.is_valid(*id)) else {
            return false;
        };
        let mut handled = self.typed_claims(&*arena, Some(target), &info);
        if !handled {
            let mut id = Some(target);
            while let Some(node) = id {
                let slot = arena
                    .get(node)
                    .state
                    .input
                    .handlers
                    .get()
                    .map_or_else(Handler::default, |handlers| handlers.swipe.clone());
                if slot.is_some() {
                    let _eval_node = crate::reactive::context::enter_node(node, &*arena);
                    let propagation =
                        crate::runtime::callback_budget::measure("input:swipe", || {
                            slot.invoke(&info)
                        });
                    handled = true;
                    if propagation == Propagation::Stop {
                        break;
                    }
                }
                id = arena.parent(node);
            }
        }
        handled
    }

    /// Where a gesture that just started belongs: the closest node that contains
    /// both contacts' targets.
    fn gesture_origin(&self, arena: &TreeArena) -> Option<NodeId> {
        let first = self
            .press_chain
            .first()
            .copied()
            .filter(|n| arena.is_valid(*n));
        let second = self
            .chain
            .first()
            .map(|hit| hit.id)
            .filter(|n| arena.is_valid(*n));
        match (first, second) {
            (Some(a), Some(b)) => Some(common_ancestor(arena, a, b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        }
    }

    fn update_hover(&mut self, arena: &mut TreeArena, event: &PointerEvent) -> bool {
        // Hover tracking is wider than press targeting: a box that only
        // styles itself on hover (`if @hovered { fill=... }`) has no handlers
        // and targets no press, but the pointer is still over it — a node
        // declaring a hovered axis participates.
        let next = self
            .chain
            .iter()
            .find(|hit| absorbs(arena, hit.id) || hovers(arena, hit.id))
            .map(|hit| hit.id);
        if next == self.hovered {
            if next.is_some() {
                self.hover_position = Some(event.position);
            }
            return false;
        }
        let mut handled = false;
        if let Some(leaving) = self.hovered {
            if arena.is_valid(leaving) {
                // The last position *inside*, not the destination: the move that reports the leave
                // has already carried the pointer out of the box.
                let info = HoverInfo {
                    position: self.hover_position.unwrap_or(event.position),
                    kind: event.kind,
                    force: event.force,
                };
                handled |= fire(arena, leaving, |h| h.fire_pointer_leave(&info)).0;
                handled |= write_axis_bit(arena, leaving, AxisTarget::Hovered, false);
            }
        }
        if let Some(entering) = next {
            let info = HoverInfo {
                position: event.position,
                kind: event.kind,
                force: event.force,
            };
            // Hover rides the typed channel too, so a tooltip or a hover-driven animation can listen
            // without declaring an `on_pointer_enter` slot it does not otherwise want.
            handled |=
                super::super::event::dispatch_up(arena, entering, &info) == Propagation::Stop;
            handled |= fire(arena, entering, |h| h.fire_pointer_enter(&info)).0;
            handled |= write_axis_bit(arena, entering, AxisTarget::Hovered, true);
        }
        self.hovered = next;
        self.hover_position = next.map(|_| event.position);
        handled
    }

    pub fn dispatch_key(&mut self, arena: &mut TreeArena, root: NodeId, key: &KeyEvent) -> bool {
        // Kept current the same way `dispatch` keeps it: the key walk starts at the
        // root when nothing owns focus, so it must not depend on a pointer having
        // happened first.
        self.root = Some(root);
        if !key.pressed {
            return self.dispatch_key_release(arena, root, key);
        }
        // A key can move or clear the band, so PRIMARY is read before it lands.
        self.refresh_primary(arena);
        let route_to_handlers_first = reaches_handlers_first(&key.code);
        // Typed listeners get first refusal: a subscription on an ancestor is an interceptor for keys
        // the way an `on:key` attribute is for the element itself. A key is `'static` and
        // `Clone`, so it needs no special case to travel this channel — `subscribe::<KeyEvent>()` is
        // the same call as `subscribe::<TaskEvent>()`.
        let origin = self.focused.filter(|n| arena.is_valid(*n)).unwrap_or(root);
        if crate::event::dispatch_up(&*arena, origin, key) == Propagation::Stop {
            return true;
        }
        let handler_fired = route_to_handlers_first && self.fire_key_chain(arena, key, false);
        // Document-wide select-all is the page's action, not the focused run's: it answers Ctrl+A
        // wherever the pointer or focus happens to be, which is what a browser does. It used to be
        // the focused leaf's business, which quietly made Ctrl+A a paragraph action.
        let selects_all = key
            .command_char()
            .is_some_and(|c| c.eq_ignore_ascii_case(&'a'));
        if !handler_fired && key.command_modifier() && selects_all && self.select_all(arena) {
            return true;
        }
        let Some(node) = self
            .focused
            .filter(|n| arena.is_valid(*n) && selectable(arena, *n))
        else {
            return if route_to_handlers_first {
                handler_fired
            } else {
                self.fire_key_chain(arena, key, false)
            };
        };

        self.dispatch_key_content(arena, node, key)
    }

    fn dispatch_key_content(
        &mut self,
        arena: &mut TreeArena,
        node: NodeId,
        key: &KeyEvent,
    ) -> bool {
        if let Some(result) = self.dispatch_key_shortcuts(arena, node, key) {
            return result;
        }
        // Every other key is content navigation: the focused leaf interprets
        // it against its own content (arrows, word edges, line boundaries,
        // select-all). `None` = not navigation; the router tracks focus, the
        // vertical goal-x memory, and the unchanged-span gate, exactly as
        // before.
        let Some(primitive) = arena.get(node).kind.primitive_rc() else {
            return false;
        };
        // An editable run owns its content: typing, Enter and Backspace/Delete mutate the leaf
        // instead of moving a caret, so this runs before navigation. The leaf reports whether the
        // text really changed, which keeps a consumed-but-inert key (Backspace at offset 0) from
        // re-measuring the whole subtree.
        if let Some(outcome) = primitive.edit_content(&mut arena.get_mut(node).state, key) {
            // Consumed either way: in an editable run an edit key is never a navigation key.
            self.key_goal_x = None;
            return self.apply_edit(arena, node, outcome);
        }
        let Some((span, goal)) =
            primitive.key_on_content(&arena.get(node).state, key, self.key_goal_x)
        else {
            return false;
        };
        self.key_goal_x = goal;
        // Before the span is applied: an Up/Down move has to be interpreted against the affinity the
        // *previous* move left, and then recorded for the next one.
        self.record_affinity(arena, node, key);
        if current_selection(arena, node) == Some(span) {
            return false;
        }
        self.apply_key_selection(arena, node, span)
    }

    fn dispatch_key_shortcuts(
        &mut self,
        arena: &mut TreeArena,
        node: NodeId,
        key: &KeyEvent,
    ) -> Option<bool> {
        self.dispatch_insert_shortcut(arena, key)
            .or_else(|| self.dispatch_copy_shortcut(arena, node, key))
            .or_else(|| self.dispatch_history_shortcut(arena, node, key))
    }

    fn dispatch_insert_shortcut(&mut self, arena: &mut TreeArena, key: &KeyEvent) -> Option<bool> {
        // `Ctrl+Insert`/`Shift+Insert`: the Windows and X11 spellings of copy and paste. They are
        // separate from the letter chords because `Insert` types nothing, so neither path can be
        // written in terms of `command_char`.
        if matches!(key.code, KeyCode::Insert) && !key.alt && !key.meta {
            if key.ctrl {
                if let Some(copied) = self.clipboard_content_for(arena) {
                    if !copied.is_empty() {
                        self.clipboard = Some(ClipboardPayload::Text(copied));
                    }
                }
                return Some(true);
            }
            if key.shift {
                let text = self.clipboard_text().unwrap_or_default().to_string();
                return Some(self.dispatch_paste(arena, &text));
            }
        }
        None
    }

    fn dispatch_copy_shortcut(
        &mut self,
        arena: &mut TreeArena,
        node: NodeId,
        key: &KeyEvent,
    ) -> Option<bool> {
        // The clipboard is engine state, so copy and cut read the active selection through the
        // leaves' protocol here, before delegation. (With no laid-out content no span can exist
        // anywhere, so skipping the old content/line gates for these paths is behavior-identical.)
        if key.command_modifier() || key.ctrl {
            if let Some(c) = key.command_char() {
                if c.eq_ignore_ascii_case(&'c') || c.eq_ignore_ascii_case(&'x') {
                    if c.eq_ignore_ascii_case(&'x') {
                        self.cut_focused(arena, node);
                    } else if let Some(copied) = self.clipboard_content_for(arena) {
                        if !copied.is_empty() {
                            self.clipboard = Some(ClipboardPayload::Text(copied));
                        }
                    }
                    return Some(false);
                }
            }
        }
        None
    }

    fn dispatch_history_shortcut(
        &mut self,
        arena: &mut TreeArena,
        node: NodeId,
        key: &KeyEvent,
    ) -> Option<bool> {
        if !(key.command_modifier() || key.ctrl) {
            return None;
        }
        let c = key.command_char()?;
        // `Ctrl+Z` stays with the focused run; `Ctrl+Shift+Z` and `Ctrl+Y` redo.
        let forward = match (c.to_ascii_lowercase(), key.shift) {
            ('z', false) => false,
            ('z', true) | ('y', false) => true,
            _ => return None,
        };
        self.dispatch_history(arena, node, forward).then_some(true)
    }

    /// Routes a key release: the typed channel, then the `key-up` slots, then stop.
    ///
    /// Everything after the release branch in [`Self::dispatch_key`] is the *press* path — typing,
    /// caret moves, clipboard chords, page scroll — and running any of it on a release would do the
    /// work twice, because the platform sends both ends of every physical press. What a release can
    /// legitimately do is end a state its press started: a peek overlay closing, a walk stopping, a
    /// chord layering itself. That is exactly what `on:key-up` and a `pressed: false` subscriber are
    /// for, so the path is the two walks and nothing else.
    fn dispatch_key_release(
        &mut self,
        arena: &mut TreeArena,
        root: NodeId,
        key: &KeyEvent,
    ) -> bool {
        // No `refresh_primary` here, unlike the press path: a release moves no caret and edits no
        // content, so the band it would read is the one the press already left current.
        let origin = self.focused.filter(|n| arena.is_valid(*n)).unwrap_or(root);
        if crate::event::dispatch_up(&*arena, origin, key) == Propagation::Stop {
            return true;
        }
        self.fire_key_chain(arena, key, true)
    }
}

/// Whether a key is asked of the handlers before the content leaf acts on it.
///
/// The keys a leaf already understands — arrows, pages, editing, typing — are offered to the focus
/// chain first, so a viewport or a field can claim them. Every other key has nothing a leaf would do
/// with it, so the chain is asked after the content path rather than before: one walk either way,
/// but the order decides who owns the key.
fn reaches_handlers_first(code: &KeyCode) -> bool {
    matches!(
        code,
        KeyCode::Escape
            | KeyCode::Left
            | KeyCode::Right
            | KeyCode::Up
            | KeyCode::Down
            | KeyCode::Home
            | KeyCode::End
            | KeyCode::Insert
            | KeyCode::PageUp
            | KeyCode::PageDown
            | KeyCode::Char(_)
            | KeyCode::Text(_)
            | KeyCode::Enter
            | KeyCode::Backspace
            | KeyCode::Delete
            | KeyCode::Tab
    )
}

#[inline]
/// Whether the node styles itself on hover: it declares a hovered axis, so
/// the router must track the pointer over it even with no handlers.
fn hovers(arena: &TreeArena, id: NodeId) -> bool {
    arena
        .get(id)
        .state
        .input
        .axes
        .as_ref()
        .is_some_and(|axes| axes.declares("hovered"))
}

#[inline]
/// Whether the node answers the press: it declares a pressed axis, so the
/// router writes it even when the box catches nothing (`if @pressed { … }` on
/// a `<g>` is a gate with no handler behind it).
fn presses(arena: &TreeArena, id: NodeId) -> bool {
    arena
        .get(id)
        .state
        .input
        .axes
        .as_ref()
        .is_some_and(|axes| axes.declares("pressed"))
}

/// The closest node that is an ancestor of both `a` and `b` — `a` itself when one
/// contains the other.
///
/// Walks `a`'s ancestry outward and stops at the first node `b` also sits under:
/// the tree is deep and narrow, so this is a handful of parent hops, not a set.
fn common_ancestor(arena: &TreeArena, a: NodeId, b: NodeId) -> NodeId {
    let mut candidate = Some(a);
    while let Some(node) = candidate {
        let mut probe = Some(b);
        while let Some(ancestor) = probe {
            if ancestor == node {
                return node;
            }
            probe = arena.parent(ancestor);
        }
        candidate = arena.parent(node);
    }
    a
}

fn absorbs(arena: &TreeArena, id: NodeId) -> bool {
    !arena.get(id).state.input.handlers.is_empty()
        // A typed listener is a listener: `ref.subscribe::<ClickInfo>()` names this node as the
        // place its events belong, so the node is a target even with no handler slot filled. The
        // alternative — subscribers only hearing events something else made the node a target for
        // — is why a ref on a plain leaf felt dead.
        || !arena.get(id).state.input.typed.is_empty()
        || arena.get(id).style.hit_test == HitTest::Opaque
        || selectable(arena, id)
        || arena
            .get(id)
            .kind
            .primitive()
            .is_some_and(|p| p.has_clickable_content())
}

/// Fires the content click of a leaf target (T5.3 span handlers).
///
/// The router owns the window→leaf mapping — the same inverse transform the
/// selection caret uses — so the leaf only ever sees a local point.
fn content_click(arena: &TreeArena, id: NodeId, click: &ClickInfo) -> bool {
    let node = arena.get(id);
    let Some(primitive) = node.kind.primitive() else {
        return false;
    };
    if !primitive.has_clickable_content() {
        return false;
    }
    let local = arena
        .node_absolute_transform(id)
        .inverse()
        .map(|inverse| inverse.transform_point(click.position))
        .unwrap_or(click.position);
    primitive.click_content_at(&node.state, local, click)
}

#[inline]
pub(super) fn fire(
    arena: &TreeArena,
    id: NodeId,
    invoke: impl FnOnce(&crate::input::handlers::HandlerSet) -> Propagation,
) -> (bool, bool) {
    if !arena.is_valid(id) {
        return (false, false);
    }
    match arena.get(id).state.input.handlers.get() {
        Some(handlers) => {
            let _eval_node = crate::reactive::context::enter_node(id, arena);
            let propagation =
                crate::runtime::callback_budget::measure("input:pointer", || invoke(handlers));
            (true, propagation == Propagation::Stop)
        }
        None => (false, false),
    }
}

impl Default for PointerRouter {
    fn default() -> Self {
        Self::new()
    }
}

/// Whether this box's click fires at the press, given what the chain said about taking it back.
///
/// A style read rather than handler state: the declaration outlives the closures, and a group that
/// declares it may not be the node carrying the handler.
#[inline]
fn activates_now(arena: &TreeArena, id: NodeId, cancellable: bool) -> bool {
    arena.get(id).style.activation.activates_on_down(cancellable)
}

/// Whether anything in the press chain could still turn this press into something other than a
/// click, which is the one fact [`Activation::Auto`] derives from.
///
/// Every term is a way the press can be taken back: a drag or swipe that starts once the pointer
/// travels, a selectable run that starts a selection instead, clickable content whose span is
/// hit-tested at the click's position, `on:long-press` turning a hold into its own event, and
/// `on:pointer-up`, which reads the release and must be handed it before a click that follows.
///
/// The last term is the device: a contact that can be joined by a second one makes a press that may
/// still become a gesture, and a click fired at it could not be taken back — a two-finger tap would
/// land as a click from whichever finger went down first. A mouse press cannot be joined.
///
/// A term missing here is a click that fires when the user meant to drag, so each one is tested in
/// `input/activation_tests.rs` rather than trusted.
fn press_cancellable(arena: &TreeArena, chain: &[NodeId], event: &PointerEvent) -> bool {
    if event.kind != PointerKind::Mouse {
        return true;
    }
    chain.iter().any(|id| {
        if !arena.is_valid(*id) {
            return false;
        }
        let node = arena.get(*id);
        if node
            .kind
            .primitive()
            .is_some_and(|primitive| primitive.has_clickable_content())
        {
            return true;
        }
        let handlers = &node.state.input.handlers;
        handlers.handles_drag()
            || handlers.handles_swipe()
            || selectable(arena, *id)
            || handlers
                .get()
                .is_some_and(|set| set.long_press.is_some() || set.pointer_up.is_some())
    })
}

#[inline]
pub fn is_press(event: &PointerEvent) -> bool {
    event.phase == PointerPhase::Down
}

/// The cursor a hit chain resolves to.
///
/// Pure over the pairs seen while walking outward — `(explicit cursor, holds selectable content)` —
/// so the precedence is testable without a laid-out tree: an explicit declaration always beats an
/// implicit I-beam, and the arrow is what a silent chain ends with.
fn resolve_cursor(chain: impl Iterator<Item = (Option<CursorIcon>, bool)>) -> CursorIcon {
    for (explicit, is_selectable) in chain {
        if let Some(cursor) = explicit {
            return cursor;
        }
        if is_selectable {
            return CursorIcon::Ibeam;
        }
    }
    CursorIcon::Default
}

#[cfg(test)]
mod cursor_tests {
    use super::*;

    fn resolve(chain: &[(Option<CursorIcon>, bool)]) -> CursorIcon {
        resolve_cursor(chain.iter().copied())
    }

    #[test]
    fn an_empty_chain_is_the_arrow() {
        assert_eq!(resolve(&[]), CursorIcon::Default);
        assert_eq!(
            resolve(&[(None, false), (None, false)]),
            CursorIcon::Default
        );
    }

    #[test]
    fn the_nearest_declaration_wins() {
        let chain = [
            (Some(CursorIcon::Pointer), false),
            (Some(CursorIcon::Grab), false),
        ];
        assert_eq!(resolve(&chain), CursorIcon::Pointer, "nearest is first");
    }

    #[test]
    fn an_explicit_cursor_beats_the_implicit_beam_on_the_same_node() {
        assert_eq!(
            resolve(&[(Some(CursorIcon::Pointer), true)]),
            CursorIcon::Pointer
        );
        assert_eq!(resolve(&[(None, true)]), CursorIcon::Ibeam);
    }

    #[test]
    fn selectable_content_stops_the_walk_before_an_ancestor_speaks() {
        // A text run inside a card that asks for a hand: the text keeps its I-beam.
        let chain = [(None, true), (Some(CursorIcon::Pointer), false)];
        assert_eq!(resolve(&chain), CursorIcon::Ibeam);
    }
}

/// Which router-written axis a write targets.
#[derive(Clone, Copy)]
pub(crate) enum AxisTarget {
    Hovered,
    Pressed,
    Focused,
}

/// Writes one axis bit on a node's declared axes and marks the node's interaction
/// state dirty when the bit flips.
///
/// `INTERACTION` is a *fact* — "this node's interaction state changed" — and not a domain. The
/// domains are resolved by the reader: every binding on the node registered a subscriber carrying
/// the flags it would invalidate (`measure_sub`, `paint_sub`, `scroll_sub` in `container_def`), and the
/// scheduler re-runs those subscribers when it sees the mark. Marking `PAINT` here instead is how
/// `if @hovered { w=320 }` came to compile and never move the box.
///
/// A node without axes, or with the axis undeclared in its `AXES`, skips.
pub(crate) fn write_axis_bit(
    arena: &mut TreeArena,
    id: NodeId,
    target: AxisTarget,
    on: bool,
) -> bool {
    // A chain is a record of a moment, and a node can be gone by the time the record is given back:
    // a press-activated click mounts its panel under the press, a handler unmounts the box it was on,
    // and any rebuild replaces the subtree the press landed in. An axis nobody holds is not owed a
    // write, so a dangling id answers "nothing to give back" rather than the arena's panic.
    if !arena.is_valid(id) {
        return false;
    }
    let Some(handle) = arena
        .get(id)
        .state
        .input
        .axes
        .as_ref()
        .map(|axes| axes.handle.clone())
    else {
        return false;
    };
    // The write answers whether it changed anything, and an undeclared name answers no: a node
    // that does not publish `hovered` is not dirtied by a hover over it.
    let name = match target {
        AxisTarget::Hovered => "hovered",
        AxisTarget::Pressed => "pressed",
        AxisTarget::Focused => "focused",
    };
    if !handle.write_flag(name, on) {
        return false;
    }
    // Every node that reads this store, the owner included: an axis read by another instance's
    // condition is one write feeding two nodes, and dirtying only the owner would leave the reader
    // showing a stale answer forever. `id` is marked unconditionally — it is the node the write came
    // through, whatever the store has been told about its owner.
    arena.mark_dirty(id, crate::tree::flags::DirtyFlags::INTERACTION);
    for reader in handle.watched_nodes() {
        if reader != id {
            arena.mark_dirty(reader, crate::tree::flags::DirtyFlags::INTERACTION);
        }
    }
    true
}
