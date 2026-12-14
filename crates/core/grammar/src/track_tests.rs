// Responsibility: The track grammar's table — one case per accepted form, and a refusal per shape it
// must not accept.

use super::*;

fn tracks(input: &str) -> Vec<Track> {
    parse(input).expect("parses")
}

fn refused(input: &str) -> String {
    parse(input).expect_err("refused").message().to_owned()
}

fn fill(weight: u16) -> Track {
    Track::Fill { weight }
}

/// A quoted number is a **length**, not a count. The count is the unquoted literal, which never
/// reaches this parser (`TrackList`'s `From<u32>` is where an integer attribute lands), so one number
/// has one meaning wherever it appears.
#[test]
fn a_bare_number_in_a_string_is_a_length() {
    assert_eq!(tracks("3pt"), vec![Track::Fixed(3.0)]);
    assert_eq!(tracks("200pt"), vec![Track::Fixed(200.0)]);
}

#[test]
fn a_list_is_pipe_separated_and_a_bare_number_in_it_is_points() {
    assert_eq!(
        tracks("200pt | fill | 120pt"),
        vec![Track::Fixed(200.0), fill(1), Track::Fixed(120.0)]
    );
    // a bare number is the same length, and `pt` is the only suffix a track takes
    assert_eq!(tracks("200pt"), vec![Track::Fixed(200.0)]);
    assert_eq!(tracks("200pt"), vec![Track::Fixed(200.0)]);
}

/// A track is laid out, so a device unit is refused — the same sentence every layout grammar gives —
/// and `pt` is how a stated track says so.
#[test]
fn a_device_unit_is_refused() {
    let error = parse_one("200px").expect_err("a track is laid out");
    assert!(error.message().contains("device unit"), "{error}");
    assert_eq!(parse_one("200pt").expect("a stated track"), Track::Fixed(200.0));
}

#[test]
fn percentages_and_viewport_units_are_ratios() {
    assert_eq!(
        tracks("50% | 20vw | 30vh | 80vmin | 50vmax"),
        vec![
            Track::Percent(0.5),
            Track::Vw(0.2),
            Track::Vh(0.3),
            Track::Vmin(0.8),
            Track::Vmax(0.5),
        ]
    );
}

#[test]
fn the_two_keywords_and_a_weight() {
    assert_eq!(
        tracks("fit | fill | fill(2)"),
        vec![Track::Fit, fill(1), fill(2)]
    );
}

/// One measurement, three readings: the narrowest the content can be, the size it settles at, and
/// all of it unwrapped. `fit` alone is the middle, so nothing that already parses changed meaning.
#[test]
fn fit_names_which_end_of_the_measurement_it_reads() {
    assert_eq!(
        tracks("fit(min) | fit | fit(max)"),
        vec![Track::FitMin, Track::Fit, Track::FitMax]
    );
    // The same three words are one track, so an implicit track reads them too.
    assert_eq!(parse_one("fit(min)").expect("a minimum parses"), Track::FitMin);
    assert_eq!(parse_one("fit(max)").expect("a maximum parses"), Track::FitMax);
    // A word that is neither end is refused, and the refusal names both.
    let error = refused("fit(middle)");
    assert!(error.contains("`fit(min)`"), "{error}");
    assert!(error.contains("`fit(max)`"), "{error}");
}

#[test]
fn an_auto_repeat_needs_a_track_that_states_a_minimum() {
    assert!(refused("repeat(auto, fill)").contains("needs a track that states a minimum"));
    assert!(refused("repeat(auto, fit)").contains("needs a track that states a minimum"));
    assert!(refused("repeat(auto, clamp(fit, fill, 320pt))")
        .contains("needs a track that states a minimum"));
    // A stated floor and a share of the space both answer.
    assert!(parse("repeat(auto, 180pt)").is_ok());
    assert!(parse("repeat(auto, 25%)").is_ok());
    // A viewport unit is not a floor the content box can be divided by.
    assert!(refused("repeat(auto, 20vw)").contains("needs a track that states a minimum"));
}

#[test]
fn the_retired_css_repeat_modes_name_their_replacement() {
    let error = refused("repeat(auto-fit, 180)");
    assert!(
        error.contains("`auto-fit` is no longer a repeat mode"),
        "{error}"
    );
    assert!(
        error.contains("repeat(auto, clamp(<min>, fill, <max>))"),
        "{error}"
    );
    assert!(refused("repeat(auto-fill, 120)").contains("`auto-fill` is no longer a repeat mode"));
}

#[test]
fn fold_is_an_item_size_and_not_a_track() {
    assert!(refused("fold").contains("is an item size, not a track"));
    assert!(refused("fit | fold").contains("is an item size, not a track"));
}

#[test]
fn a_clamp_is_a_floor_a_weight_and_a_ceiling() {
    assert_eq!(
        tracks("clamp(180pt, fill, 320pt)"),
        vec![Track::Clamp {
            min: Floor::Px(180.0),
            weight: 1,
            max: 320.0
        }]
    );
    assert_eq!(
        tracks("clamp(fit, fill, 400pt)"),
        vec![Track::Clamp {
            min: Floor::Fit,
            weight: 1,
            max: 400.0
        }]
    );
    assert_eq!(
        tracks("clamp(100pt, fill(2), 300pt)"),
        vec![Track::Clamp {
            min: Floor::Px(100.0),
            weight: 2,
            max: 300.0
        }]
    );
}

#[test]
fn a_clamp_does_not_break_the_top_level_separator() {
    assert_eq!(
        tracks("clamp(180pt, fill, 320pt) | 80pt"),
        vec![
            Track::Clamp {
                min: Floor::Px(180.0),
                weight: 1,
                max: 320.0
            },
            Track::Fixed(80.0),
        ]
    );
}

#[test]
fn a_repeat_repeats_a_whitespace_separated_sequence() {
    assert_eq!(
        tracks("repeat(2, fill(2) fill)"),
        vec![Track::Repeat {
            count: Repeat::Exactly(2),
            tracks: vec![fill(2), fill(1)],
        }]
    );
}

#[test]
fn a_repeat_can_sit_between_explicit_tracks() {
    assert_eq!(
        tracks("fit | repeat(2, fill(2) fill) | fit"),
        vec![
            Track::Fit,
            Track::Repeat {
                count: Repeat::Exactly(2),
                tracks: vec![fill(2), fill(1)],
            },
            Track::Fit,
        ]
    );
}

#[test]
fn auto_repeats_one_responsive_track() {
    assert_eq!(
        tracks("repeat(auto, clamp(180pt, fill, 320pt))"),
        vec![Track::Repeat {
            count: Repeat::Auto,
            tracks: vec![Track::Clamp {
                min: Floor::Px(180.0),
                weight: 1,
                max: 320.0
            }],
        }]
    );
}

#[test]
fn empty_input_is_refused_with_the_vocabulary() {
    assert!(refused("").contains("expected a track list"));
}

#[test]
fn a_zero_where_a_weight_belongs_is_refused() {
    assert!(refused("fill(0)").contains("not an allocation weight"));
    assert!(refused("fill(2.5)").contains("not an allocation weight"));
    assert!(refused("repeat(0, fill)").contains("not a repeat count"));
}

#[test]
fn a_clamp_whose_floor_is_above_its_ceiling_is_refused() {
    assert!(refused("clamp(400pt, fill, 100pt)").contains("above its maximum"));
    assert!(refused("clamp(180pt, fit, 320pt)").contains("not an allocation"));
    assert!(refused("clamp(180pt, fill)").contains("takes a minimum"));
}

#[test]
fn auto_cannot_repeat_a_sequence() {
    assert!(refused("repeat(auto, fill fill)").contains("repeats one track"));
}

#[test]
fn a_repeat_may_not_nest() {
    assert!(refused("repeat(2, repeat(2, fill))").contains("may not contain another"));
}

#[test]
fn an_empty_track_or_a_stray_separator_is_refused() {
    assert!(refused("200pt | | 80pt").contains("empty track"));
    assert!(refused("200pt |").contains("empty track"));
}

#[test]
fn a_negative_length_is_refused() {
    assert!(refused("-5pt").contains("is negative"));
}

#[test]
fn a_bare_word_is_not_a_length() {
    assert!(refused("wide").contains("is not a length"));
    assert!(refused("200pt | wide").contains("is not a length"));
    // A bare *number* is refused as a number that states no unit, not as a word that is not a length:
    // the two refusals say different things because they ask the author for different things.
    assert!(refused("200").contains("states no unit"));
}

/// The implicit track (`auto-rows=`/`auto-cols=`) is one of the same tokens, so every form the list
/// grammar accepts reads here unchanged — and the two shapes that state a *structure* are refused.
#[test]
fn an_implicit_track_is_one_token_of_the_same_vocabulary() {
    assert_eq!(parse_one("160pt").expect("a stated length parses"), Track::Fixed(160.0));
    assert_eq!(parse_one("fit").expect("fit parses"), Track::Fit);
    assert_eq!(parse_one("fill(2)").expect("a weight parses"), fill(2));
    assert_eq!(parse_one("50%").expect("a ratio parses"), Track::Percent(0.5));
    assert_eq!(
        parse_one("clamp(100pt, fill, 240pt)").expect("a clamp parses"),
        Track::Clamp {
            min: Floor::Px(100.0),
            weight: 1,
            max: 240.0,
        }
    );
}

#[test]
fn an_implicit_track_refuses_a_structure() {
    let list = parse_one("160 | 80").expect_err("a list is refused");
    assert!(list.message().contains("is one track"), "{}", list.message());
    let repeat = parse_one("repeat(2, 160)").expect_err("a repeat is refused");
    assert!(repeat.message().contains("is one track"), "{}", repeat.message());
    assert!(parse_one("   ").expect_err("empty is refused").message().contains("one track"));
}

/// A bound of two lengths, which is the one thing `min`/`max` may state.
#[test]
fn a_bound_states_the_smaller_or_larger_of_two_lengths() {
    assert_eq!(
        tracks("min(25%, 280pt)"),
        vec![Track::Min(
            Box::new(Track::Percent(0.25)),
            Box::new(Track::Fixed(280.0))
        )]
    );
    assert_eq!(
        tracks("max(200pt, 30%)"),
        vec![Track::Max(
            Box::new(Track::Fixed(200.0)),
            Box::new(Track::Percent(0.3))
        )]
    );
    // A bound is one track, so the list separator is the list's: `|` inside the call is a refusal,
    // not a second operand.
    assert!(refused("max(200pt | 30%)").contains("takes two lengths"));
}

/// The rule that keeps a bound a number: content-read sizes have nothing to compare against a
/// length, and a floor/ceiling pair is what `clamp` already states.
#[test]
fn a_bound_refuses_a_size_that_reads_the_content() {
    for value in ["min(fill, 200pt)", "max(200pt, fit)", "min(clamp(180pt, fill, 320pt), 200pt)", "min(200pt, repeat(2, 80pt))"] {
        let message = refused(value);
        assert!(
            message.contains("bound one length by another"),
            "`{value}`: {message}"
        );
    }
    assert!(refused("min(200pt)").contains("takes two lengths"));
    assert!(refused("max(200pt, 80pt, 40pt)").contains("takes two lengths"));
}

/// A bound is a length for the purpose of a derived count, so `repeat(auto, …)` accepts one.
#[test]
fn a_bound_can_state_the_floor_of_a_derived_count() {
    assert!(parse("repeat(auto, min(180pt, 25%))").is_ok());
    assert!(parse("repeat(auto, max(180pt, 25vw))").is_err());
}

/// Every declared keyword is a track the parser reads, so a completion can offer the table itself.
#[test]
fn every_declared_keyword_parses() {
    for word in super::KEYWORDS {
        assert!(super::parse(word).is_ok(), "`cols=\"{word}\"` is refused");
        assert!(
            super::parse_one(word).is_ok(),
            "`auto-rows=\"{word}\"` is refused"
        );
    }
}
