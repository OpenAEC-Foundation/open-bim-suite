//! Who may do what: the users of the platform with their role, their keys and who is signed in.
//!
//! Without users the platform is that of the person at this computer, who may do everything. From
//! the first user on, every request carries a key: a program in `Authorization: Bearer <key>`, a
//! browser in the cookie it gets when somebody signs in. The platform keeps only the SHA-256 of a
//! key, in `.platform/users.json` in the folder of projects, and says the key itself once.
//!
//! Where a web server before the platform signs people in ([`Gate`]), nobody needs a key: that
//! server says with every request who asks, and proves with a word of its own that it is the one.

use crate::http::{parts_of, Refused, Request};
use crate::sha256;
use crate::store::{replace, Done, Store, OWN};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// From least to most: looking, saving files and starting checks, and managing the users too.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    View,
    Link,
    Admin,
}

impl Role {
    pub const ALL: [Self; 3] = [Self::View, Self::Link, Self::Admin];

    pub fn name(self) -> &'static str {
        match self {
            Self::View => "view",
            Self::Link => "link",
            Self::Admin => "admin",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.name() == name)
    }
}

/// Who asks something.
#[derive(Clone, Debug)]
pub struct Who {
    pub name: String,
    pub role: Role,
    /// Signed in by the web server before the platform.
    pub gate: bool,
}

/// The web server that signs people in before their requests reach the platform. It says who asks
/// in `Authorization: Basic`: their name (or e-mail address) with the word of the gate.
#[derive(Clone)]
pub struct Gate {
    word_sha256: String,
    /// What somebody may whom the gate lets in and who is not among the users; none for nothing.
    newcomers: Option<Role>,
}

impl Gate {
    pub fn new(word: &str, newcomers: Option<Role>) -> Result<Self, String> {
        if word.trim().len() < 32 {
            return Err("the word of the gate has 32 signs at least".into());
        }
        Ok(Self { word_sha256: sha256::hex(word.trim().as_bytes()), newcomers })
    }

    /// Who asks, by a request that comes through the gate.
    fn name<'a>(&self, request: &'a Request) -> Option<&'a str> {
        let (name, word) = request.basic.as_ref()?;
        let name = name.trim();
        let fits = !name.is_empty() && name.chars().count() <= 200 && !name.chars().any(char::is_control);
        (fits && sha256::hex(word.as_bytes()) == self.word_sha256).then_some(name)
    }
}

#[derive(Clone)]
struct User {
    who: Who,
    key_sha256: String,
}

/// How long somebody stays signed in.
const SIGNED_IN: Duration = Duration::from_secs(12 * 3600);
/// The most who are signed in at a time; the one who came first is signed out for one more.
const MOST_SESSIONS: usize = 1000;

#[derive(Default)]
pub struct Sessions(Mutex<HashMap<String, (String, Instant)>>);

fn users_file(store: &Store) -> PathBuf {
    store.projects.join(OWN).join("users.json")
}

/// The users, or none when the platform has none. A list that cannot be read lets nobody in.
fn users(store: &Store) -> Done<Option<Vec<User>>> {
    let broken = || Refused::new(503, "the list of users cannot be read; an admin repairs users.json in the folder .platform of the projects");
    let bytes = match std::fs::read(users_file(store)) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(broken()),
    };
    let file: Value = serde_json::from_slice(&bytes).map_err(|_| broken())?;
    let user = |u: &Value| {
        let who = Who { name: u["name"].as_str()?.into(), role: Role::parse(u["role"].as_str()?)?, gate: false };
        Some(User { who, key_sha256: u["key_sha256"].as_str().filter(|k| k.len() == 64)?.to_ascii_lowercase() })
    };
    file["users"].as_array().and_then(|all| all.iter().map(user).collect()).map(Some).ok_or_else(broken)
}

fn write(store: &Store, users: &[User]) -> Done<()> {
    let list: Vec<Value> = users.iter().map(|u| json!({ "name": u.who.name, "role": u.who.role.name(), "key_sha256": u.key_sha256 })).collect();
    std::fs::create_dir_all(store.projects.join(OWN))?;
    let text = serde_json::to_vec_pretty(&json!({ "users": list })).map_err(io::Error::from)?;
    Ok(replace(&users_file(store), &text)?)
}

/// Whether there are users, so that rights hold.
pub fn in_force(store: &Store) -> bool {
    !matches!(users(store), Ok(None))
}

/// A key nobody guesses: 244 bits by chance.
fn new_key() -> String {
    format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple())
}

/// Who asks: a user by the key or the session of the request, the person at this computer when
/// there are no users, and nobody (none) when a key is missing or wrong. Where others reach the
/// platform (`shared`) there must be users: a list that was thrown away opens it to nobody.
pub fn who(store: &Store, sessions: &Sessions, request: &Request, cookie: &str, shared: bool, gate: Option<&Gate>) -> Done<Option<Who>> {
    let Some(users) = users(store)? else {
        if shared {
            return Err(Refused::new(503, "the platform has no users; start it again and add an admin"));
        }
        return Ok(Some(Who { name: here(), role: Role::Admin, gate: false }));
    };
    if let Some((gate, name)) = gate.and_then(|g| Some((g, g.name(request)?))) {
        let role = users.iter().find(|u| same(&u.who.name, name)).map(|u| u.who.role).or(gate.newcomers);
        let role = role.ok_or(Refused::new(403, "you are signed in, and not among the users of this platform; an admin adds you"))?;
        return Ok(Some(Who { name: name.into(), role, gate: true }));
    }
    let key = match &request.bearer {
        Some(key) => Some(sha256::hex(key.as_bytes())),
        None => request.cookie(cookie).and_then(|session| sessions.key_of(session)),
    };
    // (whoever is taken off the list, or gets another key, is out at once)
    Ok(key.and_then(|key| users.into_iter().find(|u| u.key_sha256 == key)).map(|u| u.who))
}

/// The person at this computer, as its system calls them.
fn here() -> String {
    ["USERNAME", "USER"].into_iter().find_map(|v| std::env::var(v).ok()).filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "This computer".into())
}

impl Sessions {
    /// Signs in with a key, and gives what the cookie of the browser is to hold.
    pub fn open(&self, store: &Store, key: &str) -> Option<String> {
        let key = sha256::hex(key.trim().as_bytes());
        users(store).ok()??.iter().find(|u| u.key_sha256 == key)?;
        let session = new_key();
        let mut all = self.0.lock().unwrap_or_else(|e| e.into_inner());
        all.retain(|_, (_, until)| *until > Instant::now());
        if all.len() >= MOST_SESSIONS {
            let first = all.iter().min_by_key(|(_, (_, until))| *until).map(|(k, _)| k.clone());
            if let Some(first) = first {
                all.remove(&first);
            }
        }
        all.insert(sha256::hex(session.as_bytes()), (key, Instant::now() + SIGNED_IN));
        Some(session)
    }

    fn key_of(&self, session: &str) -> Option<String> {
        let all = self.0.lock().unwrap_or_else(|e| e.into_inner());
        all.get(&sha256::hex(session.as_bytes())).filter(|(_, until)| *until > Instant::now()).map(|(key, _)| key.clone())
    }

    pub fn close(&self, session: &str) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).remove(&sha256::hex(session.as_bytes()));
    }
}

/// How long a browser keeps the cookie, in seconds.
pub fn signed_in_for() -> u64 {
    SIGNED_IN.as_secs()
}

pub fn list(store: &Store) -> Done<Vec<Value>> {
    Ok(users(store)?.unwrap_or_default().iter().map(|u| json!({ "name": u.who.name, "role": u.who.role.name() })).collect())
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Whether some admin is left: without one nobody could manage the users again.
fn with_admin(users: &[User]) -> Done<()> {
    if users.iter().any(|u| u.who.role == Role::Admin) { Ok(()) } else { Err(Refused::new(409, "one admin must remain; the first user is an admin")) }
}

/// Adds a user and gives the key, which nobody can ask for later.
pub fn add(store: &Store, name: &str, role: Role) -> Done<String> {
    let _held = store.hold();
    let name = name.trim();
    // (a name is a part of an address, as /api/users/<name>)
    let fits = !name.contains(['%', '?', '#']) && parts_of(&format!("/{name}")).is_some_and(|p| p == [name]);
    if !fits || name.chars().count() > 80 {
        return Err(Refused::new(422, "a name has 1 to 80 signs, without / \\ : * \" < > | % ? #, and does not begin or end with a dot"));
    }
    let mut users = users(store)?.unwrap_or_default();
    if users.iter().any(|u| same(&u.who.name, name)) {
        return Err(Refused::new(409, "there is a user with this name"));
    }
    let key = new_key();
    users.push(User { who: Who { name: name.into(), role, gate: false }, key_sha256: sha256::hex(key.as_bytes()) });
    with_admin(&users)?;
    write(store, &users)?;
    Ok(key)
}

/// Makes sure there is a user with this name, for who signs in through the gate: a new one is an
/// admin, whose key nobody hears. The role somebody has by now stays.
pub fn first_admin(store: &Store, name: &str) -> Done<()> {
    if users(store)?.is_some_and(|all| all.iter().any(|u| same(&u.who.name, name.trim()))) {
        return Ok(());
    }
    add(store, name, Role::Admin).map(drop)
}

/// Gives a user another role, or takes the user off the list (no role).
pub fn change(store: &Store, name: &str, role: Option<Role>) -> Done<()> {
    let _held = store.hold();
    let mut users = users(store)?.unwrap_or_default();
    let at = users.iter().position(|u| same(&u.who.name, name)).ok_or(Refused::new(404, "no such user"))?;
    match role {
        Some(role) => users[at].who.role = role,
        None => drop(users.remove(at)),
    }
    with_admin(&users)?;
    write(store, &users)
}
