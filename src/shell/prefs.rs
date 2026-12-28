use super::*;

/// The interface size in the settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Scale(pub(super) f64);

impl Scale {
    pub(super) const ALL: [Scale; 5] = [Scale(0.9), Scale(1.0), Scale(1.1), Scale(1.25), Scale(1.5)];
}

impl std::fmt::Display for Scale {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:.0} %", self.0 * 100.0)
    }
}

/// A setting with its name in the language of the interface (the library names them in Dutch).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Named<T> {
    pub(super) value: T,
    pub(super) label: &'static str,
}

impl<T> std::fmt::Display for Named<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label)
    }
}

const fn named<T>(value: T, label: &'static str) -> Named<T> {
    Named { value, label }
}

/// The number of interface languages ([`Language::ALL`]).
pub(super) const LANGUAGES: usize = Language::ALL.len();

/// The settings per language, in the order of [`Language::ALL`].
pub(super) const THEMES: [[Named<ThemeId>; 5]; LANGUAGES] = [
    [
        named(ThemeId::Light, "Licht"),
        named(ThemeId::Dark, "Donker"),
        named(ThemeId::Blueprint, "Blueprint"),
        named(ThemeId::HighContrastDark, "High contrast donker"),
        named(ThemeId::HighContrastLight, "High contrast licht"),
    ],
    [
        named(ThemeId::Light, "Light"),
        named(ThemeId::Dark, "Dark"),
        named(ThemeId::Blueprint, "Blueprint"),
        named(ThemeId::HighContrastDark, "High contrast dark"),
        named(ThemeId::HighContrastLight, "High contrast light"),
    ],
    [
        named(ThemeId::Light, "Hell"),
        named(ThemeId::Dark, "Dunkel"),
        named(ThemeId::Blueprint, "Blueprint"),
        named(ThemeId::HighContrastDark, "Hoher Kontrast dunkel"),
        named(ThemeId::HighContrastLight, "Hoher Kontrast hell"),
    ],
    [
        named(ThemeId::Light, "Clair"),
        named(ThemeId::Dark, "Sombre"),
        named(ThemeId::Blueprint, "Blueprint"),
        named(ThemeId::HighContrastDark, "Contraste élevé sombre"),
        named(ThemeId::HighContrastLight, "Contraste élevé clair"),
    ],
    [
        named(ThemeId::Light, "Claro"),
        named(ThemeId::Dark, "Oscuro"),
        named(ThemeId::Blueprint, "Blueprint"),
        named(ThemeId::HighContrastDark, "Alto contraste oscuro"),
        named(ThemeId::HighContrastLight, "Alto contraste claro"),
    ],
    [
        named(ThemeId::Light, "Chiaro"),
        named(ThemeId::Dark, "Scuro"),
        named(ThemeId::Blueprint, "Blueprint"),
        named(ThemeId::HighContrastDark, "Alto contrasto scuro"),
        named(ThemeId::HighContrastLight, "Alto contrasto chiaro"),
    ],
    [
        named(ThemeId::Light, "Claro"),
        named(ThemeId::Dark, "Escuro"),
        named(ThemeId::Blueprint, "Blueprint"),
        named(ThemeId::HighContrastDark, "Alto contraste escuro"),
        named(ThemeId::HighContrastLight, "Alto contraste claro"),
    ],
    [
        named(ThemeId::Light, "Jasny"),
        named(ThemeId::Dark, "Ciemny"),
        named(ThemeId::Blueprint, "Blueprint"),
        named(ThemeId::HighContrastDark, "Wysoki kontrast ciemny"),
        named(ThemeId::HighContrastLight, "Wysoki kontrast jasny"),
    ],
    [
        named(ThemeId::Light, "Ljust"),
        named(ThemeId::Dark, "Mörkt"),
        named(ThemeId::Blueprint, "Blueprint"),
        named(ThemeId::HighContrastDark, "Hög kontrast mörkt"),
        named(ThemeId::HighContrastLight, "Hög kontrast ljust"),
    ],
    [
        named(ThemeId::Light, "Açık"),
        named(ThemeId::Dark, "Koyu"),
        named(ThemeId::Blueprint, "Blueprint"),
        named(ThemeId::HighContrastDark, "Yüksek karşıtlık koyu"),
        named(ThemeId::HighContrastLight, "Yüksek karşıtlık açık"),
    ],
    [
        named(ThemeId::Light, "Világos"),
        named(ThemeId::Dark, "Sötét"),
        named(ThemeId::Blueprint, "Blueprint"),
        named(ThemeId::HighContrastDark, "Nagy kontrasztú sötét"),
        named(ThemeId::HighContrastLight, "Nagy kontrasztú világos"),
    ],
];
pub(super) const WORKSPACES: [[Named<WorkspaceSetting>; 3]; LANGUAGES] = [
    [named(WorkspaceSetting::Theme, "Volgt thema"), named(WorkspaceSetting::Light, "Altijd licht"), named(WorkspaceSetting::Dark, "Altijd donker")],
    [named(WorkspaceSetting::Theme, "Follows the theme"), named(WorkspaceSetting::Light, "Always light"), named(WorkspaceSetting::Dark, "Always dark")],
    [named(WorkspaceSetting::Theme, "Folgt dem Thema"), named(WorkspaceSetting::Light, "Immer hell"), named(WorkspaceSetting::Dark, "Immer dunkel")],
    [named(WorkspaceSetting::Theme, "Suit le thème"), named(WorkspaceSetting::Light, "Toujours clair"), named(WorkspaceSetting::Dark, "Toujours sombre")],
    [named(WorkspaceSetting::Theme, "Sigue el tema"), named(WorkspaceSetting::Light, "Siempre claro"), named(WorkspaceSetting::Dark, "Siempre oscuro")],
    [named(WorkspaceSetting::Theme, "Segue il tema"), named(WorkspaceSetting::Light, "Sempre chiaro"), named(WorkspaceSetting::Dark, "Sempre scuro")],
    [named(WorkspaceSetting::Theme, "Segue o tema"), named(WorkspaceSetting::Light, "Sempre claro"), named(WorkspaceSetting::Dark, "Sempre escuro")],
    [named(WorkspaceSetting::Theme, "Zgodnie z motywem"), named(WorkspaceSetting::Light, "Zawsze jasny"), named(WorkspaceSetting::Dark, "Zawsze ciemny")],
    [named(WorkspaceSetting::Theme, "Följer temat"), named(WorkspaceSetting::Light, "Alltid ljust"), named(WorkspaceSetting::Dark, "Alltid mörkt")],
    [named(WorkspaceSetting::Theme, "Temayı izler"), named(WorkspaceSetting::Light, "Her zaman açık"), named(WorkspaceSetting::Dark, "Her zaman koyu")],
    [named(WorkspaceSetting::Theme, "A témát követi"), named(WorkspaceSetting::Light, "Mindig világos"), named(WorkspaceSetting::Dark, "Mindig sötét")],
];
pub(super) const STATUSBARS: [[Named<StatusbarSetting>; 2]; LANGUAGES] = [
    [named(StatusbarSetting::Theme, "Volgt thema"), named(StatusbarSetting::Dark, "Altijd donker")],
    [named(StatusbarSetting::Theme, "Follows the theme"), named(StatusbarSetting::Dark, "Always dark")],
    [named(StatusbarSetting::Theme, "Folgt dem Thema"), named(StatusbarSetting::Dark, "Immer dunkel")],
    [named(StatusbarSetting::Theme, "Suit le thème"), named(StatusbarSetting::Dark, "Toujours sombre")],
    [named(StatusbarSetting::Theme, "Sigue el tema"), named(StatusbarSetting::Dark, "Siempre oscuro")],
    [named(StatusbarSetting::Theme, "Segue il tema"), named(StatusbarSetting::Dark, "Sempre scuro")],
    [named(StatusbarSetting::Theme, "Segue o tema"), named(StatusbarSetting::Dark, "Sempre escuro")],
    [named(StatusbarSetting::Theme, "Zgodnie z motywem"), named(StatusbarSetting::Dark, "Zawsze ciemny")],
    [named(StatusbarSetting::Theme, "Följer temat"), named(StatusbarSetting::Dark, "Alltid mörkt")],
    [named(StatusbarSetting::Theme, "Temayı izler"), named(StatusbarSetting::Dark, "Her zaman koyu")],
    [named(StatusbarSetting::Theme, "A témát követi"), named(StatusbarSetting::Dark, "Mindig sötét")],
];

pub(super) const TEXT_SIZES: [[Named<TextSize>; 3]; LANGUAGES] = [
    [named(TextSize::Compact, "Compact"), named(TextSize::Standard, "Standaard"), named(TextSize::Large, "Groot")],
    [named(TextSize::Compact, "Compact"), named(TextSize::Standard, "Standard"), named(TextSize::Large, "Large")],
    [named(TextSize::Compact, "Kompakt"), named(TextSize::Standard, "Standard"), named(TextSize::Large, "Groß")],
    [named(TextSize::Compact, "Compacte"), named(TextSize::Standard, "Standard"), named(TextSize::Large, "Grande")],
    [named(TextSize::Compact, "Compacto"), named(TextSize::Standard, "Estándar"), named(TextSize::Large, "Grande")],
    [named(TextSize::Compact, "Compatto"), named(TextSize::Standard, "Standard"), named(TextSize::Large, "Grande")],
    [named(TextSize::Compact, "Compacto"), named(TextSize::Standard, "Padrão"), named(TextSize::Large, "Grande")],
    [named(TextSize::Compact, "Kompaktowy"), named(TextSize::Standard, "Standardowy"), named(TextSize::Large, "Duży")],
    [named(TextSize::Compact, "Kompakt"), named(TextSize::Standard, "Standard"), named(TextSize::Large, "Stor")],
    [named(TextSize::Compact, "Kompakt"), named(TextSize::Standard, "Standart"), named(TextSize::Large, "Büyük")],
    [named(TextSize::Compact, "Tömör"), named(TextSize::Standard, "Normál"), named(TextSize::Large, "Nagy")],
];

/// What a mouse button's drag can do.
const MOUSE_ACTIONS: [[Named<MouseAction>; 3]; LANGUAGES] = [
    [named(MouseAction::Orbit, "Draaien om punt"), named(MouseAction::Look, "Rondkijken"), named(MouseAction::Pan, "Model verschuiven")],
    [named(MouseAction::Orbit, "Orbit about point"), named(MouseAction::Look, "Look around"), named(MouseAction::Pan, "Pan")],
    [named(MouseAction::Orbit, "Um Punkt drehen"), named(MouseAction::Look, "Umsehen"), named(MouseAction::Pan, "Verschieben")],
    [named(MouseAction::Orbit, "Orbiter autour du point"), named(MouseAction::Look, "Regarder autour"), named(MouseAction::Pan, "Déplacer")],
    [named(MouseAction::Orbit, "Orbitar alrededor del punto"), named(MouseAction::Look, "Mirar alrededor"), named(MouseAction::Pan, "Desplazar")],
    [named(MouseAction::Orbit, "Orbita attorno al punto"), named(MouseAction::Look, "Guardarsi intorno"), named(MouseAction::Pan, "Sposta")],
    [named(MouseAction::Orbit, "Orbitar em torno do ponto"), named(MouseAction::Look, "Olhar em volta"), named(MouseAction::Pan, "Deslocar")],
    [named(MouseAction::Orbit, "Obrót wokół punktu"), named(MouseAction::Look, "Rozglądanie się"), named(MouseAction::Pan, "Przesuwanie")],
    [named(MouseAction::Orbit, "Rotera runt punkt"), named(MouseAction::Look, "Se sig omkring"), named(MouseAction::Pan, "Panorera")],
    [named(MouseAction::Orbit, "Nokta etrafında döndür"), named(MouseAction::Look, "Etrafa bak"), named(MouseAction::Pan, "Kaydır")],
    [named(MouseAction::Orbit, "Forgatás a pont körül"), named(MouseAction::Look, "Körülnézés"), named(MouseAction::Pan, "Eltolás")],
];

/// A page of the settings, scrolling within their height, with room on the right for the bar.
pub(super) fn settings_scrolled(content: Element<'_, Msg>) -> Element<'_, Msg> {
    iced::widget::scrollable(container(content).padding(iced::Padding { top: 0.0, right: 22.0, bottom: 0.0, left: 0.0 })).height(iced::Length::Fill).into()
}

/// The height of the settings' pages (logical pixels): each scrolls within it, so the dialog
/// keeps one size whichever tab is open.
pub(super) const SETTINGS_BODY_HEIGHT: f32 = 560.0;

pub(super) const KEY_NAVIGATION: [[Named<KeyNavigation>; 3]; LANGUAGES] = [
    [named(KeyNavigation::Fly, "Vliegen in de kijkrichting"), named(KeyNavigation::Walk, "Lopen, horizontaal"), named(KeyNavigation::Off, "Uit")],
    [named(KeyNavigation::Fly, "Fly where you look"), named(KeyNavigation::Walk, "Walk, level"), named(KeyNavigation::Off, "Off")],
    [named(KeyNavigation::Fly, "In Blickrichtung fliegen"), named(KeyNavigation::Walk, "Gehen, waagerecht"), named(KeyNavigation::Off, "Aus")],
    [named(KeyNavigation::Fly, "Voler dans la direction du regard"), named(KeyNavigation::Walk, "Marcher, à niveau"), named(KeyNavigation::Off, "Désactivé")],
    [named(KeyNavigation::Fly, "Volar hacia donde miras"), named(KeyNavigation::Walk, "Caminar, en horizontal"), named(KeyNavigation::Off, "Desactivado")],
    [named(KeyNavigation::Fly, "Volare dove guardi"), named(KeyNavigation::Walk, "Camminare, in piano"), named(KeyNavigation::Off, "Disattivato")],
    [named(KeyNavigation::Fly, "Voar para onde olhas"), named(KeyNavigation::Walk, "Andar, na horizontal"), named(KeyNavigation::Off, "Desligado")],
    [named(KeyNavigation::Fly, "Lot w kierunku patrzenia"), named(KeyNavigation::Walk, "Chodzenie, poziomo"), named(KeyNavigation::Off, "Wyłączone")],
    [named(KeyNavigation::Fly, "Flyg dit du tittar"), named(KeyNavigation::Walk, "Gå, vågrätt"), named(KeyNavigation::Off, "Av")],
    [named(KeyNavigation::Fly, "Baktığın yöne uç"), named(KeyNavigation::Walk, "Yürü, yatay"), named(KeyNavigation::Off, "Kapalı")],
    [named(KeyNavigation::Fly, "Repülés a nézés irányába"), named(KeyNavigation::Walk, "Séta, vízszintesen"), named(KeyNavigation::Off, "Ki")],
];

/// A row of the settings: what a drag with one mouse button does.
pub(super) fn mouse_button_row<'a>(look: Look, l: Language, label: &'a str, chosen: MouseAction, with: impl Fn(MouseAction) -> MouseButtons + 'a) -> Element<'a, Msg> {
    let (list, picked) = options(&MOUSE_ACTIONS, l, chosen);
    w::property_row(look, label, w::select(look, list, picked, move |n: Named<MouseAction>| Msg::App(Message::MouseButtons(with(n.value))), D::Regular))
}

/// The options of a setting in `language`, and the one that is chosen.
pub(super) fn options<T: Copy + PartialEq, const N: usize>(lists: &'static [[Named<T>; N]; LANGUAGES], language: Language, chosen: T) -> (&'static [Named<T>], Option<Named<T>>) {
    let list = &lists[language.index()];
    (list, list.iter().find(|n| n.value == chosen).copied())
}

/// What the viewer keeps between sessions (`preferences.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Prefs {
    pub(super) theme: String,
    pub(super) workspace: String,
    pub(super) statusbar: String,
    /// The size of the interface's texts (Tekstgrootte): compact, standard or large.
    pub(super) text_size: String,
    pub(super) language: Language,
    pub(super) scale: f64,
    pub(super) left: bool,
    pub(super) right: bool,
    pub(super) left_width: f32,
    pub(super) right_width: f32,
    pub(super) recent: Vec<PathBuf>,
    /// The ribbon groups switched off, each by its first command.
    pub(super) ribbon_hidden: Vec<String>,
    /// The order the tabs of a product ("tabs:" and its key) and the groups of a tab were dragged
    /// into, by their keys. Nothing: the usual order.
    #[serde(default)]
    pub(super) ribbon_order: std::collections::BTreeMap<String, Vec<String>>,
    /// The fields of work switched off on the Modeller's ribbon, by their keys.
    #[serde(default)]
    pub(super) disciplines_off: Vec<String>,
    /// The extensions switched off: the integrated tools not on the switch, each by its key.
    #[serde(default)]
    pub(super) extensions_off: Vec<String>,
    /// The product shown last.
    pub(super) product: Product,
    /// In 3D: the heads of grid lines behind the model are left out; the distances between the
    /// grid lines and the levels are drawn.
    pub(super) grid_heads_hidden: bool,
    pub(super) grid_dims: bool,
    pub(super) levels_3d: bool,
    /// Which parts of the gizmo of a selection show.
    pub(super) gizmo: crate::app::kinds::modeller::gizmo::GizmoParts,
    /// What a click of a drawing tool lands on, and the angles a drawn line is held to.
    pub(super) snaps: crate::app::modeller::snaps::Snaps,
    pub(super) angles: crate::app::modeller::snaps::AngleSettings,
    /// The drawings show with thin lines.
    pub(super) thin_lines: bool,
    /// The 3D view draws ambient shadows in its shaded styles.
    pub(super) ambient: bool,
    /// The sun of the 3D view: on or off, its day and its time.
    pub(super) sun: suite_domain::view3d::sun::Sun,
    /// A parallel view cuts the model at the eye when zoomed in.
    pub(super) front_cut: bool,
    /// A new model starts with a cube of 1 m on its zero point.
    pub(super) zero_cube: bool,
    /// What a drag with each mouse button does in the viewport.
    pub(super) mouse_buttons: MouseButtons,
    /// What W, A, S and D do in the 3D view.
    pub(super) key_navigation: KeyNavigation,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            theme: ThemeId::Light.key().into(),
            workspace: WorkspaceSetting::Theme.to_string(),
            statusbar: StatusbarSetting::Theme.to_string(),
            text_size: "standard".into(),
            language: Language::English,
            scale: 1.0,
            left: true,
            right: true,
            left_width: 260.0,
            right_width: 280.0,
            recent: Vec::new(),
            ribbon_hidden: Vec::new(),
            ribbon_order: Default::default(),
            disciplines_off: Vec::new(),
            extensions_off: Vec::new(),
            product: Product::Viewer,
            grid_heads_hidden: true,
            grid_dims: true,
            levels_3d: false,
            gizmo: Default::default(),
            snaps: Default::default(),
            angles: Default::default(),
            thin_lines: false,
            ambient: false,
            sun: Default::default(),
            front_cut: false,
            zero_cube: false,
            mouse_buttons: MouseButtons::default(),
            key_navigation: KeyNavigation::default(),
        }
    }
}

impl Prefs {
    pub(super) fn load(path: &std::path::Path) -> Self {
        std::fs::read(path).ok().map(|bytes| Self::read(&bytes)).unwrap_or_default()
    }

    /// The preferences in `json`; what does not read gives the usual ones.
    pub(super) fn read(json: &[u8]) -> Self {
        serde_json::from_slice(json).unwrap_or_default()
    }

    pub(super) fn save(&self, path: &std::path::Path) -> std::io::Result<()> {
        // the whole file first, then replace the old one
        let temp = path.with_extension("json.tmp");
        std::fs::write(&temp, serde_json::to_vec_pretty(self).unwrap_or_default())?;
        std::fs::rename(temp, path)
    }

    pub(super) fn theme(&self) -> ThemeId {
        ThemeId::from_key(&self.theme).unwrap_or_default()
    }

    pub(super) fn workspace(&self) -> WorkspaceSetting {
        WorkspaceSetting::ALL.into_iter().find(|s| s.to_string() == self.workspace).unwrap_or(WorkspaceSetting::Theme)
    }

    pub(super) fn statusbar(&self) -> StatusbarSetting {
        StatusbarSetting::ALL.into_iter().find(|s| s.to_string() == self.statusbar).unwrap_or(StatusbarSetting::Theme)
    }

    pub(super) fn text_size(&self) -> TextSize {
        match self.text_size.as_str() {
            "compact" => TextSize::Compact,
            "large" => TextSize::Large,
            _ => TextSize::Standard,
        }
    }

    pub(super) fn scale(&self) -> f64 {
        if self.scale.is_finite() { self.scale.clamp(0.75, 2.0) } else { 1.0 }
    }
}
