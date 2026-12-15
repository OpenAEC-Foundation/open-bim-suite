//! Coordination model stream decoding and triangulation, independent of the GUI.
pub mod deflate;
pub mod mesh;
pub mod overview;
pub mod properties;
pub mod stream;

/// Decode directly from the input. Only buffer refills use dynamic dispatch.
pub fn decode(input: &mut dyn std::io::Read) -> Result<stream::Data, String> {
    decode_with_preview(input, None)
}

/// Keep the recursive decoder in the optimized reader crate even when
/// the caller is a development build with a live preview callback.
pub fn decode_with_preview(input: &mut dyn std::io::Read, preview: Option<stream::Preview>) -> Result<stream::Data, String> {
    let mut reader = stream::Reader::new(input);
    reader.on_elements = preview;
    reader.run()
}
