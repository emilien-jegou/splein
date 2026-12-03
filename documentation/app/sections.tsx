import ViewMacro from "./components/sections/01ViewMacro.mdx";
import Group from "./components/sections/02Group.mdx";
import Text from "./components/sections/03Text.mdx";
import MarginPadding from "./components/sections/04MarginPadding.mdx";
import FillStrokeRadius from "./components/sections/05FillStrokeRadius.mdx";
import Anchors from "./components/sections/06Anchors.mdx";
import Alignment from "./components/sections/07Alignment.mdx";
import Scroll from "./components/sections/08Scroll.mdx";
import Signals from "./components/sections/09Signals.mdx";
import Transitions from "./components/sections/10Transitions.mdx";
import Transform from "./components/sections/11Transform.mdx";
import Opacity from "./components/sections/12Opacity.mdx";
import Playback from "./components/sections/13Playback.mdx";
import Springs from "./components/sections/14Springs.mdx";
import PressFeedback from "./components/sections/15PressFeedback.mdx";
import DragReorder from "./components/sections/16DragReorder.mdx";
import FrameClock from "./components/sections/17FrameClock.mdx";
import Shadows from "./components/sections/18Shadows.mdx";
import TextLayout from "./components/sections/19TextLayout.mdx";
import TextWrap from "./components/sections/20TextWrap.mdx";
import AutoGrid from "./components/sections/21AutoGrid.mdx";
import SelectableText from "./components/sections/22SelectableText.mdx";
import VectorGraphic from "./components/sections/23VectorGraphic.mdx";
import Overlay from "./components/sections/24Overlay.mdx";
import Context from "./components/sections/25Context.mdx";
import HitTest from "./components/sections/26HitTest.mdx";
import LightEnvironment from "./components/sections/27LightEnvironment.mdx";
import AppExtension from "./components/sections/28AppExtension.mdx";
import HeadlessEngine from "./components/sections/29HeadlessEngine.mdx";
import HotReload from "./components/sections/30HotReload.mdx";
import KeyedFor from "./components/sections/31KeyedFor.mdx";
import ElementRef from "./components/sections/32ElementRef.mdx";
import DynamicProp from "./components/sections/33DynamicProp.mdx";
import Visible from "./components/sections/34Visible.mdx";
import FontFamily from "./components/sections/35FontFamily.mdx";
import ControlFlow from "./components/sections/36ControlFlow.mdx";
import Fonts from "./components/sections/37Fonts.mdx";
import Components from "./components/sections/38Components.mdx";
import Gotchas from "./components/sections/39Gotchas.mdx";
import PropReference from "./components/sections/40PropReference.mdx";
import Testing from "./components/sections/41Testing.mdx";
import AppEnv from "./components/sections/42AppEnv.mdx";
import Toolkits from "./components/sections/43Toolkits.mdx";
import QueryStore from "./components/sections/44QueryStore.mdx";
import Router from "./components/sections/45Router.mdx";
import IntlUtil from "./components/sections/46IntlUtil.mdx";
import SystemToolkits from "./components/sections/47SystemToolkits.mdx";
import Effects from "./components/sections/48Effects.mdx";
import GettingStarted from "./components/sections/00GettingStarted.mdx";
import Focus from "./components/sections/49Focus.mdx";
import Performance from "./components/sections/50Performance.mdx";
import Libs_auth from "./components/sections/libs/auth.mdx";
import Libs_bluetooth from "./components/sections/libs/bluetooth.mdx";
import Libs_color from "./components/sections/libs/color.mdx";
import Libs_common from "./components/sections/libs/common.mdx";
import Libs_dbus from "./components/sections/libs/dbus.mdx";
import Libs_desktop from "./components/sections/libs/desktop.mdx";
import Libs_display from "./components/sections/libs/display.mdx";
import Libs_intl from "./components/sections/libs/intl.mdx";
import Libs_io from "./components/sections/libs/io.mdx";
import Libs_media from "./components/sections/libs/media.mdx";
import Libs_monitor from "./components/sections/libs/monitor.mdx";
import Libs_net from "./components/sections/libs/net.mdx";
import Libs_network from "./components/sections/libs/network.mdx";
import Libs_notifications from "./components/sections/libs/notifications.mdx";
import Libs_polkit from "./components/sections/libs/polkit.mdx";
import Libs_power from "./components/sections/libs/power.mdx";
import Libs_query from "./components/sections/libs/query.mdx";
import Libs_router from "./components/sections/libs/router.mdx";
import Libs_sound from "./components/sections/libs/sound.mdx";
import Libs_store from "./components/sections/libs/store.mdx";
import Libs_system from "./components/sections/libs/system.mdx";
import Libs_tray from "./components/sections/libs/tray.mdx";
import Libs_util from "./components/sections/libs/util.mdx";
import Libs_xdg from "./components/sections/libs/xdg.mdx";
import LibsIndex from "./components/sections/libs-index.mdx";

export type Section = {
  id: string;
  title: string;
  Component: React.ComponentType;
};

/** The flat registry: one entry per concept, in teaching order. */
export const SECTIONS: Record<string, Section> = {
  "view-macro": { id: "view-macro", title: "The view! macro", Component: ViewMacro },
  group: { id: "group", title: "Group", Component: Group },
  text: { id: "text", title: "Text", Component: Text },
  "margin-padding": { id: "margin-padding", title: "Margin & padding", Component: MarginPadding },
  "fill-stroke-radius": { id: "fill-stroke-radius", title: "Fill, shape & outline", Component: FillStrokeRadius },
  anchors: { id: "anchors", title: "Anchors", Component: Anchors },
  alignment: { id: "alignment", title: "Alignment", Component: Alignment },
  scroll: { id: "scroll", title: "Scroll", Component: Scroll },
  signals: { id: "signals", title: "Signals", Component: Signals },
  transitions: { id: "transitions", title: "Transitions", Component: Transitions },
  transform: { id: "transform", title: "Transform", Component: Transform },
  opacity: { id: "opacity", title: "Opacity", Component: Opacity },
  playback: { id: "playback", title: "Playback", Component: Playback },
  springs: { id: "springs", title: "Springs", Component: Springs },
  "press-feedback": { id: "press-feedback", title: "Press feedback", Component: PressFeedback },
  "drag-reorder": { id: "drag-reorder", title: "Drag & reorder", Component: DragReorder },
  "frame-clock": { id: "frame-clock", title: "Frame clock", Component: FrameClock },
  shadows: { id: "shadows", title: "Shadows", Component: Shadows },
  "text-layout": { id: "text-layout", title: "Text layout", Component: TextLayout },
  "text-wrap": { id: "text-wrap", title: "Text wrap", Component: TextWrap },
  "auto-grid": { id: "auto-grid", title: "Auto grid", Component: AutoGrid },
  "selectable-text": { id: "selectable-text", title: "Selectable text", Component: SelectableText },
  "vector-graphic": { id: "vector-graphic", title: "Vector paths", Component: VectorGraphic },
  overlay: { id: "overlay", title: "Overlay", Component: Overlay },
  context: { id: "context", title: "Context", Component: Context },
  "hit-test": { id: "hit-test", title: "Hit testing", Component: HitTest },
  "light-environment": { id: "light-environment", title: "Light environment", Component: LightEnvironment },
  "app-extension": { id: "app-extension", title: "App extensions", Component: AppExtension },
  "headless-engine": { id: "headless-engine", title: "Headless engine", Component: HeadlessEngine },
  "hot-reload": { id: "hot-reload", title: "Hot reload", Component: HotReload },
  "keyed-for": { id: "keyed-for", title: "Keyed lists", Component: KeyedFor },
  "element-ref": { id: "element-ref", title: "Element refs", Component: ElementRef },
  "dynamic-prop": { id: "dynamic-prop", title: "Dynamic props", Component: DynamicProp },
  visible: { id: "visible", title: "Visible", Component: Visible },
  "font-family": { id: "font-family", title: "Font family", Component: FontFamily },
  "control-flow": { id: "control-flow", title: "Control flow", Component: ControlFlow },
  fonts: { id: "fonts", title: "Fonts — the whole story", Component: Fonts },
  components: { id: "components", title: "Defining components", Component: Components },
  gotchas: { id: "gotchas", title: "Gotchas", Component: Gotchas },
  "prop-reference": { id: "prop-reference", title: "Prop reference", Component: PropReference },
  testing: { id: "testing", title: "Testing", Component: Testing },
  "app-env": { id: "app-env", title: "App & environment", Component: AppEnv },
  toolkits: { id: "toolkits", title: "Toolkits", Component: Toolkits },
  "query-store": { id: "query-store", title: "Async data — use_query", Component: QueryStore },
  router: { id: "router", title: "Routing", Component: Router },
  intl: { id: "intl", title: "Time & locale", Component: IntlUtil },
  "system-toolkits": { id: "system-toolkits", title: "System toolkits", Component: SystemToolkits },
  effects: { id: "effects", title: "Effects", Component: Effects },
  "getting-started": { id: "getting-started", title: "Getting started", Component: GettingStarted },
  focus: { id: "focus", title: "Keyboard & focus", Component: Focus },
  performance: { id: "performance", title: "Performance", Component: Performance },
  "libs-auth": { id: "libs-auth", title: "auth", Component: Libs_auth },
  "libs-bluetooth": { id: "libs-bluetooth", title: "bluetooth", Component: Libs_bluetooth },
  "libs-color": { id: "libs-color", title: "color", Component: Libs_color },
  "libs-common": { id: "libs-common", title: "common", Component: Libs_common },
  "libs-dbus": { id: "libs-dbus", title: "dbus", Component: Libs_dbus },
  "libs-desktop": { id: "libs-desktop", title: "desktop", Component: Libs_desktop },
  "libs-display": { id: "libs-display", title: "display", Component: Libs_display },
  "libs-intl": { id: "libs-intl", title: "intl", Component: Libs_intl },
  "libs-io": { id: "libs-io", title: "io", Component: Libs_io },
  "libs-media": { id: "libs-media", title: "media", Component: Libs_media },
  "libs-monitor": { id: "libs-monitor", title: "monitor", Component: Libs_monitor },
  "libs-net": { id: "libs-net", title: "net", Component: Libs_net },
  "libs-network": { id: "libs-network", title: "network", Component: Libs_network },
  "libs-notifications": { id: "libs-notifications", title: "notifications", Component: Libs_notifications },
  "libs-polkit": { id: "libs-polkit", title: "polkit", Component: Libs_polkit },
  "libs-power": { id: "libs-power", title: "power", Component: Libs_power },
  "libs-query": { id: "libs-query", title: "query", Component: Libs_query },
  "libs-router": { id: "libs-router", title: "router", Component: Libs_router },
  "libs-sound": { id: "libs-sound", title: "sound", Component: Libs_sound },
  "libs-store": { id: "libs-store", title: "store", Component: Libs_store },
  "libs-system": { id: "libs-system", title: "system", Component: Libs_system },
  "libs-tray": { id: "libs-tray", title: "tray", Component: Libs_tray },
  "libs-util": { id: "libs-util", title: "util", Component: Libs_util },
  "libs-xdg": { id: "libs-xdg", title: "xdg", Component: Libs_xdg },
  "libs-index": { id: "libs-index", title: "Libraries index", Component: LibsIndex },
};

/** The site map: sidebar groups and their page contents, in order. */
export const TOPICS: { group: string; topics: { slug: string; section: string; blurb: string }[] }[] = [
  {
    group: "Get started",
    topics: [
      { slug: "getting-started", section: "getting-started", blurb: "Install, scaffold, run." },
    ],
  },
  {
    group: "Basics",
    topics: [
      { slug: "group", section: "group", blurb: "The container: flow, size, spacing." },
      { slug: "margin-padding", section: "margin-padding", blurb: "One shorthand family." },
      { slug: "alignment", section: "alignment", blurb: "justify, items, place." },
      { slug: "anchors", section: "anchors", blurb: "absolute and fixed positioning." },
      { slug: "text", section: "text", blurb: "Runs: size, weight, colour." },
      { slug: "text-layout", section: "text-layout", blurb: "Wrapping, line height, alignment." },
      { slug: "fonts", section: "fonts", blurb: "Loading faces, switching, features." },
      { slug: "fill-stroke-radius", section: "fill-stroke-radius", blurb: "Paint on the shape." },
      { slug: "shadows", section: "shadows", blurb: "One shadow grammar." },
      { slug: "scroll", section: "scroll", blurb: "Clipped, scrolling regions." },
      { slug: "signals", section: "signals", blurb: "State as a Copy handle." },
      { slug: "control-flow", section: "control-flow", blurb: "if, for, match." },
      { slug: "keyed-for", section: "keyed-for", blurb: "Lists that keep state." },
      { slug: "components", section: "components", blurb: "Defining your own components." },
      { slug: "visible", section: "visible", blurb: "Hide without reflow." },
      { slug: "press-feedback", section: "press-feedback", blurb: "Hover and press states." },
      { slug: "hit-test", section: "hit-test", blurb: "Pointer events and bubbling." },
    ],
  },
  {
    group: "Advanced",
    topics: [
      { slug: "overlay", section: "overlay", blurb: "z-order without reflow." },
      { slug: "effects", section: "effects", blurb: "Filters and backdrop effects." },
      { slug: "vector-graphic", section: "vector-graphic", blurb: "Paths as first-class elements." },
      { slug: "dynamic-prop", section: "dynamic-prop", blurb: "Props from signals." },
      { slug: "element-ref", section: "element-ref", blurb: "Reading what layout did." },
      { slug: "context", section: "context", blurb: "Shared values down the tree." },
      { slug: "drag-reorder", section: "drag-reorder", blurb: "Drags and reordering." },
      { slug: "focus", section: "focus", blurb: "Keyboard input and focus order." },
      { slug: "performance", section: "performance", blurb: "Invalidation, frame budget, costs." },
      { slug: "transitions", section: "transitions", blurb: "Changes that animate." },
      { slug: "springs", section: "springs", blurb: "Spring physics." },
      { slug: "playback", section: "playback", blurb: "Timelines and scrubbing." },
      { slug: "transform", section: "transform", blurb: "Paint-only movement." },
      { slug: "frame-clock", section: "frame-clock", blurb: "Frame-rate-independent time." },
      { slug: "headless-engine", section: "headless-engine", blurb: "The engine without a window." },
      { slug: "hot-reload", section: "hot-reload", blurb: "Save, see it." },
      { slug: "app-extension", section: "app-extension", blurb: "Per-frame work outside the view." },
      { slug: "light-environment", section: "light-environment", blurb: "The glass pipeline's input." },
    ],
  },
  {
    group: "Reference",
    topics: [
      { slug: "gotchas", section: "gotchas", blurb: "Every silent failure mode, by symptom." },
      { slug: "prop-reference", section: "prop-reference", blurb: "The whole prop vocabulary." },
      { slug: "testing", section: "testing", blurb: "Headless layout and pixel tests." },
      { slug: "app-env", section: "app-env", blurb: "Config, shell flags, env vars." },
    ],
  },
  {
    group: "Toolkits",
    topics: [
      { slug: "toolkits", section: "toolkits", blurb: "The family and its one rule." },
      { slug: "query-store", section: "query-store", blurb: "Async data and persistence." },
      { slug: "router", section: "router", blurb: "Routes as Rust enums." },
      { slug: "intl", section: "intl", blurb: "Time & locale." },
      { slug: "system-toolkits", section: "system-toolkits", blurb: "DBus daemons as hooks." },
    ],
  },
  {
    group: "Libraries",
    topics: [
      { slug: "libs-index", section: "libs-index", blurb: "The toolkit family." },
      { slug: "libs-auth", section: "libs-auth", blurb: "auth toolkit." },
      { slug: "libs-bluetooth", section: "libs-bluetooth", blurb: "bluetooth toolkit." },
      { slug: "libs-color", section: "libs-color", blurb: "color toolkit." },
      { slug: "libs-common", section: "libs-common", blurb: "common toolkit." },
      { slug: "libs-dbus", section: "libs-dbus", blurb: "dbus toolkit." },
      { slug: "libs-desktop", section: "libs-desktop", blurb: "desktop toolkit." },
      { slug: "libs-display", section: "libs-display", blurb: "display toolkit." },
      { slug: "libs-intl", section: "libs-intl", blurb: "intl toolkit." },
      { slug: "libs-io", section: "libs-io", blurb: "io toolkit." },
      { slug: "libs-media", section: "libs-media", blurb: "media toolkit." },
      { slug: "libs-monitor", section: "libs-monitor", blurb: "monitor toolkit." },
      { slug: "libs-net", section: "libs-net", blurb: "net toolkit." },
      { slug: "libs-network", section: "libs-network", blurb: "network toolkit." },
      { slug: "libs-notifications", section: "libs-notifications", blurb: "notifications toolkit." },
      { slug: "libs-polkit", section: "libs-polkit", blurb: "polkit toolkit." },
      { slug: "libs-power", section: "libs-power", blurb: "power toolkit." },
      { slug: "libs-query", section: "libs-query", blurb: "query toolkit." },
      { slug: "libs-router", section: "libs-router", blurb: "router toolkit." },
      { slug: "libs-sound", section: "libs-sound", blurb: "sound toolkit." },
      { slug: "libs-store", section: "libs-store", blurb: "store toolkit." },
      { slug: "libs-system", section: "libs-system", blurb: "system toolkit." },
      { slug: "libs-tray", section: "libs-tray", blurb: "tray toolkit." },
      { slug: "libs-util", section: "libs-util", blurb: "util toolkit." },
      { slug: "libs-xdg", section: "libs-xdg", blurb: "xdg toolkit." },
    ],
  },
];
