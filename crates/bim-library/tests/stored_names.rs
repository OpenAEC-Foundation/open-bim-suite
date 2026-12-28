//! The words files hold for bends, tees, transitions, mitres and butts: a connection type's
//! recipe and key, and the fittings a service type takes. Files of earlier versions hold them, so
//! they stay as they are whatever the code calls them.

use bim_library::connection::{starter, Recipe};
use bim_library::profile::LinearRole;
use bim_library::service::{BendStyle, TeeStyle, TransitionStyle};
use bim_library::Lang;
use serde_json::json;

fn written<T: serde::Serialize>(value: &T) -> serde_json::Value {
    serde_json::to_value(value).unwrap()
}

#[test]
fn a_recipe_is_written_under_the_same_words() {
    assert_eq!(written(&Recipe::Butt), json!({"kind": "butt"}));
    assert_eq!(written(&Recipe::Mitre), json!({"kind": "mitre"}));
    assert_eq!(written(&Recipe::ButtToProfile), json!({"kind": "butt_to_profile"}));
    assert_eq!(written(&Recipe::Bend { radius: 1.0, role: LinearRole::CableTray }), json!({"kind": "bend", "radius": 1.0, "role": "cable-tray"}));
    assert_eq!(written(&Recipe::Tee { length: 0.1, role: LinearRole::Pipe }), json!({"kind": "tee", "length": 0.1, "role": "pipe"}));
    assert_eq!(written(&Recipe::Transition { length: 0.3, role: LinearRole::Duct }), json!({"kind": "transition", "length": 0.3, "role": "duct"}));
    assert_eq!(written(&Recipe::Coupling { length: 0.1, role: LinearRole::Pipe }), json!({"kind": "coupling", "length": 0.1, "role": "pipe"}));
}

#[test]
fn a_coupling_is_a_starter_type_of_every_service() {
    let keys: Vec<String> = starter().into_iter().map(|t| t.id).filter(|k| k.contains("coupling")).collect();
    assert_eq!(keys, ["services.coupling.duct", "services.coupling.pipe", "services.coupling.cable-tray"]);
}

#[test]
fn the_keys_of_the_starter_types_that_meet_are_the_same() {
    let keys: Vec<String> = starter().into_iter().map(|t| t.id).filter(|k| k.split('.').any(|s| ["butt", "mitre", "butt-to-profile", "bend", "tee", "transition"].contains(&s))).collect();
    assert_eq!(
        keys,
        [
            "steel.butt",
            "steel.mitre",
            "steel.butt-to-profile",
            "timber.butt",
            "timber.mitre",
            "concrete.butt",
            "services.bend.duct",
            "services.tee.duct",
            "services.transition.duct",
            "services.bend.pipe",
            "services.tee.pipe",
            "services.transition.pipe",
            "services.bend.cable-tray",
            "services.tee.cable-tray",
            "services.transition.cable-tray",
            "planar.mitre",
            "timber-frame.butt",
            "timber-frame.tee",
            "finish.mitre",
            "finish.butt",
        ]
    );
}

#[test]
fn a_recipe_is_named_in_every_language_as_before() {
    let duct = LinearRole::Duct;
    let names = |r: Recipe| Lang::ALL.map(|l| r.name(l));
    assert_eq!(names(Recipe::Butt), ["Stompe aansluiting", "Butt joint", "Stumpfer Anschluss", "Assemblage bout à bout"]);
    assert_eq!(names(Recipe::Mitre), ["Verstek", "Mitre", "Gehrung", "Assemblage à onglet"]);
    assert_eq!(names(Recipe::ButtToProfile), ["Stomp op profiel", "Butt to profile", "Stumpfer Anschluss am Profil", "Assemblage bout à bout sur profilé"]);
    assert_eq!(names(Recipe::Bend { radius: 1.0, role: duct }), ["Bocht kanaal, R 1,0 × profiel", "Duct bend, R 1.0 × profile", "Kanal-Bogen, R 1,0 × Profil", "Coude gaine, R 1,0 × profil"]);
    assert_eq!(names(Recipe::Tee { length: 0.1, role: duct }), ["T-stuk kanaal, aftak 100 mm", "Duct tee, branch 100 mm", "Kanal-Abzweig, Abgang 100 mm", "Té gaine, piquage 100 mm"]);
    assert_eq!(names(Recipe::Transition { length: 0.3, role: duct }), ["Overgang kanaal, 300 mm", "Duct transition, 300 mm", "Kanal-Übergang, 300 mm", "Réduction gaine, 300 mm"]);
}

#[test]
fn the_fitting_styles_of_a_service_type_are_written_as_before() {
    assert_eq!(BendStyle::ALL.map(|b| written(&b)), [json!("elbow"), json!("segmented"), json!("mitre"), json!("bent")]);
    assert_eq!(TeeStyle::ALL.map(|t| written(&t)), [json!("tee"), json!("saddle"), json!("wye"), json!("shoe"), json!("cone")]);
    assert_eq!(TransitionStyle::ALL.map(|t| written(&t)), [json!("concentric"), json!("eccentric")]);
    assert_eq!(BendStyle::ALL.map(|b| b.name(Lang::En)), ["elbow", "segmented bend", "mitre", "bent, without a fitting"]);
    assert_eq!(BendStyle::ALL.map(|b| b.name(Lang::Nl)), ["bochtstuk", "segmentbocht", "verstek", "gebogen, zonder hulpstuk"]);
    assert_eq!(TeeStyle::ALL.map(|t| t.name(Lang::Nl)), ["T-stuk", "zadelstuk", "Y-stuk 45°", "schoenstuk", "conische aftakking"]);
    assert_eq!(TransitionStyle::ALL.map(|t| t.name(Lang::En)), ["concentric reducer", "eccentric reducer"]);
}
