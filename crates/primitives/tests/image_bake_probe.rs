// Responsibility: Proves the vocabulary publishes a working `image:rasterize` processor — the door a
// bake runner needs, and the one that did not exist while the registration lived inside the JIT path.

//! The gate `roadmap/crate.md` C11 asks for: a task registered through the tag's own door compiles,
//! and the artifact it produces is the resized, premultiplied RGBA8 the loader expects.
//!
//! What this does *not* prove: that `maio`'s journal round-trip writes and re-reads a baked file.
//! That path is `compile_and_commit`'s and needs a workspace to own; it is recorded in the roadmap
//! rather than asserted here, because a probe that fakes the journal would be asserting its own fake.

use maio_compiler::{ProcessorRegistry, TaskProcessor};
use maio_core::{AssetSource, AssetTask};
use riode_primitives::image::{register_processors, ImageTask, IMAGE_KIND};

/// A 4×2 red PNG, built here so the probe owns its bytes and needs no fixture on disk.
fn source_png(width: u32, height: u32) -> Vec<u8> {
    let mut buffer = image::RgbaImage::new(width, height);
    for pixel in buffer.pixels_mut() {
        *pixel = image::Rgba([255, 0, 0, 255]);
    }
    let mut out = std::io::Cursor::new(Vec::new());
    buffer
        .write_to(&mut out, image::ImageFormat::Png)
        .expect("an in-memory PNG encodes");
    out.into_inner()
}

#[test]
fn the_registration_door_publishes_a_working_processor() {
    let mut registry = ProcessorRegistry::new();
    register_processors(&mut registry);

    let processor = registry
        .get(IMAGE_KIND)
        .expect("the tag registers `image:rasterize`");
    let task = AssetTask::new(
        AssetSource::Inline(Vec::new()),
        &ImageTask {
            width: 2,
            height: 1,
        },
        None,
    )
    .expect("the spec is postcard-encodable");
    let artifact = processor
        .process(&task, &source_png(4, 2))
        .expect("a 4x2 PNG resizes to 2x1");

    assert_eq!(
        (artifact.width, artifact.height),
        (2, 1),
        "the artifact is the size the task asked for, not the source's"
    );
    assert_eq!(
        artifact.payload.len(),
        2 * 1 * 4,
        "premultiplied RGBA8: four bytes a pixel, and one pixel a column"
    );
    // Opaque red is unchanged by premultiplication, which is what makes it the fixture: a partial
    // alpha would prove nothing about the byte order if the numbers happened to match either way.
    assert_eq!(&artifact.payload[..4], &[255, 0, 0, 255]);
}
