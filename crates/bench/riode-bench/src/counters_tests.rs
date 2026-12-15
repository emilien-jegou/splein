// Responsibility: Pins the attribute block the kernel reads, the advice each refusal produces, and
// the two sentences a run stores — so a missing counter reads as a measurement rather than as a win.

use super::*;

/// The block's size *is* the contract: `perf_event_open` reads exactly the `size` a caller declares,
/// and a struct that disagrees with its own `size` field is how this instrument silently returns
/// garbage. `PERF_ATTR_SIZE_VER0` is 64 bytes, which is the revision that ends at `config1` — every
/// field this module sets.
#[test]
fn the_attribute_block_is_the_revision_it_claims() {
    assert_eq!(
        size_of::<PerfEventAttr>(),
        64,
        "PERF_ATTR_SIZE_VER0 ends at config1; a wider struct needs a later size and a later kernel"
    );
    assert_eq!(size_of::<PerfEventAttr>() as u32, 64);
    // The fields the kernel reads first, in the order it reads them, so a reordering is not silent.
    let attr = PerfEventAttr {
        kind: PERF_TYPE_HARDWARE,
        size: size_of::<PerfEventAttr>() as u32,
        config: HW_INSTRUCTIONS,
        sample_period: 0,
        sample_type: 0,
        read_format: 0,
        flags: FLAGS,
        wakeup_events: 0,
        bp_type: 0,
        config1: 0,
    };
    assert_eq!(attr.kind, 0, "PERF_TYPE_HARDWARE");
    assert_eq!(attr.config, 1, "PERF_COUNT_HW_INSTRUCTIONS");
    assert_eq!(attr.read_format, 0, "a plain count is one u64");
}

/// The flag word states three things and nothing else: start disabled, count user space only.
///
/// Excluding the kernel is not a preference. `perf_event_paranoid` above 1 refuses a counter that
/// includes kernel time, so a group opened without these bits fails outright on the default desktop
/// setting — which is the one knob this whole module tells the reader to loosen.
#[test]
fn the_flag_word_excludes_the_kernel_and_starts_disabled() {
    assert_eq!(FLAGS & FLAG_DISABLED, 1, "bit 0 is `disabled`");
    assert_eq!(FLAGS & FLAG_EXCLUDE_KERNEL, 1 << 5, "bit 5 is `exclude_kernel`");
    assert_eq!(FLAGS & FLAG_EXCLUDE_HV, 1 << 6, "bit 6 is `exclude_hv`");
    assert_eq!(FLAGS, 1 | 32 | 64, "no other bit is set: {FLAGS:#b}");
}

/// A locked-down kernel gets one instruction, and it is the sysctl the reader can type — with the
/// level it actually found, so the sentence is a measurement too.
#[test]
fn a_refusal_names_the_sysctl_and_the_level_found() {
    let reason = refusal(libc::EACCES, Some(3));
    assert!(
        reason.contains("kernel.perf_event_paranoid is 3"),
        "the reason must state the level it found: {reason}"
    );
    assert!(
        reason.contains("kernel.perf_event_paranoid=2"),
        "and the value that would work: {reason}"
    );
    assert!(
        reason.contains("in-process"),
        "and why no ptrace setting will help: {reason}"
    );
}

/// A machine with no vPMU is a different repair — nothing the reader can set — so it gets a
/// different sentence rather than the sysctl advice.
#[test]
fn a_kernel_without_a_counter_says_so_instead_of_blaming_the_sysctl() {
    for errno in [libc::ENOENT, libc::EOPNOTSUPP, libc::ENODEV] {
        let reason = refusal(errno, Some(2));
        assert!(
            reason.contains("no hardware counter"),
            "errno {errno} must read as an absent counter: {reason}"
        );
        assert!(
            !reason.contains("sysctl"),
            "and must not send the reader to a knob that cannot help: {reason}"
        );
    }
    assert!(refusal(libc::ENOSYS, None).contains("not implemented"));
    assert!(refusal(1234, None).contains("errno 1234"));
}

/// The two sentences a run stores. `pmu_status` is the host's answer, recorded once; a number without
/// the word `unavailable` in front of it is the only thing a report is allowed to trust.
#[test]
fn the_two_status_lines_are_prefixed_so_neither_can_be_mistaken_for_data() {
    assert!(PmuAvailability::Readable
        .status()
        .starts_with("available: hardware counters (instructions,branches,cycles,cache-misses"));
    assert!(PmuAvailability::Denied("because".to_owned())
        .status()
        .starts_with("unavailable: because"));

    let mut counters = BTreeMap::new();
    counters.insert("instructions".to_owned(), 1_200_345_678u64);
    counters.insert("branches".to_owned(), 234_567_890u64);
    let measured = PmuReading { counters };
    let status = measured.status(600);
    assert!(status.starts_with("available: 2 of 4 counters"), "{status}");
    assert!(status.contains("over 600 frames"), "{status}");

    let empty = PmuReading {
        counters: BTreeMap::new(),
    };
    assert!(
        empty.status(600).starts_with("unavailable: "),
        "a window that counted nothing never reads as zero: {}",
        empty.status(600)
    );
}

/// The keys are the recorder's contract: `record_pmu_counters` looks each event up by the name a
/// `perf stat` report would use, so a rename here is a counter that silently stops being recorded.
#[test]
fn the_event_names_are_the_keys_the_recorder_reads() {
    for expected in ["instructions", "branches", "cycles", "cache-misses"] {
        assert!(
            WANTED_EVENTS.contains(&expected),
            "`{expected}` is looked up by name in record_pmu_counters: {WANTED_EVENTS:?}"
        );
    }
    assert_eq!(WANTED_EVENTS.len(), 4);
}
