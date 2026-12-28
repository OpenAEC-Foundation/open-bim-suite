//! The products built from this code base: the Viewer, IFCX, the Modeller, the BIM Validator,
//! Take-off, the Collaborator, Pointcloud, Structural Analysis, Docs and Library (see `docs/architecture/products.md`).
//!
//! They share one `App` and one window. The switch at the top right of the window moves between
//! them; each shows its own ribbon, panels and start screen over the same open project.

use openaec_ui::design::Look;
use openaec_ui::iced::{self, Element};
use openaec_ui::Language;
use serde::{Deserialize, Serialize};

/// A product: what the window shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Product {
    /// Open any model, look at it, measure it, cut it.
    #[default]
    Viewer,
    /// Make a BIM model from the base elements of `bim-core`.
    Modeller,
    /// Check the quality of models: checks, clashes, versions compared, colours and
    /// classification. Its name was the Collaborator: preferences saved then still read, and still
    /// open the Validator.
    #[serde(alias = "collaborator")]
    Validator,
    /// Take-offs of the models: the elements' information and quantities in tables. It was a tab
    /// of the Validator and shares its state.
    Takeoff,
    /// Working with the other parties: the BCF issues and the work packages. They were tabs of the
    /// Validator and share its state. Its key is not `collaborator`: that was the Validator's.
    #[serde(rename = "collaborate")]
    Collaborator,
    /// Open point clouds and make meshes of them.
    Pointcloud,
    /// Look at structural analysis models: their loads and their results.
    Analysis,
    /// The documents of the project folder: their status, their revisions and the elements they
    /// are about.
    Docs,
    /// Where the project lies and what lies around it: the place, the parcels and buildings,
    /// the terrain.
    Gis,
    /// The libraries a project draws on: the general one, a country's content, a company's house
    /// style and the project's own.
    Library,
    /// The project as its IFCX file has it: its nodes, entries and relations, whatever product
    /// made or opened it.
    Ifcx,
    /// Open Planner Studio, the planning program of the same house: its web version in a web frame
    /// (a trial, on Windows).
    Planner,
    /// Open Geotechniek Studio, the geotechnical program of the same house: its web version in a web
    /// frame, a tool within the tool. It makes the subsurface model the platform lays under a building.
    Geotechnics,
    /// Open Calc Studio, the cost estimating program of the same house: its web version in a web
    /// frame. The estimate of the project.
    Calc,
    /// Open FEM Studio, the structural analysis program of the same house, in a web frame.
    Fem,
    /// Open CalcSheet Studio, the calculation sheets of the same house, in a web frame.
    CalcSheet,
    /// Open Energy Studio, the energy program of the same house, in a web frame.
    Energy,
    /// Open Pile Plan Studio, the pile plan program of the same house (load points, CPTs,
    /// foundation advice and the choice of a pile per load point), in a web frame.
    PilePlan,
    /// Open PDF Studio, the PDF program of the same house (drawings: measure, mark up), in a web frame.
    Pdf,
    /// Facility management: the building's installations as assets, the sensors linked to them
    /// and what they measure, over the model.
    Fm,
    /// The BIM platform: the project as it is looked at on the web, with a light interface: open a
    /// model, look at it, cut it and measure it. The same code as the rest of the suite.
    Platform,
}

/// The parts the switch lists the products in, by who works with them or what for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    General,
    Bim,
    Design,
    Calculation,
    Contractor,
}

impl Section {
    /// In the order of the switch.
    pub const ALL: [Section; 5] = [Section::General, Section::Bim, Section::Design, Section::Calculation, Section::Contractor];

    pub fn label(self, l: Language) -> &'static str {
        match self {
            Section::General => l.text("Algemeen", "General"),
            Section::Bim => "BIM",
            Section::Design => l.text("Ontwerpen", "Design"),
            Section::Calculation => l.text("Berekenen", "Calculation"),
            Section::Contractor => l.text("Aannemer", "Contractor"),
        }
    }
}

impl std::fmt::Display for Product {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

impl Product {
    pub const ALL: [Product; 21] = [Product::Viewer, Product::Ifcx, Product::Validator, Product::Takeoff, Product::Collaborator, Product::Pointcloud, Product::Analysis, Product::Modeller, Product::Docs, Product::Fm, Product::Gis, Product::Library, Product::Planner, Product::Geotechnics, Product::Calc, Product::Fem, Product::CalcSheet, Product::Energy, Product::PilePlan, Product::Pdf, Product::Platform];

    /// Its key on the command line, in the preferences and in a web address (`?product=`).
    pub fn key(self) -> &'static str {
        match self {
            Product::Viewer => "viewer",
            Product::Modeller => "modeller",
            Product::Validator => "validator",
            Product::Takeoff => "takeoff",
            // not `collaborator`: that is the Validator's earlier name
            Product::Collaborator => "collaborate",
            Product::Pointcloud => "pointcloud",
            Product::Analysis => "analysis",
            Product::Docs => "docs",
            Product::Gis => "gis",
            Product::Library => "library",
            Product::Ifcx => "ifcx",
            Product::Planner => "planner",
            Product::Geotechnics => "geotechnics",
            Product::Calc => "calc",
            Product::Fem => "fem",
            Product::CalcSheet => "calcsheet",
            Product::Energy => "energy",
            Product::PilePlan => "pileplan",
            Product::Pdf => "pdf",
            Product::Fm => "fm",
            Product::Platform => "platform",
        }
    }

    /// The product of a key, in any case; `modeler` too.
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "viewer" => Some(Product::Viewer),
            "modeller" | "modeler" => Some(Product::Modeller),
            // its name before it was the Validator, as preferences and links may still say
            "validator" | "bim-validator" | "collaborator" | "bim-collaborator" => Some(Product::Validator),
            "takeoff" | "take-off" | "quantities" | "staat" => Some(Product::Takeoff),
            "collaborate" | "issues" | "bcf" | "samenwerken" => Some(Product::Collaborator),
            "pointcloud" | "point-cloud" => Some(Product::Pointcloud),
            "analysis" | "structural-analysis" => Some(Product::Analysis),
            "docs" | "documents" => Some(Product::Docs),
            "gis" | "gic" => Some(Product::Gis),
            "library" | "libraries" => Some(Product::Library),
            "ifcx" | "ifc" => Some(Product::Ifcx),
            "planner" => Some(Product::Planner),
            "geotechnics" | "geotechniek" | "geotech" => Some(Product::Geotechnics),
            "calc" | "estimate" | "begroting" => Some(Product::Calc),
            "fem" | "fem-studio" => Some(Product::Fem),
            "calcsheet" | "calcsheet-studio" => Some(Product::CalcSheet),
            "energy" | "energie" => Some(Product::Energy),
            "pileplan" | "pile-plan" | "palenplan" | "piles" => Some(Product::PilePlan),
            "pdf" | "pdf-studio" => Some(Product::Pdf),
            "fm" | "facility" | "facility-management" => Some(Product::Fm),
            "platform" | "bim-platform" => Some(Product::Platform),
            _ => None,
        }
    }

    /// Its name on the switch: short, so the row of products fits beside the title; the same in
    /// every language.
    pub fn label(self) -> &'static str {
        match self {
            Product::Viewer => "View",
            Product::Modeller => "Modeller",
            Product::Validator => "Validator",
            Product::Takeoff => "Take-off",
            Product::Collaborator => "Collaborator",
            Product::Pointcloud => "PointCloud",
            Product::Analysis => "Struct",
            Product::Docs => "Docs",
            Product::Gis => "GIC",
            Product::Library => "Library",
            Product::Ifcx => "IFCX",
            Product::Planner => "Planner",
            Product::Geotechnics => "Geotech",
            Product::Calc => "Calc",
            Product::Fem => "FEM",
            Product::CalcSheet => "CalcSheet",
            Product::Energy => "Energy",
            Product::PilePlan => "Pile Plan",
            Product::Pdf => "PDF",
            Product::Fm => "FM",
            Product::Platform => "Platform",
        }
    }

    /// The part of the switch it stands in.
    pub fn section(self) -> Section {
        match self {
            Product::Viewer | Product::Docs | Product::Library | Product::Pdf | Product::Platform => Section::General,
            Product::Validator | Product::Collaborator | Product::Ifcx => Section::Bim,
            Product::Modeller | Product::Pointcloud | Product::Gis => Section::Design,
            Product::Analysis | Product::Fem | Product::CalcSheet | Product::Geotechnics | Product::PilePlan | Product::Energy => Section::Calculation,
            Product::Takeoff | Product::Calc | Product::Planner | Product::Fm => Section::Contractor,
        }
    }

    /// Its name in full, in the list of commands: a product name, the same in every language.
    pub fn full_name(self) -> &'static str {
        match self {
            Product::Viewer => "Viewer",
            Product::Modeller => "Modeller",
            Product::Validator => "BIM Validator",
            Product::Takeoff => "Take-off",
            Product::Collaborator => "BIM Collaborator",
            Product::Pointcloud => "Pointcloud",
            Product::Analysis => "Structural Analysis",
            Product::Docs => "Docs",
            Product::Gis => "GIS Infra Civil",
            Product::Library => "Library",
            Product::Ifcx => "IFCX",
            Product::Planner => "Planner",
            Product::Geotechnics => "Geotechniek Studio",
            Product::Calc => "Calc Studio",
            Product::Fem => "FEM Studio",
            Product::CalcSheet => "CalcSheet Studio",
            Product::Energy => "Energy Studio",
            Product::PilePlan => "Pile Plan Studio",
            Product::Pdf => "PDF Studio",
            Product::Fm => "Facility Management",
            Product::Platform => "BIM Platform",
        }
    }

    /// How far along it is, where it is not ready to work with: its name is grey on the switch
    /// and its tooltip says this (the same in every language, as its name is).
    pub fn stage(self) -> Option<&'static str> {
        match self {
            Product::Modeller => Some("(alpha, not usable)"),
            Product::Pointcloud | Product::Analysis | Product::Docs | Product::Gis | Product::Planner | Product::Geotechnics | Product::Calc | Product::Fem | Product::CalcSheet | Product::Energy | Product::PilePlan | Product::Pdf | Product::Library | Product::Fm | Product::Platform => Some("(alpha)"),
            Product::Viewer | Product::Validator | Product::Takeoff | Product::Collaborator | Product::Ifcx => None,
        }
    }

    /// What it is for, as the switch's tooltip.
    pub fn purpose(self, l: Language) -> &'static str {
        match self {
            Product::Viewer => l.text("Modellen openen, bekijken, meten en doorsnijden", "Open, view, measure and cut models"),
            Product::Modeller => l.text("Een BIM-model maken uit wanden, vloeren, kolommen en balken", "Make a BIM model from walls, slabs, columns and beams"),
            Product::Validator => l.text("Modellen controleren: regels, clashes, versies vergelijken, kleuren en classificatie", "Check models: rules, clashes, versions compared, colours and classification"),
            Product::Takeoff => l.text("Staten van de modellen: de informatie en hoeveelheden van de elementen in tabellen", "Take-offs of the models: the elements' information and quantities in tables"),
            Product::Collaborator => l.text("Samenwerken met de andere partijen: BCF-issues en werkpakketten", "Work with the other parties: BCF issues and work packages"),
            Product::Pointcloud => l.text("Puntenwolken openen en er meshes van maken", "Open point clouds and make meshes of them"),
            Product::Analysis => l.text("Rekenmodellen bekijken: belastingen en rekenresultaten", "Look at structural analysis models: loads and results"),
            Product::Docs => l.text("De documenten van het project: status, versies en koppelingen met het model", "The documents of the project: status, revisions and links to the model"),
            Product::Gis => l.text("GIS, infra en civiel: de kaart, de omgeving, het terrein en de ondergrond van het project", "GIS, infrastructure and civil: the map, the surroundings, the terrain and the ground of the project"),
            Product::Library => l.text("De bibliotheken: algemeen, per land, van het bedrijf en van het project", "The libraries: general, per country, of the company and of the project"),
            Product::Ifcx => l.text("Het project zoals het in IFCX staat: nodes, tabel, relaties en tekst", "The project as it stands in IFCX: nodes, table, relations and text"),
            Product::Planner => l.text("De planning van het project: de webversie van Open Planner Studio in een webframe", "The planning of the project: the web version of Open Planner Studio in a web frame"),
            Product::Geotechnics => l.text("Sonderingen, grondmodel en paalberekeningen: de webversie van Open Geotechniek Studio in een webframe", "CPTs, ground model and pile calculations: the web version of Open Geotechniek Studio in a web frame"),
            Product::Calc => l.text("De begroting van het project: de webversie van Open Calc Studio in een webframe", "The cost estimate of the project: the web version of Open Calc Studio in a web frame"),
            Product::Fem => l.text("Constructief rekenen: Open FEM Studio in een webframe", "Structural analysis: Open FEM Studio in a web frame"),
            Product::CalcSheet => l.text("Rekenbladen en het constructierapport: Open CalcSheet Studio in een webframe", "Calculation sheets and the structural report: Open CalcSheet Studio in a web frame"),
            Product::Energy => l.text("De energieprestatie van het gebouw: Open Energy Studio in een webframe", "The energy performance of the building: Open Energy Studio in a web frame"),
            Product::PilePlan => l.text("Het palenplan: lastpunten, sonderingen en funderingsadvies, en per lastpunt de keuze van een paal. Open Pile Plan Studio in een webframe", "The pile plan: load points, CPTs and foundation advice, and the choice of a pile per load point. Open Pile Plan Studio in a web frame"),
            Product::Pdf => l.text("PDF-tekeningen openen, meten en van opmerkingen voorzien: Open PDF Studio in een webframe", "Open PDF drawings, measure and mark them up: Open PDF Studio in a web frame"),
            Product::Fm => l.text("Facility management: installaties, sensoren en meetwaarden over het model", "Facility management: installations, sensors and readings over the model"),
            Product::Platform => l.text("Het BIM-platform: het project bekijken zoals op het web, met een lichte interface", "The BIM platform: look at the project as on the web, with a light interface"),
        }
    }

    /// Its command id, for the switch and a shortcut of one's own.
    pub fn command(self) -> &'static str {
        match self {
            Product::Viewer => "product.viewer",
            Product::Modeller => "product.modeller",
            Product::Validator => "product.validator",
            Product::Takeoff => "product.takeoff",
            Product::Collaborator => "product.collaborator",
            Product::Pointcloud => "product.pointcloud",
            Product::Analysis => "product.analysis",
            Product::Docs => "product.docs",
            Product::Gis => "product.gis",
            Product::Library => "product.library",
            Product::Ifcx => "product.ifcx",
            Product::Planner => "product.planner",
            Product::Geotechnics => "product.geotechnics",
            Product::Calc => "product.calc",
            Product::Fem => "product.fem",
            Product::CalcSheet => "product.calcsheet",
            Product::Energy => "product.energy",
            Product::PilePlan => "product.pileplan",
            Product::Pdf => "product.pdf",
            Product::Fm => "product.fm",
            Product::Platform => "product.platform",
        }
    }

    /// The tabs of its ribbon, the first shown when it opens.
    pub fn pages(self) -> &'static [RibbonPage] {
        match self {
            Product::Viewer => &[RibbonPage::Home],
            Product::Modeller => &[RibbonPage::Model, RibbonPage::Draw, RibbonPage::Project, RibbonPage::View, RibbonPage::Mep, RibbonPage::Free],
            Product::Validator => &[RibbonPage::Collaborate, RibbonPage::View],
            Product::Takeoff => &[RibbonPage::Takeoff, RibbonPage::View],
            // the issues are BCF: the tab of the commands on them
            Product::Collaborator => &[RibbonPage::Bcf, RibbonPage::View],
            Product::Pointcloud => &[RibbonPage::Cloud, RibbonPage::View],
            Product::Analysis => &[RibbonPage::Analysis, RibbonPage::View],
            Product::Docs => &[RibbonPage::Docs, RibbonPage::View],
            Product::Gis => &[RibbonPage::Gis, RibbonPage::Infra, RibbonPage::Civil, RibbonPage::Rail, RibbonPage::Geo, RibbonPage::View],
            // its page is no view of a model: it has its own tab only
            Product::Library => &[RibbonPage::Library],
            Product::Ifcx => &[RibbonPage::Ifcx],
            Product::Planner => &[RibbonPage::Planner],
            Product::Geotechnics => &[RibbonPage::GeoStudio],
            Product::Calc => &[RibbonPage::CalcStudio],
            Product::Fem => &[RibbonPage::FemStudio],
            Product::CalcSheet => &[RibbonPage::CalcSheetStudio],
            Product::Energy => &[RibbonPage::EnergyStudio],
            Product::PilePlan => &[RibbonPage::PilePlanStudio],
            Product::Pdf => &[RibbonPage::PdfStudio],
            Product::Fm => &[RibbonPage::Fm, RibbonPage::View],
            // a light interface: one tab with what looking at a project takes
            Product::Platform => &[RibbonPage::Platform],
        }
    }

    /// Its name on its own: the window title and About of a build of this product alone.
    pub fn name(self) -> &'static str {
        match self {
            Product::Viewer => "Open BIM Suite",
            Product::Modeller => "Open BIM Modeller",
            Product::Validator => "Open BIM Validator",
            Product::Takeoff => "Open BIM Take-off",
            Product::Collaborator => "Open BIM Collaborator",
            Product::Pointcloud => "Open BIM Pointcloud",
            Product::Analysis => "Open BIM Structural Analysis",
            Product::Docs => "Open BIM Docs",
            Product::Gis => "Open BIM GIC",
            Product::Library => "Open BIM Library",
            Product::Ifcx => "Open BIM IFCX",
            Product::Planner => "Open BIM Planner",
            Product::Geotechnics => "Open BIM Geotechnics",
            Product::Calc => "Open BIM Calc",
            Product::Fem => "Open BIM FEM",
            Product::CalcSheet => "Open BIM CalcSheet",
            Product::Energy => "Open BIM Energy",
            Product::PilePlan => "Open BIM Pile Plan",
            Product::Pdf => "Open BIM PDF",
            Product::Fm => "Open BIM FM",
            Product::Platform => "Open BIM Platform",
        }
    }

    /// Its id in the installer's catalogue, for the update notice of a build of it alone.
    pub fn app_id(self) -> &'static str {
        match self {
            Product::Viewer => "open-3d-viewer",
            Product::Modeller => "open-bim-modeller",
            Product::Validator => "open-bim-validator",
            Product::Takeoff => "open-bim-takeoff",
            Product::Collaborator => "open-bim-collaborator",
            Product::Pointcloud => "open-bim-pointcloud",
            Product::Analysis => "open-bim-analysis",
            Product::Docs => "open-bim-docs",
            Product::Gis => "open-bim-gis",
            Product::Library => "open-bim-library",
            Product::Ifcx => "open-bim-ifcx",
            Product::Planner => "open-bim-planner",
            Product::Geotechnics => "open-bim-geotechnics",
            Product::Calc => "open-bim-calc",
            Product::Fem => "open-bim-fem",
            Product::CalcSheet => "open-bim-calcsheet",
            Product::Energy => "open-bim-energy",
            Product::PilePlan => "open-bim-pile-plan",
            Product::Pdf => "open-bim-pdf",
            Product::Fm => "open-bim-fm",
            Product::Platform => "open-bim-platform",
        }
    }

    /// Whether this build holds it: its Cargo feature.
    pub fn built(self) -> bool {
        match self {
            Product::Viewer => cfg!(feature = "viewer"),
            Product::Modeller => cfg!(feature = "modeller"),
            Product::Validator => cfg!(feature = "validator"),
            // parts of the Validator's panel: where the build holds that
            Product::Takeoff | Product::Collaborator => cfg!(all(feature = "validator", not(target_arch = "wasm32"))),
            Product::Pointcloud => cfg!(feature = "pointcloud"),
            // part of the viewer: it only looks
            Product::Analysis => cfg!(feature = "viewer"),
            // in every desktop build: a project folder is a folder of the computer
            Product::Docs => cfg!(not(target_arch = "wasm32")),
            // part of the viewer: map layers and terrain are models like any other
            Product::Gis => cfg!(feature = "viewer"),
            // in every build: the libraries come with the suite itself
            Product::Library => true,
            // in every build: every project can be looked at as IFCX
            Product::Ifcx => true,
            // a web frame in the window: where the build holds one (Windows, for now)
            Product::Planner => cfg!(all(feature = "planner", windows)),
            // the same web frame as the Planner
            Product::Geotechnics => cfg!(all(feature = "planner", windows)),
            Product::Calc => cfg!(all(feature = "planner", windows)),
            Product::Fem => cfg!(all(feature = "planner", windows)),
            Product::CalcSheet => cfg!(all(feature = "planner", windows)),
            Product::Energy => cfg!(all(feature = "planner", windows)),
            Product::PilePlan => cfg!(all(feature = "planner", windows)),
            Product::Pdf => cfg!(all(feature = "planner", windows)),
            // part of the viewer: it looks at installations and colours them by what they measure
            Product::Fm => cfg!(feature = "viewer"),
            // part of the viewer: it only looks, with fewer tools
            Product::Platform => cfg!(feature = "viewer"),
        }
    }

    /// Whether it only looks at a project and changes nothing of it: the Viewer and the platform.
    pub fn only_looks(self) -> bool {
        matches!(self, Product::Viewer | Product::Platform)
    }

    /// Whether it shows a part of the Validator's panel, over the one state the three share: the
    /// Validator, Take-off and the Collaborator.
    pub fn of_the_validator(self) -> bool {
        matches!(self, Product::Validator | Product::Takeoff | Product::Collaborator)
    }

    /// Its place in [`Product::ALL`].
    pub fn index(self) -> usize {
        Product::ALL.iter().position(|&p| p == self).unwrap_or(0)
    }
}

#[cfg(not(any(feature = "viewer", feature = "modeller", feature = "validator", feature = "pointcloud")))]
compile_error!("a build needs at least one product: the feature viewer, modeller, validator or pointcloud");

/// What a build is: the Studio, with every product it holds and the switch between them, or one
/// product alone (`open-bim-modeller`, `open-bim-validator`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Edition {
    #[default]
    Studio,
    Only(Product),
}

impl Edition {
    /// The products it offers, in the order of the switch.
    pub fn products(self) -> Vec<Product> {
        match self {
            Edition::Studio => Product::ALL.into_iter().filter(|p| p.built()).collect(),
            // the Validator alone keeps the take-offs and the issues that were its tabs
            Edition::Only(Product::Validator) => [Product::Validator, Product::Takeoff, Product::Collaborator].into_iter().filter(|p| *p == Product::Validator || p.built()).collect(),
            Edition::Only(p) => vec![p],
        }
    }

    /// Its name: the window title and About.
    pub fn name(self) -> &'static str {
        match self {
            Edition::Studio => Product::Viewer.name(),
            Edition::Only(p) => p.name(),
        }
    }

    /// Its id in the installer's catalogue: the Studio keeps the viewer's, so installed copies keep
    /// updating.
    pub fn app_id(self) -> &'static str {
        match self {
            Edition::Studio => Product::Viewer.app_id(),
            Edition::Only(p) => p.app_id(),
        }
    }
}

/// A tab of a product's ribbon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RibbonPage {
    /// The Viewer's one tab: file, display, camera, section, measure.
    Home,
    /// The Modeller's base elements, the openings in walls, joins and changes.
    Model,
    /// The Modeller's building services: ducts, pipes and cable trays, and the fittings between
    /// them.
    Mep,
    /// The Modeller's levels, views, sheets and library.
    Project,
    /// The Modeller's free drawing in 3D: a face, pushed up to a body.
    Free,
    /// The Modeller's drawing in a floor plan, a section or on a sheet: selecting, the lines and
    /// shapes that are no model, dimensions and texts, and changing what is selected.
    Draw,
    /// Display, camera, section and measure, without the file group: the Viewer's tools in the
    /// Modeller and the Validator.
    View,
    /// The Validator's models, checks, clashes and rule sets.
    Collaborate,
    /// The Collaborator's BCF issues: taking them in, sending them out and managing them.
    Bcf,
    /// Take-off's models and the rule set that keeps its take-offs.
    Takeoff,
    /// The Modeller's IFCX worksheet: the whole project as its IFCX file has it, in place of the
    /// views.
    Ifcx,
    /// Pointcloud's clouds, the size of their points and the meshes made of them.
    Cloud,
    /// Structural Analysis: the internal forces, the deformed shape, reactions and loads.
    Analysis,
    /// Docs: the project folder, and opening and linking the picked document.
    Docs,
    /// GIS: the map, the surroundings and the terrain of the place.
    Gis,
    /// Geotechnics: the ground under the project as it was investigated.
    Geo,
    /// Infrastructure: roads, pipes and cables. Its tools are still to come.
    Infra,
    /// Civil engineering: bridges, viaducts, tunnels and other structures. Its tools are still to come.
    Civil,
    /// Rail: tracks, turnouts and clearance. Its tools are still to come.
    Rail,
    /// Library: the source whose library shows.
    Library,
    /// Planner: the web frame of Open Planner Studio.
    Planner,
    /// Geotechnics: the web frame of Open Geotechniek Studio.
    GeoStudio,
    /// Calc: the web frame of Open Calc Studio.
    CalcStudio,
    /// FEM: the web frame of Open FEM Studio.
    FemStudio,
    /// CalcSheet: the web frame of Open CalcSheet Studio.
    CalcSheetStudio,
    /// Energy: the web frame of Open Energy Studio.
    EnergyStudio,
    /// Pile plan: the web frame of Open Pile Plan Studio.
    PilePlanStudio,
    /// PDF: the web frame of Open PDF Studio.
    PdfStudio,
    /// FM: the assets, the sensors and their readings.
    Fm,
    /// The BIM platform: opening, the camera, a section and a measure. No more than that.
    Platform,
    /// The Modeller's open sketch: its tools, Finish and Cancel. No product lists it; the tab
    /// shows while a sketch is open and goes with it.
    Sketch,
    /// The tab of a plug-in, by its id. No product lists it: it shows while the plug-in is on.
    Plugin(&'static str),
}

impl RibbonPage {
    pub fn label(self, l: Language) -> &'static str {
        match self {
            RibbonPage::Home => l.text("Start", "Home"),
            RibbonPage::Model => l.text("Modelleren", "Model"),
            RibbonPage::Mep => "MEP",
            RibbonPage::Free => l.text("Vrij modelleren", "Free modelling"),
            RibbonPage::Project => l.text("Project", "Project"),
            RibbonPage::Draw => l.text("Tekenen", "Draw"),
            RibbonPage::View => l.text("Beeld", "View"),
            // the Validator's tab: working together is the Collaborator's now
            RibbonPage::Collaborate => l.text("Controleren", "Validate"),
            RibbonPage::Bcf => "BCF",
            RibbonPage::Takeoff => l.text("Staten", "Take-off"),
            RibbonPage::Ifcx => "IFCX",
            RibbonPage::Cloud => l.text("Puntenwolk", "Point cloud"),
            RibbonPage::Analysis => l.text("Rekenmodel", "Analysis"),
            RibbonPage::Docs => "Docs",
            RibbonPage::Gis => "GIS",
            RibbonPage::Planner => "Planner",
            RibbonPage::GeoStudio => "Geotech",
            RibbonPage::CalcStudio => "Calc",
            RibbonPage::FemStudio => "FEM",
            RibbonPage::CalcSheetStudio => "CalcSheet",
            RibbonPage::EnergyStudio => "Energy",
            RibbonPage::PilePlanStudio => "Pile Plan",
            RibbonPage::PdfStudio => "PDF",
            RibbonPage::Fm => "FM",
            RibbonPage::Platform => "Platform",
            RibbonPage::Geo => l.text("Geotechniek", "Geotechnics"),
            RibbonPage::Infra => "Infra",
            RibbonPage::Civil => l.text("Civiel", "Civil"),
            RibbonPage::Rail => "Rail",
            RibbonPage::Library => l.text("Bibliotheek", "Library"),
            RibbonPage::Sketch => l.text("Schets", "Sketch"),
            // (the shell knows what the plug-in calls it)
            RibbonPage::Plugin(id) => id,
        }
    }
}

/// A command of the ribbon of the Validator or the Collaborator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Planned {
    pub id: &'static str,
    pub icon: &'static str,
}

/// The ids the BCF commands had on the Collaborate tab, and the ones they have on the BCF tab.
const MOVED_TO_BCF: [(&str, &str); 3] = [("collaborate.issue", "bcf.issue"), ("collaborate.bcf-import", "bcf.open"), ("collaborate.bcf-export", "bcf.save")];

/// The id a command has now: an id kept in a shortcut or a hidden ribbon group from before the
/// command moved gives the new one; any other id gives itself.
pub fn current_command_id(id: &str) -> &str {
    MOVED_TO_BCF.iter().find(|(old, _)| *old == id).map_or(id, |(_, new)| new)
}

/// The commands of the Validator and the Collaborator, by ribbon group: issues (BCF, the
/// Collaborator's), checks (IDS and the built-in ones), clashes and the rule set that holds them.
pub const PLANNED: [Planned; 21] = [
    Planned { id: "bcf.issue", icon: "git.issue" },
    Planned { id: "bcf.open", icon: "bcf.import" },
    Planned { id: "bcf.save", icon: "bcf.export" },
    Planned { id: "bcf.save-selection", icon: "file.save-as" },
    Planned { id: "bcf.v21", icon: "bcf.export" },
    Planned { id: "bcf.v30", icon: "bcf.export" },
    Planned { id: "bcf.send", icon: "team.add" },
    Planned { id: "bcf.open-only", icon: "validation.highlight-failures" },
    Planned { id: "bcf.report", icon: "export.ifc-report" },
    Planned { id: "bcf.pdf", icon: "export.ifc-report" },
    Planned { id: "bcf.server-setup", icon: "team.add" },
    Planned { id: "bcf.server-connect", icon: "bcf.import" },
    Planned { id: "bcf.server-sync", icon: "bcf.import" },
    Planned { id: "bcf.server-off", icon: "file.save-as" },
    Planned { id: "collaborate.check", icon: "validation.workspace" },
    Planned { id: "collaborate.ids", icon: "validation.select-specification" },
    Planned { id: "collaborate.report", icon: "export.ifc-report" },
    Planned { id: "collaborate.optimize", icon: "file.save-as" },
    Planned { id: "collaborate.clash", icon: "ifc.compare-files" },
    Planned { id: "collaborate.rules-open", icon: "validation.select-specification" },
    Planned { id: "collaborate.rules-save", icon: "file.save-as" },
];

impl Planned {
    pub fn label(self, l: Language) -> &'static str {
        match self.id {
            "bcf.issue" => l.text("Nieuw issue", "New issue"),
            "bcf.open" => l.text("BCF openen", "Open BCF"),
            "bcf.save" => l.text("BCF opslaan", "Save BCF"),
            "bcf.save-selection" => l.text("Selectie opslaan", "Save selection"),
            "bcf.v21" => "BCF 2.1",
            "bcf.v30" => "BCF 3.0",
            "bcf.send" => l.text("Versturen", "Send"),
            "bcf.open-only" => l.text("Alleen open", "Open only"),
            "bcf.report" => l.text("Rapport", "Report"),
            "bcf.pdf" => "PDF",
            "bcf.server-setup" => l.text("Server instellen", "Set up server"),
            "bcf.server-connect" => l.text("Verbinden", "Connect"),
            "bcf.server-sync" => l.text("Synchroniseren", "Sync"),
            "bcf.server-off" => l.text("Loskoppelen", "Disconnect"),
            "collaborate.ids" => l.text("IDS laden", "Load IDS"),
            "collaborate.check" => l.text("Model controleren", "Check model"),
            "collaborate.report" => l.text("Rapport opslaan", "Save report"),
            "collaborate.optimize" => l.text("IFC optimaliseren", "Optimize IFC"),
            "collaborate.clash" => l.text("Clashes zoeken", "Find clashes"),
            "collaborate.rules-open" => l.text("Regelset openen", "Open rule set"),
            _ => l.text("Regelset opslaan", "Save rule set"),
        }
    }

    /// What it does, as its tooltip.
    pub fn detail(self, l: Language) -> &'static str {
        match self.id {
            "bcf.issue" => l.text("Een issue van de weergave zoals die nu is: camera, selectie, wat verborgen is en een afbeelding", "An issue of the view as it is: camera, selection, what is hidden and a picture"),
            "bcf.open" => l.text("Issues openen uit een BCF-bestand (2.0, 2.1 of 3.0); wat er al is, wordt ermee samengevoegd", "Open issues from a BCF file (2.0, 2.1 or 3.0); what is here already is merged with it"),
            "bcf.save" => l.text("Alle issues opslaan als BCF-bestand, in de gekozen versie", "Save all the issues as a BCF file, in the version chosen"),
            "bcf.save-selection" => l.text("De aangevinkte issues, of anders het gekozen issue, opslaan als een BCF-bestand op zich, met hun standpunten", "Save the issues ticked, or else the one picked, as a BCF file of their own, with their viewpoints"),
            "bcf.v21" => l.text("BCF-bestanden schrijven als versie 2.1", "Write BCF files as version 2.1"),
            "bcf.v30" => l.text("BCF-bestanden schrijven als versie 3.0", "Write BCF files as version 3.0"),
            "bcf.send" => l.text("De issues als BCF-bestand versturen aan de partij die in het paneel staat: de aangevinkte, of anders alle", "Send the issues as a BCF file to the party named in the pane: those ticked, or else all"),
            "bcf.open-only" => l.text("Alleen de open issues versturen: de gesloten blijven weg, tenzij ze zijn aangevinkt", "Send the open issues only: the closed ones stay out, unless they are ticked"),
            "bcf.report" => l.text("De issues als pagina, met bij elk issue de afbeelding en de opmerkingen", "The issues as a page, each with its picture and its comments"),
            "bcf.pdf" => l.text("De issues als PDF-rapport in de huisstijl", "The issues as a PDF report in the house style"),
            "bcf.server-setup" => l.text("Het adres en het token van een BCF-server invullen in het paneel", "Fill in the address and the token of a BCF server in the pane"),
            "bcf.server-connect" => l.text("Verbinden met de BCF-server en de projecten ophalen", "Connect to the BCF server and fetch its projects"),
            "bcf.server-sync" => l.text("De issues met het project op de server gelijktrekken", "Bring the issues and the project on the server in line"),
            "bcf.server-off" => l.text("De verbinding met de server loslaten", "Let go of the connection to the server"),
            "collaborate.ids" => l.text("Een IDS toevoegen aan de regelset", "Add an IDS to the rule set"),
            "collaborate.check" => l.text("De IFC-modellen controleren op de regelset", "Check the IFC models on the rule set"),
            "collaborate.report" => l.text("Het resultaat van de controle opslaan als HTML-rapport", "Save what the check found as an HTML report"),
            "collaborate.optimize" => l.text("Een compacte kopie van het IFC-bestand opslaan: dezelfde inhoud, zonder overbodige witruimte. Werkt op het enige of het gekozen model", "Save a compact copy of the IFC file: the same content, without needless white space. Works on the one model or the one picked"),
            "collaborate.clash" => l.text("De clashtests van de regelset uitvoeren op de geopende modellen", "Run the clash tests of the rule set on the open models"),
            "collaborate.rules-open" => l.text("Een regelset openen: controles en clashtests in één bestand", "Open a rule set: checks and clash tests in one file"),
            _ => l.text("De regelset opslaan om te delen met het project", "Save the rule set to share with the project"),
        }
    }

    /// What it sets off in the project, which has `state`.
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub fn event(self, state: &crate::app::kinds::validator::collab::State) -> Option<crate::app::kinds::validator::events::Event> {
        use crate::app::kinds::validator::events::{Event, File, Report};
        Some(match self.id {
            "bcf.issue" => Event::NewIssue,
            "bcf.open" => Event::Open(File::Bcf),
            "bcf.save" => Event::SaveIssues,
            "bcf.save-selection" => Event::SaveSelection,
            "bcf.v21" => Event::Bcf3(false),
            "bcf.v30" => Event::Bcf3(true),
            "bcf.send" => Event::Send,
            "bcf.open-only" => Event::SendOpen(!state.send_open),
            "bcf.report" => Event::ExportIssues,
            "bcf.pdf" => Event::Export(Report::IssuesPdf),
            "bcf.server-setup" => Event::Setup(!state.setup_open),
            "bcf.server-connect" => Event::ServerConnect,
            "bcf.server-sync" => Event::ServerSync,
            "bcf.server-off" => Event::ServerOff,
            "collaborate.ids" => Event::Open(File::Ids),
            "collaborate.check" => Event::Check,
            "collaborate.report" => Event::Export(Report::Html),
            "collaborate.optimize" => Event::Optimize,
            "collaborate.clash" => Event::Clash,
            "collaborate.rules-open" => Event::Open(File::Rules),
            "collaborate.rules-save" => Event::SaveRules,
            _ => return None,
        })
    }

    /// Whether the project, which has `state`, can do it now: what works on issues waits for the
    /// first one, and saving some alone for one ticked or picked in the list.
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub fn enabled(self, state: &crate::app::kinds::validator::collab::State) -> bool {
        let issues = !state.issues.topics.is_empty();
        match self.id {
            "bcf.save" | "bcf.send" | "bcf.report" | "bcf.pdf" => issues,
            "bcf.save-selection" => state.issues.topics.iter().any(|t| state.ticked.contains(&t.guid) || state.topic.as_ref() == Some(&t.guid)),
            "bcf.server-connect" => !state.running && !state.server.base.trim().is_empty(),
            "bcf.server-sync" => !state.running && state.server.ready(),
            "bcf.server-off" => !state.server.base.trim().is_empty(),
            _ => self.event(state).is_some(),
        }
    }

    /// Whether it is a choice that is on now, for a command that switches something: the version
    /// BCF files are written in, and sending the open issues only.
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub fn mode(self, state: &crate::app::kinds::validator::collab::State) -> Option<bool> {
        match self.id {
            "bcf.v21" => Some(!state.bcf3),
            "bcf.v30" => Some(state.bcf3),
            "bcf.open-only" => Some(state.send_open),
            "bcf.server-setup" => Some(state.setup_open),
            _ => None,
        }
    }
}

/// The Validator's left panel: the project's models, its issues and its checks. Issues and
/// checks are still to come; until then the panel says what they will hold.
pub fn collaboration_panel<'a, M: 'a>(look: Look, l: Language, models: Vec<&'a str>) -> Element<'a, M> {
    use iced::widget::{column, row, scrollable, Space};
    use iced::{Alignment, Length};
    use openaec_ui::design::widgets as w;
    let heading = |title: &'a str, count: Option<usize>| -> Element<'a, M> {
        let mut line = row![w::heading(look, title, 13.0).width(Length::Fill)].align_y(Alignment::Center);
        if let Some(n) = count {
            line = line.push(w::secondary(look, n.to_string()));
        }
        line.into()
    };
    let mut open = column![].spacing(2);
    if models.is_empty() {
        open = open.push(w::secondary(look, l.text("Nog geen modellen geopend.", "No models open yet.")));
    }
    for name in &models {
        open = open.push(w::body(look, *name));
    }
    let body = column![
        heading(l.text("Modellen", "Models"), Some(models.len())),
        open,
        Space::new().height(10),
        heading(l.text("Issues", "Issues"), None),
        w::secondary(
            look,
            l.text(
                "Nog geen issues. Hier komen de BCF-issues van het project: een standpunt in het model, opmerkingen, een status en wie het oppakt.",
                "No issues yet. The project's BCF issues will be here: a viewpoint in the model, comments, a status and who takes it on.",
            )
        ),
        Space::new().height(10),
        heading(l.text("Controles", "Checks"), None),
        w::secondary(
            look,
            l.text(
                "Nog geen controles. Hier komt het controleren van de modellen tegen een IDS: wat voldoet, wat niet, en wat niet te controleren is.",
                "No checks yet. Checking the models against an IDS will be here: what passes, what fails and what cannot be checked.",
            )
        ),
    ]
    .spacing(6);
    scrollable(body).height(Length::Fill).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_product_has_a_key_that_reads_back_and_a_ribbon() {
        for p in Product::ALL {
            assert_eq!(Product::parse(p.key()), Some(p));
            assert_eq!(Product::parse(&p.key().to_uppercase()), Some(p));
            assert!(!p.pages().is_empty(), "{p:?}");
            assert_eq!(Product::ALL[p.index()], p);
        }
        assert_eq!(Product::parse("modeler"), Some(Product::Modeller));
        assert_eq!(Product::parse("editor"), None);
        // the switch: short names, and the four in alpha are the grey ones
        assert_eq!(Product::ALL.map(Product::label), ["View", "IFCX", "Validator", "Take-off", "Collaborator", "PointCloud", "Struct", "Modeller", "Docs", "FM", "GIC", "Library", "Planner", "Geotech", "Calc", "FEM", "CalcSheet", "Energy", "Pile Plan", "PDF", "Platform"]);
        assert_eq!(Product::ALL.map(|p| p.stage().is_some()), [false, false, false, false, false, true, true, true, true, true, true, true, true, true, true, true, true, true, true, true, true]);
    }

    #[test]
    fn every_product_alone_has_its_own_name_and_installer_id() {
        let mut names: Vec<&str> = Product::ALL.iter().map(|p| p.name()).collect();
        let mut ids: Vec<&str> = Product::ALL.iter().map(|p| p.app_id()).collect();
        names.sort();
        names.dedup();
        ids.sort();
        ids.dedup();
        assert_eq!((names.len(), ids.len()), (21, 21));
        // the Studio is what was released as the viewer: same name, same installer id
        assert_eq!((Edition::Studio.name(), Edition::Studio.app_id()), ("Open BIM Suite", "open-3d-viewer"));
        assert_eq!(Edition::Only(Product::Modeller).products(), vec![Product::Modeller]);
        // the Validator alone keeps what were its tabs, and opens on its own
        assert_eq!(Edition::Only(Product::Validator).products()[0], Product::Validator);
    }

    #[test]
    fn the_studio_offers_the_products_of_the_build() {
        let products = Edition::Studio.products();
        assert!(!products.is_empty());
        for p in Product::ALL {
            assert_eq!(products.contains(&p), p.built(), "{p:?}");
        }
    }

    #[test]
    fn the_viewer_has_no_modelling_and_the_modeller_starts_with_it() {
        assert!(!Product::Viewer.pages().contains(&RibbonPage::Model));
        assert_eq!(Product::Modeller.pages()[0], RibbonPage::Model);
        assert_eq!(Product::Validator.pages(), [RibbonPage::Collaborate, RibbonPage::View]);
        // the issues went to the Collaborator, the take-offs to Take-off
        assert_eq!(Product::Collaborator.pages(), [RibbonPage::Bcf, RibbonPage::View]);
        assert_eq!(Product::Takeoff.pages()[0], RibbonPage::Takeoff);
        assert_eq!(Product::Pointcloud.pages()[0], RibbonPage::Cloud);
        assert_eq!(Product::Docs.pages(), [RibbonPage::Docs, RibbonPage::View]);
        // the Planner is a web page: its one tab is its own
        assert_eq!(Product::Planner.pages(), [RibbonPage::Planner]);
        // Geotechniek Studio is a web page too, and is found by its Dutch name
        assert_eq!(Product::Geotechnics.pages(), [RibbonPage::GeoStudio]);
        assert_eq!(Product::parse("Geotechniek"), Some(Product::Geotechnics));
        // and so is Calc Studio, for the estimate
        assert_eq!(Product::Calc.pages(), [RibbonPage::CalcStudio]);
        assert_eq!(Product::parse("begroting"), Some(Product::Calc));
        // the platform is light: one tab, and no modelling
        assert_eq!(Product::Platform.pages(), [RibbonPage::Platform]);
    }

    #[test]
    fn a_product_reads_from_the_preferences_by_its_key() {
        for p in Product::ALL {
            let json = serde_json::to_string(&p).unwrap();
            assert_eq!(json, format!("\"{}\"", p.key()));
            assert_eq!(serde_json::from_str::<Product>(&json).unwrap(), p);
        }
        // the Validator under its earlier name, in preferences and on the command line
        assert_eq!(serde_json::from_str::<Product>("\"collaborator\"").unwrap(), Product::Validator);
        assert_eq!(Product::parse("collaborator"), Some(Product::Validator));
        // the Collaborator split off it has a key of its own
        assert_eq!(serde_json::to_string(&Product::Collaborator).unwrap(), "\"collaborate\"");
        assert_eq!(Product::parse("take-off"), Some(Product::Takeoff));
    }

    #[test]
    fn planned_commands_have_their_own_names() {
        let l = Language::English;
        let mut names: Vec<&str> = PLANNED.iter().map(|p| p.label(l)).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), PLANNED.len());
    }
}
