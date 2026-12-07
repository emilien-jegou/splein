// Responsibility: The pw-dump/wpctl backend — pure parsing over tool output.

use crate::types::{NodeKind, SoundNode, VolumeProps};
use serde_json::Value as Json;

/// Why a tick of the sound backend produced no graph.
///
/// The three outcomes are distinct in the type because they mean different
/// things to a view: a daemon that is not there, a daemon that answered with
/// something this crate cannot read, and a graph that is simply empty. Only the
/// last one is `Ok`.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum DumpError {
    /// `pw-dump` did not run, or exited non-zero.
    #[error("pw-dump unavailable: {0}")]
    Unavailable(String),
    /// `pw-dump` ran and produced something that is not the graph JSON.
    #[error("pw-dump output is not the graph json: {0}")]
    Json(String),
}

/// A JSON number as the `f32` a publication property holds.
///
/// PipeWire's properties are `f64` in JSON and `f32` in the model; the narrowing is the
/// model's own precision, stated once.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the publication model is `f32` and this is the one door into it"
)]
fn widened(value: f64) -> f32 {
    value as f32
}

/// Parses a `pw-dump` JSON document into audio nodes (anything with a
/// media.class; the shell filters).
///
/// `Ok(vec![])` is a real answer — an idle PipeWire graph is a graph — so a head
/// fed that answer stays available. Broken entries inside a valid document are
/// still skipped: one malformed node is not a malformed dump.
pub fn parse_dump(dump: &str) -> Result<Vec<SoundNode>, DumpError> {
    let objects = serde_json::from_str::<Vec<Json>>(dump)
        .map_err(|error| DumpError::Json(error.to_string()))?;
    Ok(objects
        .iter()
        .filter(|object| object["type"] == "PipeWire:Interface:Node")
        .filter_map(parse_node)
        .collect())
}

fn parse_node(object: &Json) -> Option<SoundNode> {
    let info = &object["info"];
    let props = &info["props"];
    let id = u32::try_from(object["id"].as_u64()?).ok()?;
    let serial = u32::try_from(props["object.serial"].as_u64()?).ok()?;
    let media_class = props["media.class"].as_str().unwrap_or_default();
    let volume = parse_props_param(&info["params"]["Props"]);
    Some(SoundNode {
        id,
        serial,
        name: props["node.name"].as_str().unwrap_or_default().to_string(),
        description: props["node.description"]
            .as_str()
            .unwrap_or_default()
            .to_string(),
        kind: NodeKind::from_media_class(media_class),
        volume,
    })
}

/// The `Props` param is an array of SPA-JSON objects; the first carries the
/// live volume state.
fn parse_props_param(param: &Json) -> VolumeProps {
    let Some(props) = param.as_array().and_then(|array| array.first()) else {
        return VolumeProps::default();
    };
    VolumeProps {
        channels: string_list(&props["channelMap"]),
        volumes: float_list(&props["channelVolumes"]),
        mute: props["mute"].as_bool().unwrap_or(false),
        volume_step: props["channelVolumes.step"]
            .as_f64()
            .map(widened)
            .unwrap_or(-1.0),
    }
}

fn string_list(value: &Json) -> Vec<String> {
    value
        .as_array()
        .map(|array| {
            array
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn float_list(value: &Json) -> Vec<f32> {
    value
        .as_array()
        .map(|array| array.iter().filter_map(Json::as_f64).map(widened).collect())
        .unwrap_or_default()
}

/// The default sink and source node ids, from `wpctl status`: the `*`
/// marker in the Sinks/Sources sections. WirePlumber keeps the real defaults
/// in metadata invisible to other clients, so this is the honest source.
pub fn parse_wpctl_defaults(status: &str) -> (Option<String>, Option<String>) {
    (default_in_section(status, "Sinks:"), default_in_section(status, "Sources:"))
}

fn default_in_section(status: &str, header: &str) -> Option<String> {
    let lines: Vec<&str> = status.lines().collect();
    let start = lines.iter().position(|line| line.contains(header))?;
    for entry in &lines[start + 1..] {
        // rows carry tree-drawing prefixes ("│  *   54. ..."): strip the
        // glyphs, then check the default marker — ONLY in the prefix region
        // (a description containing "* " is not a default marker)
        let mut row = entry.trim_start_matches(['│', '├', '└', ' ', '-']);
        let is_default = row.starts_with('*');
        if is_default {
            row = row.trim_start_matches(['*', ' ']);
        }
        let trimmed = row.trim_start();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with(|c: char| c.is_ascii_digit()) {
            if is_default {
                // "54. Description  [vol: 0.30]" — the id is what
                // verbs and pw-dump rows key on.
                return Some(node_id_of(trimmed));
            }
            continue;
        }
        break; // the next section header
    }
    None
}

/// Extracts the numeric id from a wpctl listing row ("54. Description").
fn node_id_of(entry: &str) -> String {
    entry
        .split_once(". ")
        .map(|(id, _)| id.trim().to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DUMP: &str = r#"[
      {"id":0,"type":"PipeWire:Interface:Core","info":{"props":{"object.serial":0}}},
      {"id":54,"type":"PipeWire:Interface:Node","info":{
        "props":{"object.serial":56,"node.name":"out","node.description":"Speakers","media.class":"Audio/Sink"},
        "params":{"Props":[{"volume":1.0,"mute":false,"channelVolumes":[0.5,0.7],"channelMap":["FL","FR"],"channelVolumes.step":0.01}]}}},
      {"id":55,"type":"PipeWire:Interface:Node","info":{
        "props":{"object.serial":57,"node.name":"in","node.description":"Mic","media.class":"Audio/Source"},
        "params":{"Props":[{"volume":1.0,"mute":true,"channelVolumes":[1.0],"channelMap":["MONO"]}]}}}
    ]"#;

    #[test]
    fn a_dump_parses_into_nodes() {
        let nodes = parse_dump(DUMP).expect("a valid dump");
        assert_eq!(nodes.len(), 2);
        let sink = &nodes[0];
        assert_eq!(sink.id, 54);
        assert_eq!(sink.serial, 56);
        assert_eq!(sink.name, "out");
        assert_eq!(sink.description, "Speakers");
        assert_eq!(sink.kind, NodeKind::AUDIO_SINK);
        assert_eq!(sink.volume.channels, vec!["FL", "FR"]);
        assert_eq!(sink.volume.volumes, vec![0.5, 0.7]);
        assert!(!sink.volume.mute);
        assert_eq!(sink.volume.volume_step, 0.01);
        assert!(nodes[1].volume.mute);
    }

    #[test]
    fn a_valid_but_empty_graph_is_available_and_empty() {
        // The distinction the type exists for: an idle graph is an answer.
        assert_eq!(parse_dump("[]"), Ok(Vec::new()));
    }

    #[test]
    fn a_broken_dump_is_a_json_error_not_an_empty_graph() {
        assert!(matches!(
            parse_dump("not json"),
            Err(DumpError::Json(_))
        ));
    }

    #[test]
    fn missing_params_degrade_quietly() {
        let nodes = parse_dump(
            r#"[{"id":1,"type":"PipeWire:Interface:Node","info":{"props":{"object.serial":9,"media.class":"Audio/Sink"}}}]"#,
        )
        .expect("a valid dump");
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].volume, VolumeProps::default());
    }

    #[test]
    fn wpctl_defaults_read_the_star_marker() {
        let status = "\
Audio\n\
 ├─ Devices:\n\
 ├─ Sinks:\n\
 │  *   54. Built-in Audio Analog Stereo        [vol: 0.30]\n\
 │      99. Other Sink                          [vol: 1.00]\n\
 ├─ Sources:\n\
 │  *   55. Built-in Audio Analog Stereo        [vol: 1.00]\n";
        let (sink, source) = parse_wpctl_defaults(status);
        assert_eq!(sink.as_deref(), Some("54"));
        assert_eq!(source.as_deref(), Some("55"));
    }

    #[test]
    fn wpctl_defaults_missing_sections_read_none() {
        let (sink, source) = parse_wpctl_defaults("no audio here");
        assert_eq!(sink, None);
        assert_eq!(source, None);
    }

    #[test]
    fn a_star_in_a_description_is_not_a_default_marker() {
        let status = "Sinks:\n 99. Music * rated       [vol: 1.00]\n";
        let (sink, _) = parse_wpctl_defaults(status);
        assert_eq!(sink, None);
    }

    #[test]
    fn the_default_marker_is_read_only_in_the_prefix() {
        let status = "Sinks:\n *   54. Speakers * rated  [vol: 0.30]\n";
        let (sink, _) = parse_wpctl_defaults(status);
        assert_eq!(sink.as_deref(), Some("54"));
    }
}
