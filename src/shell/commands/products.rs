//! The commands of the product switch and the libraries.

use super::*;

impl Studio {
    /// The products of the suite, and the libraries of the Library product.
    pub(super) fn product_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        let app = &self.app;
        let go = |m: Message| Msg::App(m);
        // the switch at the top right; no shortcuts of their own until one is set
        let shown = self.product();
        for &product in &self.products {
            list.push(Command::new(product.command(), product.full_name(), Msg::Product(product)).mode(product == shown).detail(product.purpose(l)));
        }
        // Library, the product: the source whose library its page shows
        for source in crate::app::libraries::Source::ALL {
            let show = go(Message::Libraries(crate::app::LibrariesMessage::Source(source)));
            list.push(Command::new(source.command(), source.label(l), show).icon(small(source.icon()), large(source.icon())).mode(app.libraries.source == source).detail(source.purpose(l)));
        }
        list.push(
            Command::new("library.purge", l.text("Ongebruikt opruimen", "Purge unused"), go(Message::Libraries(crate::app::LibrariesMessage::Purge)))
                .icon(small("edit.clear-all"), large("edit.clear-all"))
                .detail(l.text("Haalt de typen en materialen uit de projectbibliotheek die niets in het project gebruikt. Wat elk nieuw project heeft, blijft.", "Takes the types and materials out of the project's library that nothing in the project uses. What every new project has stays.")),
        );
    }
}
