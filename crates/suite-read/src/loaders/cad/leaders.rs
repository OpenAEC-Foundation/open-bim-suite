//! The leaders of a drawing: their lines, the arrowhead at the end of each, and the text or the
//! block they point from.

use super::{base_point, letters, placed, resolve_color, with_alpha, Builder, Item, Placement};
use acadrust::entities::multileader::{LeaderLinePropertyOverrideFlags as Own, MultiLeaderPathType};
use acadrust::entities::{EntityCommon, Insert, Leader, MultiLeader, Solid};
use acadrust::xdata::XDataValue;
use acadrust::{Color, EntityType, Handle, Vector3};
use glam::{DMat4, DVec3};
use opencaddocument::acadrust;
use std::collections::BTreeSet;

/// What the arrowhead of a leader looks like.
struct Head<'a> {
    /// The block it is drawn by; null for the filled arrow every drawing program has of itself.
    block: Handle,
    size: f64,
    normal: Vector3,
    common: &'a EntityCommon,
}

fn vector(v: Vector3) -> DVec3 { DVec3::new(v.x, v.y, v.z) }
fn point(v: DVec3) -> Vector3 { Vector3::new(v.x, v.y, v.z) }

/// The arrowhead a leader is given itself, over that of its dimension style: its size, the scale
/// of the style and its block.
fn overridden(common: &EntityCommon) -> (Option<f64>, Option<f64>, Option<Handle>) {
    let mut out = (None, None, None);
    let Some(record) = common.extended_data.get_record("ACAD") else { return out };
    let mut values = record.values.iter().skip_while(|v| !matches!(v, XDataValue::String(s) if s == "DSTYLE")).skip(2);
    while let (Some(XDataValue::Integer16(code)), Some(value)) = (values.next(), values.next()) {
        match (code, value) {
            (41, XDataValue::Real(v)) => out.0 = Some(*v),
            (40, XDataValue::Real(v)) => out.1 = Some(*v),
            (341, XDataValue::Handle(v)) => out.2 = Some(*v),
            _ => {}
        }
    }
    out
}

impl Builder<'_> {
    pub(super) fn leader(&mut self, leader: &Leader, stack: &mut BTreeSet<String>, depth: usize, parent: &Placement, item: &Item) -> Result<(), String> {
        let at = |p: &Vector3| parent.transform.transform_point3(vector(*p));
        if leader.vertices.len() > 1 {
            self.lines(leader.vertices.windows(2).map(|pair| [at(&pair[0]), at(&pair[1])]).collect(), item)?;
        }
        if !leader.arrow_enabled { return Ok(()); }
        let (size, scale, block) = overridden(&leader.common);
        let style = self.document.dim_styles.get(&leader.dimension_style);
        let scale = scale.or(style.map(|s| s.dimscale)).filter(|s| *s > 0.0).unwrap_or(1.0);
        let Some(size) = size.or(style.map(|s| s.dimasz)) else { return Ok(()) };
        let head = Head { block: block.or(style.map(|s| s.dimldrblk)).unwrap_or(Handle::NULL), size: size * scale, normal: leader.normal, common: &leader.common };
        self.arrowhead(&leader.vertices, &head, stack, depth, parent)
    }

    pub(super) fn multileader(&mut self, leader: &MultiLeader, stack: &mut BTreeSet<String>, depth: usize, parent: &Placement, item: &Item) -> Result<(), String> {
        let context = &leader.context;
        let at = |p: &Vector3| parent.transform.transform_point3(vector(*p));
        // its lines can have a colour of their own
        let mut common = item.common.clone();
        let mut line_item = *item;
        if leader.line_color != Color::ByBlock {
            common.color = leader.line_color;
            line_item.color = with_alpha(resolve_color(leader.line_color, item.layer_color), item.color[3]);
        }
        let mut lines = Vec::new();
        for root in &context.leader_roots {
            let foot = root.connection_point;
            let mut shown = false;
            for line in &root.lines {
                let own = |flag: Own| line.override_flags.contains(flag);
                if (if own(Own::PATH_TYPE) { line.path_type } else { leader.path_type }) == MultiLeaderPathType::Invisible { continue; }
                shown = true;
                let points: Vec<Vector3> = line.points.iter().copied().chain([foot]).collect();
                lines.extend(points.windows(2).map(|pair| [at(&pair[0]), at(&pair[1])]));
                let block = line.arrowhead_handle.filter(|_| own(Own::ARROWHEAD))
                    .or_else(|| leader.arrowhead_overrides.iter().find(|o| !o.is_default && o.index == line.index)?.arrowhead_handle)
                    .or(leader.arrowhead_handle).unwrap_or(Handle::NULL);
                let size = [if own(Own::ARROWHEAD_SIZE) { line.arrowhead_size } else { 0.0 }, context.arrowhead_size, leader.arrowhead_size]
                    .into_iter().find(|size| *size > 0.0).unwrap_or(0.0);
                self.arrowhead(&points, &Head { block, size, normal: context.text_normal, common: &common }, stack, depth, parent)?;
            }
            if shown || root.lines.is_empty() { lines.push([at(&foot), at(&(foot + root.direction * root.landing_distance))]); }
        }
        lines.retain(|line| line[0] != line[1]);
        if !lines.is_empty() { self.lines(lines, &line_item)?; }
        if context.has_block_contents { self.block_of(leader, stack, depth, parent, item)?; }
        self.lettering(letters::leader(self.document, leader), &parent.transform, parent.color, item)
    }

    /// The arrowhead at the first of the points of a leader, that looks away from the second.
    fn arrowhead(&mut self, points: &[Vector3], head: &Head, stack: &mut BTreeSet<String>, depth: usize, parent: &Placement) -> Result<(), String> {
        let Some(tip) = points.first().copied() else { return Ok(()) };
        let Some(next) = points.iter().copied().find(|p| *p != tip) else { return Ok(()) };
        if !(head.size.is_finite() && head.size > 0.0) { return Ok(()); }
        let plane = crate::underlay::ocs(&DMat4::IDENTITY, head.normal).inverse();
        let (tip, next) = (plane.transform_point3(vector(tip)), plane.transform_point3(vector(next)));
        let Some(way) = DVec3::new(tip.x - next.x, tip.y - next.y, 0.0).try_normalize() else { return Ok(()) };
        let document = self.document;
        let block = document.block_records.iter().find(|record| !head.block.is_null() && record.handle == head.block);
        let mut common = head.common.clone();
        common.extended_data = Default::default();
        if let Some(block) = block {
            // the one that draws nothing
            if block.name.eq_ignore_ascii_case("_None") { return Ok(()); }
            let mut insert = Insert::new(block.name.clone(), point(tip));
            insert.set_scale_unchecked(head.size, head.size, head.size);
            (insert.rotation, insert.normal, insert.common) = (way.y.atan2(way.x), head.normal, common);
            return self.entity_or_omit(&EntityType::Insert(insert), stack, depth + 1, parent);
        }
        if !head.block.is_null() { self.omit("arrowhead of a LEADER without its block (drawn as an arrow)"); }
        // as long as its size and a third of that wide
        let side = DVec3::new(-way.y, way.x, 0.0) * (head.size / 6.0);
        let foot = tip - way * head.size;
        let mut arrow = Solid::new(point(tip), point(foot + side), point(foot - side), point(foot - side));
        (arrow.normal, arrow.common) = (head.normal, common);
        self.entity_or_omit(&EntityType::Solid(arrow), stack, depth + 1, parent)
    }

    /// The block a leader points from, with the texts filled in there.
    fn block_of(&mut self, leader: &MultiLeader, stack: &mut BTreeSet<String>, depth: usize, parent: &Placement, item: &Item) -> Result<(), String> {
        let (document, context) = (self.document, &leader.context);
        let handle = context.block_content_handle.or(leader.block_content_handle);
        let Some(block) = handle.and_then(|handle| document.block_records.iter().find(|record| record.handle == handle)) else {
            self.omit("block at the end of a leader");
            return Ok(());
        };
        let plane = crate::underlay::ocs(&DMat4::IDENTITY, context.block_content_normal).inverse();
        let mut insert = Insert::new(block.name.clone(), point(plane.transform_point3(vector(context.block_content_location))));
        let sound = |v: f64| if v.is_finite() && v != 0.0 { v } else { 1.0 };
        let scale = context.block_content_scale;
        insert.set_scale_unchecked(sound(scale.x), sound(scale.y), sound(scale.z));
        (insert.rotation, insert.normal, insert.common) = (context.block_rotation, context.block_content_normal, leader.common.clone());
        insert.common.extended_data = Default::default();
        if context.block_content_color != Color::ByBlock { insert.common.color = context.block_content_color; }
        let transform = parent.transform * placed(&insert, [0.0; 2], base_point(document, block));
        for entity in block.entity_handles.iter().filter_map(|handle| document.get_entity(*handle)) {
            let EntityType::AttributeDefinition(asked) = entity else { continue };
            if asked.flags.constant || asked.flags.invisible { continue; }
            let mut filled = asked.clone();
            if let Some(own) = leader.block_attributes.iter().find(|a| a.attribute_definition_handle == Some(asked.common.handle)) {
                filled.default_value.clone_from(&own.text);
                if let Some(lines) = &mut filled.embedded_mtext { lines.value.clone_from(&own.text); }
            }
            self.lettering(letters::definition(document, &filled), &transform, item.color, item)?;
        }
        self.entity_or_omit(&EntityType::Insert(insert), stack, depth + 1, parent)
    }
}
