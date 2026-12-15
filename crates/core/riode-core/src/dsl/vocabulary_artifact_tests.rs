// Responsibility: Probes for the vocabulary artifact — its shape, its determinism, and that the server reads what it writes.

use super::*;

/// One argument every field of which is stated, so a row's shape is checked rather than a default.
fn arg(name: &'static str, ty: &'static str, default: Option<&'static str>) -> ComponentArg {
    ComponentArg {
        name,
        ty,
        default,
        children: false,
        expand: false,
        grammar: Some("sizing"),
    }
}

#[test]
fn an_argument_row_states_every_key_in_a_fixed_order() {
    let rendered = render(&[Entry {
        tag: "Spark",
        krate: "my-app",
        manifest: &[arg("spark-gap", "f32", Some("2.0"))],
    }]);
    assert!(
        rendered.contains(
            r#"        { "name": "spark-gap", "type": "f32", "default": "2.0", "required": false, "children": false, "expand": false, "grammar": "sizing" }"#
        ),
        "{rendered}"
    );
}

#[test]
fn an_option_argument_is_not_required() {
    let rendered = render(&[Entry {
        tag: "Spark",
        krate: "my-app",
        manifest: &[arg("label", "Option<String>", None)],
    }]);
    assert!(
        rendered.contains(r#""required": false"#),
        "an `Option<T>` is omissible however the macro reports it: {rendered}"
    );
    let required = render(&[Entry {
        tag: "Spark",
        krate: "my-app",
        manifest: &[arg("label", "String", None)],
    }]);
    assert!(
        required.contains(r#""required": true"#),
        "a bare `String` with no default must be written: {required}"
    );
}

#[test]
fn the_same_input_renders_the_same_bytes() {
    let entry = Entry {
        tag: "Spark",
        krate: "my-app",
        manifest: &[arg("b", "f32", None), arg("a", "f32", None)],
    };
    assert_eq!(
        render(&[entry]),
        render(&[entry]),
        "two tools read one file; equal input must be identical bytes"
    );
    assert!(
        render(&[entry]).find("\"b\"").unwrap() < render(&[entry]).find("\"a\"").unwrap(),
        "rows are in declaration order, not sorted: the manifest's order is the component's"
    );
}

#[test]
fn a_manifest_text_that_looks_like_json_stays_one_string() {
    let rendered = render(&[Entry {
        tag: "Quote",
        krate: "my-app",
        manifest: &[arg("label", "&'static str", Some("\"quoted \\\\ text\""))],
    }]);
    assert!(
        rendered.contains(r#""default": "\"quoted \\\\ text\"""#),
        "a default is source text and may hold anything: {rendered}"
    );
}

#[test]
fn writing_creates_the_directory_and_replaces_what_was_there() {
    let root =
        std::env::temp_dir().join(format!("riode-vocabulary-artifact-{}", std::process::id()));
    let path = root.join("nested").join("vocabulary.json");
    let one = [Entry {
        tag: "Spark",
        krate: "my-app",
        manifest: &[arg("gap", "f32", None)],
    }];
    write_to(&path, &one).expect("a nested directory is created");
    assert!(fs::read_to_string(&path)
        .expect("written")
        .contains("Spark"));

    let two = [Entry {
        tag: "Ember",
        krate: "my-app",
        manifest: &[],
    }];
    write_to(&path, &two).expect("the file is replaced");
    let text = fs::read_to_string(&path).expect("readable");
    assert!(
        !text.contains("Spark"),
        "an artifact is replaced whole: a tag the app deleted must stop completing"
    );
    let _ = fs::remove_dir_all(root);
}
