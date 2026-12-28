//! The rows of a house style's title block in the right pane: which rows it has, how high each
//! is, and which field of the sheet, the project or the office each cell of it shows.

use crate::app::kinds::library::house::{BlockEdit, HouseMessage, HouseView, Typed};
use crate::theme::Palette;
use bim_library::house::{Cell, Field, HouseStyle, Row, TitleBlock};
use iced::widget::text::Wrapping;
use iced::widget::{button, container, row, text, Column};
use iced::{Center, Element, Fill, Length};
use openaec_ui::design::a11y::menu::pick_list;
use openaec_ui::design::a11y::{self, Role as Aria};
use openaec_ui::Language;

/// How high a row more is, in millimetres: as high as the lowest of the suite's own.
const HEIGHT: f64 = 8.0;

/// A field of the title block by its name, to pick.
#[derive(Debug, Clone, PartialEq)]
struct Named(Field, String);

impl std::fmt::Display for Named {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

/// A row of the title block by what stands in it, to pick.
#[derive(Debug, Clone, PartialEq)]
struct Numbered(usize, String);

impl std::fmt::Display for Numbered {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}. {}", self.0 + 1, self.1)
    }
}

/// The name of a field: its label on a title block, and that of the office's own.
pub fn field_name(field: Field, l: Language) -> &'static str {
    match (field.label(), field) {
        (Some((nl, en)), _) => l.text(nl, en),
        (None, Field::Logo) => l.text("logo", "logo"),
        (None, Field::Address) => l.text("adres", "address"),
        (None, _) => l.text("bedrijfsnaam", "company name"),
    }
}

/// `edit` done to `block`, whose picked row is `at`: the block then, and the row picked in it.
/// None: there is no such row or cell, or it is the last one, which stays.
pub fn edited(block: &TitleBlock, at: usize, edit: BlockEdit) -> Option<(TitleBlock, usize)> {
    let mut next = block.clone();
    // what a cell more shows: the first field the block does not show yet
    let shown: Vec<Field> = block.cells().iter().map(|cell| cell.0).collect();
    let free = Cell { field: Field::ALL.into_iter().find(|field| !shown.contains(field)).unwrap_or(Field::Title), share: 1.0 };
    let mut to = at;
    match edit {
        BlockEdit::Row(row) => to = row.min(block.rows.len().checked_sub(1)?),
        BlockEdit::AddRow => {
            to = (at + 1).min(next.rows.len());
            next.rows.insert(to, Row { height: HEIGHT, cells: vec![free] });
        }
        BlockEdit::RemoveRow => {
            if next.rows.len() < 2 || at >= next.rows.len() {
                return None;
            }
            next.rows.remove(at);
            to = at.min(next.rows.len() - 1);
        }
        BlockEdit::MoveRow(up) => {
            to = if up { at.checked_sub(1)? } else { at + 1 };
            if at.max(to) >= next.rows.len() {
                return None;
            }
            next.rows.swap(at, to);
        }
        BlockEdit::Field(cell, field) => next.rows.get_mut(at)?.cells.get_mut(cell)?.field = field,
        BlockEdit::AddCell => next.rows.get_mut(at)?.cells.push(free),
        BlockEdit::RemoveCell(cell) => {
            let cells = &mut next.rows.get_mut(at)?.cells;
            if cells.len() < 2 || cell >= cells.len() {
                return None;
            }
            cells.remove(cell);
        }
    }
    Some((next, to))
}

/// The fields of the rows of the title block of `style`: the row picked, its height and its
/// cells. A frame of another office, or one with a shape of its own, has no rows to set here.
pub(crate) fn fields<'a>(style: &HouseStyle, view: &HouseView, p: Palette, l: Language, typed: &dyn Fn(Typed, String, &'static str) -> Element<'a, HouseMessage>) -> Column<'a, HouseMessage> {
    let mut fields = Column::new().spacing(4);
    if style.frame.is_some() || style.has_stamp() {
        let why = l.text("De rijen horen bij het gekozen tekeningkader en zijn hier niet te wijzigen.", "The rows belong to the drawing frame chosen and cannot be changed here.");
        return fields.push(text(why).size(11).color(p.text_muted).wrapping(Wrapping::Word));
    }
    let block = &style.title_block;
    let at = view.row.min(block.rows.len().saturating_sub(1));
    let Some(shown) = block.rows.get(at) else { return fields };
    let act = |label: &'static str, edit: BlockEdit| button(text(label).size(12).color(p.text_secondary)).padding([3, 8]).style(move |_, s| p.row_button(s)).on_press(HouseMessage::Block(edit));
    let numbered: Vec<Numbered> = block.rows.iter().enumerate().map(|(k, row)| Numbered(k, row.cells.iter().map(|cell| field_name(cell.field, l)).collect::<Vec<_>>().join(", "))).collect();
    let row_name = l.text("Rij", "Row");
    let pick = pick_list(numbered.clone(), numbered.get(at).cloned(), |row: Numbered| HouseMessage::Block(BlockEdit::Row(row.0))).text_size(12).padding([2, 6]).width(Fill);
    fields = fields.push(row![text(row_name).size(12).color(p.text_secondary).width(Length::FillPortion(2)), container(a11y::named(pick, Aria::ComboBox, row_name)).width(Length::FillPortion(3))].spacing(8).align_y(Center));
    fields = fields.push(typed(Typed::RowHeight(at), number(shown.height), l.text("Hoogte van de rij (mm)", "Height of the row (mm)")));
    let named: Vec<Named> = Field::ALL.into_iter().map(|field| Named(field, field_name(field, l).to_string())).collect();
    for (k, cell) in shown.cells.iter().enumerate() {
        let cell_name = l.text("Wat in de cel staat", "What the cell shows");
        let pick = pick_list(named.clone(), named.iter().find(|n| n.0 == cell.field).cloned(), move |n: Named| HouseMessage::Block(BlockEdit::Field(k, n.0))).text_size(12).padding([2, 6]).width(Fill);
        let mut line = row![container(a11y::named(pick, Aria::ComboBox, cell_name)).width(Fill)].spacing(4).align_y(Center);
        if shown.cells.len() > 1 {
            line = line.push(act(l.text("Weghalen", "Remove"), BlockEdit::RemoveCell(k)));
        }
        fields = fields.push(line);
        if shown.cells.len() > 1 {
            fields = fields.push(typed(Typed::CellShare(at, k), number(cell.share), l.text("Deel van de breedte", "Share of the width")));
        }
    }
    let mut rows = row![act(l.text("Cel toevoegen", "Add a cell"), BlockEdit::AddCell), act(l.text("Rij toevoegen", "Add a row"), BlockEdit::AddRow)].spacing(4);
    if at > 0 {
        rows = rows.push(act(l.text("Rij omhoog", "Row up"), BlockEdit::MoveRow(true)));
    }
    if at + 1 < block.rows.len() {
        rows = rows.push(act(l.text("Rij omlaag", "Row down"), BlockEdit::MoveRow(false)));
    }
    if block.rows.len() > 1 {
        rows = rows.push(act(l.text("Rij verwijderen", "Remove the row"), BlockEdit::RemoveRow));
    }
    fields.push(rows.wrap())
}

fn number(v: f64) -> String {
    format!("{}", (v * 1000.0).round() / 1000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_and_cells_are_added_moved_and_removed_and_the_last_stays() {
        let block = HouseStyle::starter().title_block;
        let rows = block.rows.len();
        // a row more stands under the one picked and shows a field; every one is shown already
        let (next, at) = edited(&block, 1, BlockEdit::AddRow).unwrap();
        assert_eq!((next.rows.len(), at, next.rows[2].height, next.rows[2].cells[0].field), (rows + 1, 2, HEIGHT, Field::Title));
        let (next, at) = edited(&next, at, BlockEdit::MoveRow(true)).unwrap();
        assert_eq!((at, next.rows[1].cells.len(), next.rows[2] == block.rows[1]), (1, 1, true));
        assert!(edited(&next, 1, BlockEdit::RemoveCell(0)).is_none(), "a row has a cell");
        let (next, at) = edited(&next, at, BlockEdit::RemoveRow).unwrap();
        assert_eq!((&next, at), (&block, 1));
        // the field a cell shows, a cell less, and one more shows what went
        let (next, _) = edited(&block, 1, BlockEdit::RemoveCell(1)).unwrap();
        let (next, _) = edited(&next, 1, BlockEdit::AddCell).unwrap();
        assert_eq!(next.rows[1].cells[1], Cell { field: Field::ProjectNumber, share: 1.0 });
        let (next, _) = edited(&next, 1, BlockEdit::Field(1, Field::Phase)).unwrap();
        assert_eq!(next.rows[1].cells[1].field, Field::Phase);
        assert!(edited(&block, 0, BlockEdit::MoveRow(true)).is_none() && edited(&block, rows - 1, BlockEdit::MoveRow(false)).is_none());
        let one = TitleBlock { rows: vec![block.rows[0].clone()], ..block };
        assert!(edited(&one, 0, BlockEdit::RemoveRow).is_none(), "a block has a row");
    }
}
