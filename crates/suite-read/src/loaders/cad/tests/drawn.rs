//! How lines, columns of text and leaders are drawn, in the model and on a sheet.

use super::*;
use acadrust::entities::{AttributeDefinition, BlockAttribute, Leader, LwPolyline, MText, MultiLeader, Solid};
use acadrust::tables::{LineType, LineTypeElement};
use acadrust::types::LineWeight;
use acadrust::{Handle, Vector2};

/// A drawing in millimetres with a line type of dashes of 12 and gaps of 4 on layer "Hidden", whose
/// lines are 0.35 mm wide.
fn dashed() -> CadDocument {
    let mut doc = CadDocument::new();
    doc.header.insertion_units = 4;
    let mut kind = LineType::new("Hidden 12-4");
    (kind.handle, kind.pattern_length) = (doc.allocate_handle(), 16.);
    kind.add_element(LineTypeElement::dash(12.));
    kind.add_element(LineTypeElement::space(4.));
    doc.line_types.add(kind).unwrap();
    let mut layer = acadrust::tables::Layer::new("Hidden");
    (layer.handle, layer.line_type, layer.line_weight) = (doc.allocate_handle(), "Hidden 12-4".into(), LineWeight::W0_35);
    doc.layers.add(layer).unwrap();
    doc
}

fn line(from: [f64; 2], to: [f64; 2], layer: &str) -> acadrust::Line {
    let mut line = acadrust::Line::from_coords(from[0], from[1], 0., to[0], to[1], 0.);
    line.common.layer = layer.into();
    line
}

/// The viewport that is the paper itself, which every layout has before its others: a DWG does not
/// number them, its first one is the paper.
fn paper_itself(doc: &mut CadDocument) {
    let mut paper = viewport([205., 143.5], [420., 297.], [205., 143.5], 297.);
    paper.id = 1;
    doc.add_paper_space_entity(EntityType::Viewport(Box::new(paper))).unwrap();
}

/// What the lines of the drawing say, with how many pieces each is drawn in.
fn pieces(loaded: &Loaded) -> Vec<(serde_json::Value, u32)> {
    loaded.layers.iter().flat_map(|layer| layer.line_elements.iter().map(|(id, _, count)| {
        (serde_json::from_str(&layer.props.iter().find(|(own, _)| own == id).unwrap().1).unwrap(), count / 2)
    })).collect()
}

#[test]
fn a_line_is_drawn_in_the_dashes_of_its_line_type() {
    let mut doc = dashed();
    // of its layer, twice as fine by its own scale, whole by itself, and too short for a gap
    doc.add_entity(EntityType::Line(line([0., 0.], [100., 0.], "Hidden"))).unwrap();
    let mut fine = line([0., 10.], [100., 10.], "Hidden");
    (fine.common.linetype_scale, fine.common.line_weight) = (0.5, LineWeight::W0_70);
    doc.add_entity(EntityType::Line(fine)).unwrap();
    let mut whole = line([0., 20.], [100., 20.], "Hidden");
    whole.common.linetype = "Continuous".into();
    doc.add_entity(EntityType::Line(whole)).unwrap();
    doc.add_entity(EntityType::Line(line([0., 30.], [15., 30.], "Hidden"))).unwrap();
    for loaded in both(&doc) {
        let mut drawn: Vec<(u32, Option<String>, Option<f64>)> = pieces(&loaded).into_iter().map(|(says, count)| (count, says["Line type"].as_str().map(Into::into), says["Line weight (mm)"].as_f64())).collect();
        drawn.sort_by_key(|(count, kind, _)| (*count, kind.is_some()));
        let kind = Some("Hidden 12-4".to_string());
        assert_eq!(drawn, [(1, None, Some(0.35)), (1, kind.clone(), Some(0.35)), (6, kind.clone(), Some(0.35)), (12, kind, Some(0.7))]);
        // it begins and ends with a dash
        let xs: Vec<f32> = loaded.layers[0].positions[..36].chunks_exact(3).map(|p| p[0]).collect();
        assert!((xs[0]).abs() < 1e-6 && (xs[1] - 0.016).abs() < 1e-6 && (xs[2] - 0.02).abs() < 1e-6 && (xs[11] - 0.1).abs() < 1e-6, "{xs:?}");
    }
}

#[test]
fn a_polyline_begins_its_line_type_anew_on_each_side_and_a_block_hands_on_its_own() {
    let mut doc = dashed();
    let mut square = LwPolyline::from_points([[0., 0.], [28., 0.], [28., 28.], [0., 28.]].map(|[x, y]| Vector2::new(x, y)).to_vec());
    (square.is_closed, square.common.layer) = (true, "Hidden".into());
    doc.add_entity(EntityType::LwPolyline(square.clone())).unwrap();
    // each side of 28 is a dash, a gap and a dash
    assert_eq!(pieces(&convert(&doc).unwrap())[0].1, 8);
    // one that runs on round its corners: 112 is seven dashes, three of them cut by a corner
    square.plinegen = true;
    let mut doc = dashed();
    doc.add_entity(EntityType::LwPolyline(square)).unwrap();
    assert_eq!(pieces(&convert(&doc).unwrap())[0].1, 10);
    // a line in a block that takes both from where the block stands
    let mut inner = line([0., 0.], [100., 0.], "0");
    (inner.common.linetype, inner.common.line_weight) = ("ByBlock".into(), LineWeight::ByBlock);
    let mut doc = dashed();
    add_block(&mut doc, "Mark", EntityType::Line(inner));
    let mut placed = Insert::new("Mark", Vector3::ZERO);
    (placed.common.layer, placed.common.line_weight) = ("Hidden".into(), LineWeight::W0_50);
    doc.add_entity(EntityType::Insert(placed)).unwrap();
    doc.add_entity(EntityType::Insert(Insert::new("Mark", Vector3::ZERO))).unwrap();
    let mut drawn: Vec<(u32, Option<f64>)> = pieces(&convert(&doc).unwrap()).into_iter().map(|(says, count)| (count, says["Line weight (mm)"].as_f64())).collect();
    drawn.sort_by_key(|(count, _)| *count);
    assert_eq!(drawn, [(1, None), (6, Some(0.5))]);
}

#[test]
fn a_sheet_has_the_widths_and_the_dashes_of_its_lines_on_paper() {
    let mut doc = dashed();
    doc.add_entity(EntityType::Line(line([0., 0.], [5000., 0.], "Hidden"))).unwrap();
    a3(&mut doc);
    paper_itself(&mut doc);
    // 1:50, the line 100 mm long on paper; and one as long on the paper itself, of no width of its own
    doc.add_paper_space_entity(EntityType::Viewport(Box::new(viewport([200., 150.], [200., 100.], [2500., 0.], 5000.)))).unwrap();
    doc.add_paper_space_entity(EntityType::Line(line([0., 0.], [100., 0.], "0"))).unwrap();
    for loaded in both(&doc) {
        let sheet = &loaded.project.sheets[0];
        assert_eq!((sheet.lines.len(), sheet.line_widths.len()), (7, 7));
        let widths: Vec<Option<f32>> = (0..7).map(|k| sheet.line_width(k)).collect();
        assert_eq!(widths, [vec![Some(0.00035); 6], vec![None]].concat());
        // the dashes are 12 mm on the paper, the first longer by what is left over
        assert!(near(sheet.lines[1][0], [0.175, 0.155]) && near(sheet.lines[1][1], [0.187, 0.155]), "{:?}", sheet.lines[1]);
    }
    // in a drawing that has them as long as in the model they are fifty times as fine
    doc.header.paper_space_linetype_scaling = false;
    let loaded = convert(&doc).unwrap();
    assert_eq!(loaded.project.sheets[0].lines.len(), 1 + 312);
}

#[test]
fn a_viewport_that_is_no_box_shows_the_model_within_its_outline() {
    let mut doc = CadDocument::new();
    doc.header.insertion_units = 4;
    // a line through both arms of an L and one through its lower arm, a filled square over all of
    // it, a text in the corner that is not there and one in the L
    doc.add_entity(EntityType::Line(acadrust::Line::from_coords(-50., 30., 0., 50., -30., 0.))).unwrap();
    doc.add_entity(EntityType::Line(acadrust::Line::from_coords(-200., -25., 0., 200., -25., 0.))).unwrap();
    doc.add_entity(EntityType::Hatch(Box::new(filled(&[(-100., 100.)])))).unwrap();
    for (says, x, y) in [("OUT", 20., 20.), ("IN", -30., 20.)] {
        doc.add_entity(EntityType::Text(acadrust::entities::Text::with_value(says, Vector3::new(x, y, 0.)).with_height(2.5))).unwrap();
    }
    a3(&mut doc);
    paper_itself(&mut doc);
    let mut frame = LwPolyline::from_points([[100., 100.], [200., 100.], [200., 150.], [150., 150.], [150., 200.], [100., 200.]].map(|[x, y]| Vector2::new(x, y)).to_vec());
    frame.is_closed = true;
    let handle = doc.add_paper_space_entity(EntityType::LwPolyline(frame)).unwrap();
    let mut v = viewport([150., 150.], [100., 100.], [0., 0.], 100.);
    (v.clip_boundary_handle, v.status.non_rectangular_clipping) = (handle, true);
    doc.add_paper_space_entity(EntityType::Viewport(Box::new(v))).unwrap();
    for loaded in both(&doc) {
        let sheet = &loaded.project.sheets[0];
        assert_eq!(sheet.viewports[0].outline.as_ref().unwrap().len(), 6);
        // the first line whole (it passes the inner corner on the inside), the second in the lower arm
        assert_eq!(sheet.lines.len(), 6 + 2, "{:?}", sheet.lines);
        assert!(near(sheet.lines[1][0], [0.105, 0.13]) && near(sheet.lines[1][1], [0.205, 0.13]), "{:?}", sheet.lines[1]);
        let says: Vec<&str> = sheet.texts.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(says, ["IN"]);
        // three quarters of the square
        let area: f32 = sheet.fills[0].loops.iter().map(|l| (0..l.len()).map(|k| { let (a, b) = (l[k], l[(k + 1) % l.len()]); a[0] * b[1] - a[1] * b[0] }).sum::<f32>() / 2.).sum::<f32>().abs();
        assert!((area - 0.0075).abs() < 1e-5, "{area}");
    }
}

#[test]
fn a_text_goes_on_in_its_next_column() {
    let laid = |text: &MText| -> Vec<(String, [f64; 2])> { letters::mtext(&CadDocument::new(), text).unwrap().pieces.into_iter().map(|p| (p.text, p.at)).collect() };
    let near = |got: Vec<(String, [f64; 2])>, wanted: &[(&str, f64, f64)]| {
        assert_eq!(got.len(), wanted.len(), "{got:?}");
        for ((text, at), (says, x, y)) in got.iter().zip(wanted) { assert!(text == says && (at[0] - x).abs() < 1e-6 && (at[1] - y).abs() < 1e-6, "{got:?}"); }
    };
    let pitch = 2.5 * 5. / 3.;
    let mut text = MText::with_value("A\\PB\\PC\\PD", Vector3::ZERO);
    (text.height, text.rectangle_width, text.rectangle_height) = (2.5, 110., Some(10.));
    (text.column_data.column_type, text.column_data.column_count, text.column_data.width, text.column_data.gutter) = (1, 2, 50., 10.);
    // two lines go in the ten millimetres of the first
    near(laid(&text), &[("A", 0., -2.5), ("B", 0., -2.5 - pitch), ("C", 60., -2.5), ("D", 60., -2.5 - pitch)]);
    // from the right to the left, and hung from the upper right corner
    text.column_data.flow_reversed = true;
    near(laid(&text), &[("A", 60., -2.5), ("B", 60., -2.5 - pitch), ("C", 0., -2.5), ("D", 0., -2.5 - pitch)]);
    text.column_data.flow_reversed = false;
    text.attachment_point = acadrust::entities::AttachmentPoint::TopRight;
    near(laid(&text), &[("A", -60., -2.5), ("B", -60., -2.5 - pitch), ("C", 0., -2.5), ("D", 0., -2.5 - pitch)]);
    text.attachment_point = acadrust::entities::AttachmentPoint::TopLeft;
    // a break to the next column where the text has one, and columns each of a height of their own
    text.value = "A\\NB".into();
    near(laid(&text), &[("A", 0., -2.5), ("B", 60., -2.5)]);
    text.value = "A\\PB\\PC\\PD".into();
    (text.column_data.column_type, text.column_data.heights) = (2, vec![4., 0.]);
    near(laid(&text), &[("A", 0., -2.5), ("B", 60., -2.5), ("C", 60., -2.5 - pitch), ("D", 60., -2.5 - 2. * pitch)]);
    // without columns it stands as it did
    text.column_data = Default::default();
    near(laid(&text), &[("A", 0., -2.5), ("B", 0., -2.5 - pitch), ("C", 0., -2.5 - 2. * pitch), ("D", 0., -2.5 - 3. * pitch)]);

    // and so from a file
    let mut doc = CadDocument::new();
    doc.header.insertion_units = 4;
    (text.column_data.column_type, text.column_data.column_count, text.column_data.width, text.column_data.gutter) = (1, 2, 50., 10.);
    doc.add_entity(EntityType::MText(Box::new(text))).unwrap();
    for loaded in both(&doc) {
        let (low, high) = element(&loaded, "CAD entity", "MTEXT").unwrap();
        assert!(high[0] - low[0] > 0.06 && high[0] - low[0] < 0.065 && high[1] - low[1] < 0.01, "{low:?} {high:?}");
    }
}

fn same(found: Option<([f64; 2], [f64; 2])>, low: [f64; 2], high: [f64; 2]) {
    let (a, b) = found.expect("an element");
    assert!((0..2).all(|k| (a[k] - low[k]).abs() < 1e-5 && (b[k] - high[k]).abs() < 1e-5), "{a:?} {b:?}");
}

/// A block of one square from (-1, -0.5) to (0, 0.5).
fn tick(doc: &mut CadDocument) -> Handle {
    let square = Face3D::new(Vector3::new(-1., -0.5, 0.), Vector3::new(0., -0.5, 0.), Vector3::new(0., 0.5, 0.), Vector3::new(-1., 0.5, 0.));
    add_block(doc, "Tick", EntityType::Face3D(square));
    doc.block_records.get("Tick").unwrap().handle
}

#[test]
fn a_leader_has_the_arrowhead_of_its_dimension_style() {
    let mut doc = CadDocument::new();
    doc.header.insertion_units = 4;
    let style = doc.dim_styles.get_mut("Standard").unwrap();
    (style.dimasz, style.dimscale) = (6., 2.);
    doc.add_entity(EntityType::Leader(Leader::two_point(Vector3::ZERO, Vector3::new(100., 0., 0.)))).unwrap();
    for loaded in both(&doc) {
        // 12 long and a third of that wide, its point where the leader points
        same(element(&loaded, "CAD entity", "SOLID"), [0., -0.002], [0.012, 0.002]);
        assert_eq!(pieces(&loaded).len(), 1);
    }
    // its style's own block instead, turned the way the leader points
    let block = tick(&mut doc);
    doc.dim_styles.get_mut("Standard").unwrap().dimldrblk = block;
    for loaded in both(&doc) { same(element(&loaded, "CAD entity", "3DFACE"), [0., -0.006], [0.012, 0.006]); }
    // and none for one without
    let mut doc = CadDocument::new();
    let mut bare = Leader::two_point(Vector3::ZERO, Vector3::new(100., 0., 0.));
    bare.arrow_enabled = false;
    doc.add_entity(EntityType::Leader(bare)).unwrap();
    assert!(element(&convert(&doc).unwrap(), "CAD entity", "SOLID").is_none());
}

#[test]
fn a_multileader_has_its_arrowheads_and_the_block_it_points_from() {
    let mut doc = CadDocument::new();
    doc.header.insertion_units = 4;
    // a tag: a filled square of 10 with a number in it that is asked for
    let square = Solid::new(Vector3::ZERO, Vector3::new(10., 0., 0.), Vector3::new(0., 10., 0.), Vector3::new(10., 10., 0.));
    add_block(&mut doc, "Tag", EntityType::Solid(square));
    let owner = doc.block_records.get("Tag").unwrap().handle;
    let mut number = AttributeDefinition::new("NO".into(), "Number".into(), "?".into());
    (number.insertion_point, number.common.owner_handle) = (Vector3::new(2., 2., 0.), owner);
    let asked = doc.add_entity(EntityType::AttributeDefinition(number)).unwrap();
    let mut leader = MultiLeader::new();
    leader.set_block_content(owner, Vector3::new(200., 50., 0.));
    leader.context.block_content_scale = Vector3::new(2., 2., 2.);
    leader.context.arrowhead_size = 9.;
    leader.arrowhead_size = 9.;
    let mut own = BlockAttribute::new("K12");
    own.attribute_definition_handle = Some(asked);
    leader.block_attributes.push(own);
    let root = leader.add_leader_root();
    (root.connection_point, root.landing_distance) = (Vector3::new(180., 0., 0.), 20.);
    root.create_line(vec![Vector3::ZERO]);
    doc.add_entity(EntityType::MultiLeader(Box::new(leader))).unwrap();
    for loaded in both(&doc) {
        let solids: Vec<_> = loaded.layers.iter().flat_map(|layer| &layer.props).filter(|(_, says)| says.contains("\"SOLID\"")).collect();
        assert_eq!(solids.len(), 2, "{solids:?}");
        // the arrow comes first
        same(element(&loaded, "CAD entity", "SOLID"), [0., -0.0015], [0.009, 0.0015]);
        let (low, high) = element(&loaded, "Text", "K12").unwrap();
        assert!(low[0] > 0.203 && low[1] > 0.053 && high[0] < 0.225 && (high[1] - low[1] - 0.005).abs() < 3e-4, "{low:?} {high:?}");
        assert!(info(&loaded, "CAD omitted entities") == "0", "{}", info(&loaded, "CAD omitted entities"));
    }
}
