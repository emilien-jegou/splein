// The benchmark page's input. Placeholder numbers on purpose: the layout and
// the chart grammar are what this page is for, the harness that produces the
// real ones is not wired up yet. Shape kept from ix.dev/blaze/bench — a run is
// one machine, and it records each project's edits one by one.

export interface Measured {
  /** What the edit did, in the harness's own words. */
  label: string;
  /** Milliseconds, same machine, same commit. */
  riode: number;
  cargo: number;
}

export interface BenchProject {
  name: string;
  version: string;
  edits: Measured[];
}

export const PLATFORMS = ["macOS arm64", "Linux aarch64", "Linux x86-64"] as const;
export const BACKENDS = ["Cranelift", "LLVM"] as const;

export const RUN = {
  platform: PLATFORMS[0],
  backend: BACKENDS[0],
  machine: "MacBook Pro (Mac17,6), macOS 27.0.1, with other work running (Apple M5 Max, 18 cores)",
  revision: "dummy1a2b3c",
  at: "2026-12-04 09:12 UTC",
  medianOf: 3,
  projects: [
    {
      name: "ripgrep",
      version: "15.1.0",
      edits: [
        { label: "Edit a function", riode: 126, cargo: 993 },
        { label: "Edit a widely used function", riode: 159, cargo: 1310 },
        { label: "Change a signature", riode: 175, cargo: 828 },
        { label: "Edit a generic function", riode: 100, cargo: 1930 },
        { label: "Add a function", riode: 248, cargo: 1810 },
        { label: "Add a struct field", riode: 191, cargo: 1880 },
        { label: "Nothing changed", riode: 54, cargo: 67 },
      ],
    },
    {
      name: "fd",
      version: "10.3.0",
      edits: [
        { label: "Edit a function", riode: 109, cargo: 630 },
        { label: "Edit a widely used function", riode: 102, cargo: 734 },
        { label: "Change a signature", riode: 113, cargo: 681 },
        { label: "Add a function", riode: 126, cargo: 712 },
        { label: "Add a struct field", riode: 127, cargo: 1090 },
        { label: "Nothing changed", riode: 49, cargo: 144 },
      ],
    },
    {
      name: "nushell",
      version: "0.108.0",
      edits: [
        { label: "Edit a function", riode: 454, cargo: 1810 },
        { label: "Edit a widely used function", riode: 850, cargo: 14390 },
        { label: "Change a signature", riode: 716, cargo: 10280 },
        { label: "Edit a generic function", riode: 2120, cargo: 20610 },
        { label: "Add a function", riode: 444, cargo: 2470 },
        { label: "Add a struct field", riode: 2510, cargo: 25840 },
        { label: "Nothing changed", riode: 45, cargo: 407 },
      ],
    },
    {
      name: "hyperfine",
      version: "1.19.0",
      edits: [
        { label: "Edit a function", riode: 47, cargo: 616 },
        { label: "Edit a widely used function", riode: 48, cargo: 660 },
        { label: "Change a signature", riode: 98, cargo: 667 },
        { label: "Add a function", riode: 51, cargo: 620 },
        { label: "Add a struct field", riode: 83, cargo: 748 },
        { label: "Nothing changed", riode: 24, cargo: 67 },
      ],
    },
    {
      name: "just",
      version: "1.43.0",
      edits: [
        { label: "Edit a function", riode: 52, cargo: 1040 },
        { label: "Edit a widely used function", riode: 52, cargo: 1070 },
        { label: "Change a signature", riode: 83, cargo: 1050 },
        { label: "Add a function", riode: 78, cargo: 1160 },
        { label: "Add a struct field", riode: 158, cargo: 2580 },
        { label: "Nothing changed", riode: 23, cargo: 65 },
      ],
    },
    {
      name: "axum",
      version: "0.8.6",
      edits: [
        { label: "Edit a function", riode: 66, cargo: 668 },
        { label: "Edit a widely used function", riode: 57, cargo: 1310 },
        { label: "Add a function", riode: 67, cargo: 668 },
        { label: "Nothing changed", riode: 25, cargo: 117 },
      ],
    },
    {
      name: "helix",
      version: "25.07.1",
      edits: [
        { label: "Edit a function", riode: 90, cargo: 3070 },
        { label: "Edit a widely used function", riode: 105, cargo: 4660 },
        { label: "Change a signature", riode: 270, cargo: 3980 },
        { label: "Add a function", riode: 159, cargo: 3130 },
        { label: "Add a struct field", riode: 427, cargo: 11940 },
        { label: "Nothing changed", riode: 26, cargo: 134 },
      ],
    },
  ] satisfies BenchProject[],
  /** A live edit is measured end to end: keystroke to the next painted frame. */
  live: [
    { label: "Open the window", riode: 210, cargo: 940 },
    { label: "First frame after an edit", riode: 38, cargo: 1420 },
    { label: "Every edit after that", riode: 12, cargo: 1410 },
  ] satisfies Measured[],
};

/** The axis: ten times per step, so 25 ms and 1.3 s both read. */
export const AXIS = { min: 10, max: 30000, ticks: [10, 100, 1000, 10000] };

export function fmt(ms: number): string {
  if (ms < 1000) return `${Math.round(ms)} ms`;
  const s = ms / 1000;
  return `${s >= 10 ? Math.round(s) : s.toFixed(2)} s`;
}

export function speedup(cargo: number, riode: number): string {
  const x = cargo / riode;
  return `${x >= 10 ? Math.round(x) : x.toFixed(1)}× faster`;
}

/** Position on the log axis, as a percentage of the track. */
export function position(ms: number): number {
  const lo = Math.log10(AXIS.min);
  const hi = Math.log10(AXIS.max);
  const t = (Math.log10(Math.max(ms, AXIS.min)) - lo) / (hi - lo);
  return Math.round(Math.min(100, Math.max(1.5, t * 100)) * 100) / 100;
}

/** Geometric mean of a project's edits — its one number. */
export function geometricMean(values: number[]): number {
  const logs = values.map((v) => Math.log(v));
  return Math.exp(logs.reduce((a, b) => a + b, 0) / logs.length);
}
