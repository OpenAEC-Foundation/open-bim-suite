//! A project shared through a folder: a network drive or a folder a sync tool keeps the same on
//! everyone's machine. No server and no account: who can reach the folder takes part.
//!
//! The folder holds each issue as a BCF file of its own (`issues/<guid>.bcf`), so two people
//! working on different issues never write the same file, a mark for each issue that was
//! removed (`issues/<guid>.deleted`), the decisions on clashes (`clashes.json`), each comment on
//! clashes as a file of its own (`clash-comments/<id>.json`), and when the project wants them the
//! summaries of its days (`summaries`, see [`super::daily`]). The models stay where each has them:
//! only what is said about them is shared.
//!
//! Syncing reads what the others wrote and writes what is new here. Of an issue both changed,
//! the one changed last stands, with the comments of both.

use bim_bcf::issues::{Issues, Topic};
use crate::app::kinds::validator::rules::ClashComment;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

pub use crate::app::kinds::validator::share::Synced;


fn file_of(topic: &Topic) -> Result<Vec<u8>, String> {
    let mut one = Issues::new();
    let mut topic = topic.clone();
    topic.written_anew();
    one.topics.push(topic);
    one.write()
}

/// Writes a file whole: beside it first, then in its place, so a reader never sees half a file.
pub(crate) fn put(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let temp = path.with_extension("part");
    std::fs::write(&temp, bytes).and_then(|()| std::fs::rename(&temp, path)).map_err(|e| format!("{}: {e}", path.display()))
}

/// Brings the issues here and those in the folder to the same: `removed` are the issues taken
/// away here since the last sync.
pub fn sync_issues(folder: &Path, issues: &mut Issues, removed: &[String]) -> Result<Synced, String> {
    let dir = folder.join("issues");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut done = Synced::default();
    for guid in removed {
        put(&dir.join(format!("{guid}.deleted")), b"")?;
        let _ = std::fs::remove_file(dir.join(format!("{guid}.bcf")));
    }
    let mut there: BTreeMap<String, std::path::PathBuf> = BTreeMap::new();
    let mut gone: HashSet<String> = HashSet::new();
    for entry in std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?.flatten() {
        let path = entry.path();
        let Some(guid) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) else { continue };
        match path.extension().and_then(|e| e.to_str()) {
            Some("bcf") => {
                there.insert(guid, path);
            }
            Some("deleted") => {
                gone.insert(guid);
            }
            _ => {}
        }
    }
    // what another removed goes here too
    let before = issues.topics.len();
    issues.topics.retain(|t| !gone.contains(&t.guid));
    done.removed = before - issues.topics.len();
    for (guid, path) in &there {
        if gone.contains(guid) {
            continue;
        }
        let Some(theirs) = std::fs::read(path).ok().and_then(|bytes| Issues::read(&bytes).ok()).filter(|i| i.unread.is_empty()).and_then(|mut i| (!i.topics.is_empty()).then(|| i.topics.remove(0))) else {
            // half written, damaged, or not an issue: the next sync sees it again
            continue;
        };
        match issues.topics.iter_mut().find(|t| &t.guid == guid) {
            None => {
                issues.topics.push(theirs);
                done.pulled += 1;
            }
            Some(mine) => {
                // the one changed last stands, with the comments of both
                let lacks = |of: &Topic, from: &Topic| from.comments.iter().any(|c| !of.comments.iter().any(|d| d.guid == c.guid));
                let (from_them, from_me) = (lacks(mine, &theirs), lacks(&theirs, mine));
                let (newer_there, newer_here) = (theirs.newer_than(mine), mine.newer_than(&theirs));
                let other = if newer_there { std::mem::replace(mine, theirs) } else { theirs };
                mine.take_comments(other.comments);
                if newer_there || from_them {
                    done.pulled += 1;
                }
                // the folder gets what it lacks
                if newer_here || from_me {
                    put(path, &file_of(mine)?)?;
                    done.pushed += 1;
                }
            }
        }
    }
    for topic in issues.topics.iter().filter(|t| !there.contains_key(&t.guid)) {
        put(&dir.join(format!("{}.bcf", topic.guid)), &file_of(topic)?)?;
        done.pushed += 1;
    }
    Ok(done)
}

/// A decision on a clash as the folder keeps it.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Shared {
    pub decision: String,
    pub by: String,
    pub date: String,
}

/// Brings the decisions on clashes here and in the folder to the same. `mine` are the clashes
/// here by their lasting key with their decision; `known` is what the folder said at the last
/// sync: a decision that differs from it was made here and goes to the folder, another that
/// differs from the folder's is taken over. Returns the decisions to take over.
pub fn sync_decisions(folder: &Path, mine: &[(String, String)], known: &mut HashMap<String, String>, by: &str, now: &str, done: &mut Synced) -> Result<Vec<(String, String)>, String> {
    let path = folder.join("clashes.json");
    let mut there: BTreeMap<String, Shared> = std::fs::read(&path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
    let mut take = Vec::new();
    let mut changed = false;
    for (key, decision) in mine.iter().filter(|(key, _)| !key.is_empty()) {
        let before = known.get(key).map_or("open", String::as_str);
        let theirs = there.get(key).map_or("open", |s| s.decision.as_str());
        if decision != before {
            if decision != theirs {
                there.insert(key.clone(), Shared { decision: decision.clone(), by: by.to_string(), date: now.to_string() });
                changed = true;
                done.decisions_pushed += 1;
            }
        } else if theirs != decision {
            take.push((key.clone(), theirs.to_string()));
            done.decisions_pulled += 1;
        }
    }
    if changed {
        put(&path, &serde_json::to_vec_pretty(&there).map_err(|e| e.to_string())?)?;
    }
    *known = there.into_iter().map(|(k, s)| (k, s.decision)).collect();
    Ok(take)
}

/// A comment on clashes as the folder keeps it, with the lasting keys of the clashes it is on.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct SharedComment {
    on: BTreeSet<String>,
    #[serde(flatten)]
    said: ClashComment,
}

/// Brings the comments on clashes here and in the folder to the same: `mine` are the clashes here
/// by their lasting key with what was said of them. A comment never changes, so each is a file
/// that one person writes. Returns the comments to take over, by the key of the clash.
pub fn sync_comments(folder: &Path, mine: &[(String, Vec<ClashComment>)], done: &mut Synced) -> Result<Vec<(String, Vec<ClashComment>)>, String> {
    let dir = folder.join("clash-comments");
    let mut there: BTreeMap<String, SharedComment> = BTreeMap::new();
    for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        // (half written, or not a comment: the next sync sees it again)
        if let Some(one) = std::fs::read(&path).ok().and_then(|bytes| serde_json::from_slice::<SharedComment>(&bytes).ok()).filter(|one| !one.said.id.is_empty()) {
            there.insert(one.said.id.clone(), one);
        }
    }
    let mut here: BTreeMap<&str, SharedComment> = BTreeMap::new();
    for (key, comments) in mine.iter().filter(|(key, _)| !key.is_empty()) {
        for said in comments {
            here.entry(&said.id).or_insert_with(|| SharedComment { on: BTreeSet::new(), said: said.clone() }).on.insert(key.clone());
        }
    }
    let mut take: BTreeMap<&str, Vec<ClashComment>> = BTreeMap::new();
    for theirs in there.values() {
        let on = |key: &str| here.get(theirs.said.id.as_str()).is_some_and(|c| c.on.contains(key));
        let lacks: Vec<&str> = mine.iter().map(|(key, _)| key.as_str()).filter(|key| theirs.on.contains(*key) && !on(key)).collect();
        done.comments_pulled += usize::from(!lacks.is_empty());
        for key in lacks {
            take.entry(key).or_default().push(theirs.said.clone());
        }
    }
    let take = take.into_iter().map(|(key, comments)| (key.to_string(), comments)).collect();
    // (its identifier is the name of its file: what is no identifier of ours stays here)
    for (id, mut one) in here.into_iter().filter(|(id, _)| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')) {
        if let Some(theirs) = there.get(id) {
            if one.on.is_subset(&theirs.on) {
                continue;
            }
            // an element modelled anew has another key: the comment is on that clash too
            one.on.extend(theirs.on.iter().cloned());
        }
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        put(&dir.join(format!("{id}.json")), &serde_json::to_vec_pretty(&one).map_err(|e| e.to_string())?)?;
        done.comments_pushed += 1;
    }
    Ok(take)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("o3v-share-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn topic(title: &str, date: &str) -> Topic {
        let mut t = Topic::new(title, "an");
        t.creation_date = date.into();
        t.modified_date = date.into();
        t
    }

    #[test]
    fn two_people_see_each_others_issues_and_the_last_change_stands() {
        let dir = folder("issues");
        let (mut an, mut bo) = (Issues::new(), Issues::new());
        an.topics.push(topic("Leiding door wand", "2026-11-14T09:00:00Z"));
        an.topics.push(topic("Deur te smal", "2026-11-14T09:05:00Z"));
        assert_eq!(sync_issues(&dir, &mut an, &[]).unwrap(), Synced { pushed: 2, ..Synced::default() });
        assert_eq!(sync_issues(&dir, &mut bo, &[]).unwrap(), Synced { pulled: 2, ..Synced::default() });
        assert_eq!(bo.topics.len(), 2);
        // bo closes one and comments; an comments on the same before syncing
        let guid = an.topics[0].guid.clone();
        let theirs = bo.topics.iter_mut().find(|t| t.guid == guid).unwrap();
        theirs.status = "Closed".into();
        theirs.modified_date = "2026-11-14T10:00:00Z".into();
        theirs.comment("Verlegd", "bo", None);
        theirs.comments[0].date = "2026-11-14T10:00:00Z".into();
        an.topics[0].comment("Wie pakt dit op?", "an", None);
        an.topics[0].comments[0].date = "2026-11-14T09:30:00Z".into();
        an.topics[0].modified_date = "2026-11-14T09:30:00Z".into();
        assert_eq!(sync_issues(&dir, &mut bo, &[]).unwrap().pushed, 1);
        let done = sync_issues(&dir, &mut an, &[]).unwrap();
        assert_eq!((done.pulled, an.topics[0].status.as_str(), an.topics[0].comments.len()), (1, "Closed", 2));
        // nothing new: nothing happens
        assert!(sync_issues(&dir, &mut an, &[]).unwrap().pushed <= 1);
        let again = sync_issues(&dir, &mut bo, &[]).unwrap();
        assert_eq!(bo.topics.iter().find(|t| t.guid == guid).unwrap().comments.len(), 2, "{again:?}");
        // an removes the other: it goes at bo's too, and does not come back
        let other = an.topics[1].guid.clone();
        an.topics.retain(|t| t.guid != other);
        sync_issues(&dir, &mut an, std::slice::from_ref(&other)).unwrap();
        assert_eq!(sync_issues(&dir, &mut bo, &[]).unwrap().removed, 1);
        assert_eq!((an.topics.len(), bo.topics.len()), (1, 1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_comment_from_the_folder_is_in_the_file_saved_after_it() {
        let dir = folder("saved");
        let mut an = Issues::new();
        an.topics.push(topic("Leiding door wand", "2026-11-14T09:00:00Z"));
        // both opened the same file of issues
        let file = an.write().unwrap();
        let (mut an, mut bo) = (Issues::read(&file).unwrap(), Issues::read(&file).unwrap());
        bo.topics[0].comment("Verlegd", "bo", None);
        bo.topics[0].modified_date = "2026-11-14T09:00:00Z".into();
        bo.topics[0].comments[0].date = "2026-11-14T09:00:00Z".into();
        sync_issues(&dir, &mut bo, &[]).unwrap();
        assert_eq!(sync_issues(&dir, &mut an, &[]).unwrap().pulled, 1);
        assert_eq!(Issues::read(&an.write().unwrap()).unwrap().topics[0].comments.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_comment_on_clashes_reaches_the_others_on_the_clashes_it_is_on() {
        let dir = folder("comments");
        let said = |id: &str, by: &str, text: &str| ClashComment { id: id.into(), author: by.into(), date: "2026-11-14T09:00:00Z".into(), text: text.into() };
        // an says one thing of two clashes: one file
        let (first, second) = (said("c-1", "an", "Leiding 50 mm omhoog"), said("c-2", "bo", "Akkoord"));
        let mut done = Synced::default();
        let an = [("a|b".to_string(), vec![first.clone()]), ("a|c".to_string(), vec![first.clone()]), ("d|e".to_string(), vec![])];
        assert!(sync_comments(&dir, &an, &mut done).unwrap().is_empty());
        assert_eq!((done.comments_pushed, done.comments_pulled), (1, 0));
        // bo has one of the two clashes, and said something of it
        let mut done = Synced::default();
        let bo = [("a|c".to_string(), vec![second.clone()]), ("d|e".to_string(), vec![])];
        assert_eq!(sync_comments(&dir, &bo, &mut done).unwrap(), [("a|c".to_string(), vec![first.clone()])]);
        assert_eq!((done.comments_pushed, done.comments_pulled), (1, 1));
        // an gets it on that clash alone, and keeps what was there
        let mut done = Synced::default();
        assert_eq!(sync_comments(&dir, &an, &mut done).unwrap(), [("a|c".to_string(), vec![second.clone()])]);
        assert_eq!((done.comments_pushed, done.comments_pulled), (0, 1));
        // with all of it at both, nothing happens
        let mut done = Synced::default();
        assert!(sync_comments(&dir, &[("a|c".to_string(), vec![first, second])], &mut done).unwrap().is_empty());
        assert!(done.nothing());
        // an identifier that is no file name is not written outside the folder
        let mut done = Synced::default();
        sync_comments(&dir, &[("a|b".to_string(), vec![said("../../out", "x", "y")])], &mut done).unwrap();
        assert_eq!(done.comments_pushed, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn decisions_on_clashes_go_both_ways() {
        let dir = folder("decisions");
        let (mut an_known, mut bo_known) = (HashMap::new(), HashMap::new());
        let key = |k: &str, d: &str| (k.to_string(), d.to_string());
        // an accepts the first
        let mut done = Synced::default();
        let take = sync_decisions(&dir, &[key("a|b", "accepted"), key("c|d", "open")], &mut an_known, "an", "2026-11-14T09:00:00Z", &mut done).unwrap();
        assert!(take.is_empty() && done.decisions_pushed == 1);
        // bo has both open: takes the first over, and rejects the second
        let mut done = Synced::default();
        let take = sync_decisions(&dir, &[key("a|b", "open"), key("c|d", "open")], &mut bo_known, "bo", "2026-11-14T09:10:00Z", &mut done).unwrap();
        assert_eq!(take, [key("a|b", "accepted")]);
        let mut done = Synced::default();
        sync_decisions(&dir, &[key("a|b", "accepted"), key("c|d", "rejected")], &mut bo_known, "bo", "2026-11-14T09:20:00Z", &mut done).unwrap();
        assert_eq!(done.decisions_pushed, 1);
        // an takes the second over
        let mut done = Synced::default();
        let take = sync_decisions(&dir, &[key("a|b", "accepted"), key("c|d", "open")], &mut an_known, "an", "2026-11-14T09:30:00Z", &mut done).unwrap();
        assert_eq!((take, done.decisions_pushed), (vec![key("c|d", "rejected")], 0));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
