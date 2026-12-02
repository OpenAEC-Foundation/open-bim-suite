//! Data types of the docs product that the core holds (the app's state and messages).
//! They live here, below the product, so the core does not depend on it; the product
//! re-exports them at their old paths.

pub mod base {
use bim_docs::git::{Commit, Standing as GitStanding};
use bim_docs::{File, Listing, Register, Status as Standing, Sync};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use web_time::Instant;

/// The Docs tab's state.
#[derive(Debug, Clone)]
pub struct DocsTab {
    /// Its tab is open, and shown (it fills the workspace).
    pub open: bool,
    pub shown: bool,
    /// Docs is the product shown: the folders are the left pane, not part of the page.
    pub in_product: bool,
    /// The project folder, and whether it is being read.
    pub folder: Option<PathBuf>,
    pub reading: bool,
    /// The folder as it was read, what is said about its documents, and the tool that syncs it.
    pub listing: Arc<Listing>,
    pub register: Register,
    pub sync: Option<Sync>,
    /// How many files each folder holds, with the folders under it.
    pub counts: HashMap<String, usize>,
    /// The register of the folder was read, by Docs itself or for a model that opened.
    pub known: bool,
    /// The folder whose files show (`""` for the project folder itself), the folders of the tree
    /// that are open, and the picked file.
    pub at: String,
    pub opened: HashSet<String>,
    pub pick: Option<String>,
    /// Being typed: the picked document's title, and the code and note of a revision to record.
    pub title: String,
    pub code: String,
    pub note: String,
    /// What went wrong last, said in the right pane.
    pub notice: Option<Notice>,
    /// The file clicked last and when: a second click soon after opens it.
    pub clicked: Option<(String, Instant)>,
    /// What Git says of the picked file, when the folder is a checkout: the file it was asked
    /// of, its versions (newest first) and how it stands against the last one.
    pub versions: Option<Versions>,
    /// The branch the checkout is on, for the file's address on the website.
    pub branch: Option<String>,
    /// What is typed to search the whole project folder; empty shows the folder.
    pub query: String,
    /// The column the files are sorted by, and whether the order is turned round.
    pub sort: (By, bool),
    /// The version that goes back in the file's place at the next press of its button.
    pub confirm: Option<Version>,
    /// A copy is being kept or put back.
    pub busy: bool,
}

impl Default for DocsTab {
    fn default() -> Self {
        // the folder chosen before, if it is still there
        let folder = folder_file().and_then(|f| std::fs::read_to_string(f).ok()).map(|s| PathBuf::from(s.trim())).filter(|p| p.is_dir());
        DocsTab { folder, ..DocsTab::empty() }
    }
}

impl DocsTab {
    /// Docs with no project folder and nothing read.
    pub fn empty() -> Self {
        DocsTab {
            open: false,
            shown: false,
            in_product: false,
            folder: None,
            reading: false,
            listing: Arc::default(),
            register: Register::default(),
            sync: None,
            counts: HashMap::new(),
            known: false,
            at: String::new(),
            opened: HashSet::new(),
            pick: None,
            title: String::new(),
            code: String::new(),
            note: String::new(),
            notice: None,
            clicked: None,
            versions: None,
            branch: None,
            query: String::new(),
            sort: (By::Name, false),
            confirm: None,
            busy: false,
        }
    }
}

#[derive(Debug, Clone)]
pub enum DocsMessage {
    /// Open the Docs tab, or show it again.
    Open,
    Close,
    /// Choose the project folder; the folder chosen (none when the dialog was closed).
    Choose,
    Chosen(Option<PathBuf>),
    /// Let go of the project folder.
    Leave,
    /// Read the project folder again; what was read.
    Refresh,
    Read(Box<Read>),
    /// Show a folder's files (and open it in the tree, or close it when it shows already).
    Folder(String),
    /// Pick a file.
    Pick(String),
    /// The picked document's title as it is typed, and keeping it.
    Title(String),
    SaveTitle,
    Standing(Standing),
    /// The code and note of the revision to record, and recording it.
    Code(String),
    Note(String),
    Record,
    /// Open the picked model in the suite (`add`: beside the open model).
    OpenModel { add: bool },
    /// Open the picked file in the program this computer opens it with; show it in its folder.
    OpenOutside,
    Reveal,
    /// Link the picked document to the selected elements; undo the link of the element with this
    /// key; select the linked element with this key in the model.
    Link,
    Unlink(String),
    Go(String),
    /// Open Docs at the document of this file (its path in the project folder).
    Show(String),
    /// The register of this project folder as it was read for a model, before Docs was opened.
    Known(Box<(PathBuf, Register)>),
    /// What Git says of a file, as it was read.
    Versions(Box<Versions>),
    /// Open the picked file as it was in the version with this hash; that version as a file of
    /// its own, ready to open.
    OpenVersion(String),
    VersionReady(Result<PathBuf, String>),
    /// Save the open model into the project folder.
    Save,
    /// Search the whole project folder for this text.
    Query(String),
    /// Sort the files by this column (again: the other way round).
    Sort(By),
    /// The keys of a file manager: the folder above, the file above or below, open the picked one.
    Up,
    Step(i32),
    Enter,
    /// A revision was recorded, with the copy kept of its file.
    Kept(Box<Kept>),
    /// Open a recorded revision's copy, by its code and date.
    OpenRecorded { code: String, date: String },
    /// Put an earlier version back in the file's place (the first press asks to press again);
    /// the file as it was before, kept aside.
    PutBack(Version),
    PutBackDone(Result<PathBuf, String>),
    /// Check the picked document out, or in again.
    CheckOut,
    CheckIn,
    /// Put this text (a path or an address) on the clipboard.
    Copy(String),
    /// Open this address: a page on the website, or a new mail.
    Visit(String),
}

/// What Docs has to say after something the person did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// A revision needs a code before it is recorded.
    CodeFirst,
    /// The revision was recorded, but no copy of its file could be kept: why.
    NotKept(String),
    /// An earlier version was put back; the file as it was before is kept here.
    PutBack(PathBuf),
    /// An address or path is on the clipboard.
    Copied,
    /// Reading or writing went wrong: what the computer said.
    Failed(String),
}

/// What Git says of a file of the project folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Versions {
    /// The file, as its path in the project folder.
    pub path: String,
    pub result: Result<(Vec<Commit>, GitStanding), String>,
}

/// A column of the list of files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum By {
    Name,
    Kind,
    Status,
    Revision,
    Changed,
    Size,
}

/// An earlier version of the picked file: a recorded revision (by its code and date), or a
/// version Git keeps (by its hash).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Version {
    Recorded { code: String, date: String },
    Git(String),
}

/// A project folder as it was read: what is in it, what is said about it, what syncs it.
#[derive(Debug, Clone)]
pub struct Read {
    pub folder: PathBuf,
    pub result: Result<(Listing, Register, Sync), String>,
    /// The branch, when the folder is in a Git checkout.
    pub branch: Option<String>,
}

/// A revision to record, with the copy that was kept of its file (or why none was).
#[derive(Debug, Clone)]
pub struct Kept {
    pub path: String,
    pub code: String,
    pub note: String,
    pub file: File,
    /// The copy's path in the project folder; empty where Git keeps the versions.
    pub copy: Result<String, String>,
}

/// Where Docs keeps the project folder that was chosen: beside the preferences.
pub fn folder_file() -> Option<PathBuf> {
    // a test starts as a first run: it does not take over what the person set on this machine
    if crate::testing::active() {
        return None;
    }
    Some(crate::ui::host_io::settings_dir()?.join("docs-folder.txt"))
}
}
