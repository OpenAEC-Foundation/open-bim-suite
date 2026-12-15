//! Coordination model stream decoding and triangulation, independent of the GUI.
pub mod mesh;
pub mod stream;

/// Decode directly from the input. Only buffer refills use dynamic dispatch.
pub fn decode(input: &mut dyn std::io::Read) -> Result<stream::Data, String> {
    stream::Reader::new(input).run()
}
