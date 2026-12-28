//! How many entities a drawing has once its blocks are put where they are inserted, counted before
//! any of them is made: a few blocks that each place the one before twice come to billions, and
//! would keep the reader busy up to its limit only to be refused there.

use super::{sheets, MAX_DEPTH};
use acadrust::{CadDocument, EntityType, Handle};
use opencaddocument::acadrust;
use std::collections::HashMap;

/// What an entity comes to.
#[derive(Clone, Copy)]
struct Size {
    entities: usize,
    /// How many blocks lie within each other in it.
    levels: usize,
}

const ONE: Size = Size { entities: 1, levels: 0 };

struct Counter<'a> {
    document: &'a CadDocument,
    /// What one placing of a block comes to, by its name; none for a block that is not placed, and
    /// for one that is being counted.
    blocks: HashMap<String, Option<Size>>,
}

/// A block that is being counted.
struct Open<'a> {
    key: String,
    /// What of it is still to be counted.
    left: &'a [Handle],
    size: Size,
}

/// The entities of the model and of the layouts together, as the reader visits them. Never more
/// than it would visit: of what is nested in itself or too deep the least is counted.
pub(super) fn entities(document: &CadDocument, pages: &[sheets::Page]) -> usize {
    let mut counter = Counter { document, blocks: HashMap::new() };
    let on_paper = pages.iter().flat_map(|page| page.entities).filter_map(|handle| document.get_entity(*handle)).filter(|entity| !matches!(entity, EntityType::Viewport(_)));
    document.model_space_entities().chain(on_paper).fold(0, |sum, entity| {
        let size = counter.entity(entity);
        sum.saturating_add(if size.levels > MAX_DEPTH { 1 } else { size.entities })
    })
}

impl<'a> Counter<'a> {
    fn entity(&mut self, entity: &EntityType) -> Size {
        let mut open: Vec<Open> = Vec::new();
        loop {
            // (blocks may lie within each other far deeper than a function can call itself)
            match self.known(entity) {
                Ok(size) => return size,
                Err(name) => open.extend(self.begin(name)),
            }
            while let Some(block) = open.last_mut() {
                let Some((handle, left)) = block.left.split_first() else {
                    self.blocks.insert(std::mem::take(&mut block.key), Some(block.size));
                    open.pop();
                    continue;
                };
                match self.document.get_entity(*handle).map(|child| self.known(child)) {
                    // (it is taken up again when that block is counted)
                    Some(Err(name)) => open.extend(self.begin(name)),
                    size => {
                        block.left = left;
                        if let Some(Ok(size)) = size {
                            block.size = Size { entities: block.size.entities.saturating_add(size.entities), levels: block.size.levels.max(size.levels) };
                        }
                    }
                }
            }
        }
    }

    /// What an entity comes to, or the name of the block that is to be counted for that first.
    fn known<'e>(&self, entity: &'e EntityType) -> Result<Size, &'e str> {
        let EntityType::Insert(insert) = entity else { return Ok(ONE) };
        if insert.common.invisible { return Ok(ONE); }
        let Some(placed) = self.blocks.get(&insert.block_name.to_uppercase()) else { return Err(&insert.block_name) };
        let Some(placed) = placed else { return Ok(ONE) };
        let times = usize::from(insert.row_count.max(1)) * usize::from(insert.column_count.max(1));
        Ok(Size { entities: placed.entities.saturating_mul(times).saturating_add(1), levels: placed.levels + 1 })
    }

    /// Takes up a block, that counts as one entity for each placing beside what is in it; none for
    /// one that is not placed.
    fn begin(&mut self, name: &str) -> Option<Open<'a>> {
        let key = name.to_uppercase();
        self.blocks.insert(key.clone(), None);
        let document = self.document;
        let block = document.block_records.get(name)?;
        let elsewhere = block.flags.is_xref || block.flags.is_xref_overlay || block.flags.is_external || !block.xref_path.is_empty();
        (!elsewhere && !block.entity_handles.is_empty()).then(|| Open { key, left: &block.entity_handles, size: ONE })
    }
}
