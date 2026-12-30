//! The reason a model change is refused, in the language of the interface. The reasons are
//! English sentences in the model crate; Dutch is written here, every other language is looked
//! up by the English sentence in the catalogues.

use super::*;
use bim_core::Refusal;

fn dutch(refusal: Refusal) -> Option<&'static str> {
    Some(match refusal {
        Refusal::TooFewPoints => "Een omtrek heeft minstens drie punten nodig.",
        Refusal::Degenerate => "Alle punten liggen op één lijn.",
        Refusal::SelfIntersecting => "De omtrek kruist zichzelf.",
        Refusal::HoleOutside => "Een gat ligt buiten zijn omtrek.",
        Refusal::NotPositive => "Maten moeten groter zijn dan nul.",
        Refusal::ZeroLength => "Beide einden zijn hetzelfde punt.",
        Refusal::OpeningOutside => "De opening past niet in de wand.",
        Refusal::OfFile => "Deze wand hoort bij het geopende bestand en is hier niet te wijzigen.",
        Refusal::OpeningsOverlap => "Twee openingen overlappen elkaar.",
        Refusal::EndParallel => "Een eind loopt langs het element.",
        Refusal::EndsCross => "De einden kruisen elkaar in het element.",
        Refusal::NotClosed => "Het lichaam is niet gesloten.",
        Refusal::NotTriangulated => "Een vlak kon niet in driehoeken worden verdeeld.",
        Refusal::Missing => "Een verbonden element ontbreekt.",
        Refusal::NotLinear => "Alleen lijnvormige elementen kunnen worden verbonden.",
        Refusal::SameMember => "Een element kan niet met zichzelf worden verbonden.",
        Refusal::Parallel => "Evenwijdige elementen kunnen niet worden verbonden.",
        Refusal::NotTouching => "De elementen raken elkaar niet.",
        Refusal::HasRoom => "Niets te maken: deze leidingen gaan nergens dwars door een wand of vloer, of daar zit al een opening.",
        Refusal::BadTileSize => "De tegelmaat moet een heel aantal meters zijn, van 1 m tot 100 km.",
        Refusal::Empty => "Er zou niets overblijven.",
        Refusal::MarkTaken => "Een ander samenstel heeft dit merk al.",
        Refusal::BooleanFailed => "De snede kon niet exact worden gemaakt.",
        Refusal::NoBody => "Een verbinding heeft geen lichaam om mee te snijden.",
        Refusal::TwoMembers => "Deze verbinding vraagt twee elementen.",
        Refusal::BoltsDoNotFit => "De bouten of de maten van de verbinding passen niet.",
        Refusal::NoTopping => "Deze staven liggen in het beton op breedplaten: kies een breedplaatvloer.",
        Refusal::NotInLine => "De elementen liggen niet op één lijn.",
        Refusal::NotRectangular => "Alleen een doorsnede met haakse hoeken krijgt deze wapening.",
        Refusal::BarsDoNotFit => "De staven passen niet in de doorsnede.",
        Refusal::NoLayers => "Een opbouw heeft een laag nodig die geen spouw is.",
        Refusal::TooManyParts => "Een systeem zou uit meer dan 50000 delen bestaan.",
        Refusal::OpeningNotFramed => "Alleen een geraamd systeem, zoals een houtskelet, kan openingen hebben.",
        Refusal::NoUnitJoint => "Het skelet kan niet in prefab-eenheden worden gedeeld buiten zijn openingen om.",
        Refusal::SystemJoin => "Twee geraamde systemen worden stomp verbonden of los gehouden.",
        Refusal::TooShortForFitting => "Een leiding is te kort voor het hulpstuk aan het eind.",
        Refusal::NotConvex => "Een schuin dak heeft een omtrek zonder inspringende hoeken nodig: teken elke vleugel als een eigen dak.",
        Refusal::Locked => "De stramienlijn is vergrendeld: ontgrendel hem om hem te wijzigen.",
        Refusal::WallJoin => "Twee wanden worden stomp of op verstek verbonden, of los gehouden.",
        Refusal::NotPile => "Dat is geen paal.",
        Refusal::GapAndRebate => "Een verbinding heeft een voeg of laat de een in de ander, niet allebei.",
        Refusal::TooDeep => "Wat stopt zou dwars door het andere element heen gaan.",
        Refusal::NotZone => "Dat is geen heizone.",
        Refusal::InPlan => "Dit teken je in een plattegrond of in 3D.",
        #[allow(unreachable_patterns)]
        _ => return None,
    })
}

/// The reason of a refusal in the language `l`.
pub(super) fn refusal_text(refusal: Refusal, l: Language) -> &'static str {
    match l {
        Language::Dutch => dutch(refusal).unwrap_or_else(|| refusal.reason()),
        _ => l.translate(refusal.reason()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_reads_in_dutch_in_the_dutch_interface() {
        assert_eq!(refusal_text(Refusal::WallJoin, Language::Dutch), "Twee wanden worden stomp of op verstek verbonden, of los gehouden.");
        assert_eq!(refusal_text(Refusal::WallJoin, Language::English), Refusal::WallJoin.reason());
        // none of the reasons that a person meets stays English in Dutch
        for r in [Refusal::TooFewPoints, Refusal::ZeroLength, Refusal::NotPositive, Refusal::OpeningsOverlap, Refusal::Locked, Refusal::NotPile, Refusal::NotZone, Refusal::NoLayers, Refusal::BarsDoNotFit, Refusal::NoTopping, Refusal::InPlan, Refusal::OfFile] {
            assert_ne!(refusal_text(r, Language::Dutch), r.reason(), "{r:?}");
        }
    }
}
