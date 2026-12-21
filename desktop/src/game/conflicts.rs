use super::*;
use std::borrow::Cow;

// Keep work bounded even when every package advertises the same key. Process
// identifiers and explicit declarations before the less certain image hints.
const MAX_PEERS: usize = 16;
const MAX_KEYS: usize = 256;
const TOTAL_ALIASES: usize = 32_768;
const MAX_IMAGES: usize = 65_536;
const TOTAL_IMAGES: usize = 262_144;
const IMAGE_BYTES: usize = 16 << 20;

#[derive(Clone, Copy)]
enum Reason<'a> {
    Name,
    Alias(&'a str),
    Exclusive,
    Image(&'a str),
}

#[derive(Default)]
struct Peer<'a> {
    index: usize,
    same_name: bool,
    alias: Option<&'a str>,
    exclusive: bool,
    image: Option<&'a str>,
    count: usize,
}

#[derive(Default)]
struct Notes<'a> {
    peers: Vec<Peer<'a>>,
    more: bool,
    partial: bool,
}

fn link<'a>(notes: &mut [Notes<'a>], a: usize, b: usize, reason: Reason<'a>) {
    if a == b { return; }
    for (i, index) in [(a, b), (b, a)] {
        let row = &mut notes[i];
        let pos = match row.peers.iter().position(|p| p.index == index) {
            Some(pos) => pos,
            None if row.peers.len() >= MAX_PEERS => {
                row.more = true;
                continue;
            }
            None => {
                row.peers.push(Peer { index, ..Peer::default() });
                row.peers.len() - 1
            }
        };
        let peer = &mut row.peers[pos];
        match reason {
            Reason::Name => peer.same_name = true,
            Reason::Alias(key) => { peer.alias.get_or_insert(key); }
            Reason::Exclusive => peer.exclusive = true,
            Reason::Image(path) => {
                peer.image.get_or_insert(path);
                peer.count += 1;
            }
        }
    }
}

fn identifier(s: &str) -> bool {
    s.len() <= 512 && !s.trim().is_empty() && !s.chars().any(char::is_control)
}

// Compare resource keys, not filesystem paths. Preserve case and directories;
// neither identical basenames nor an untrusted traversal imply an overlap.
fn image_key(path: &str) -> Option<Cow<'_, str>> {
    if path.trim().is_empty() || path.starts_with(['/', '\\']) || path.ends_with(['/', '\\'])
        || path.contains([':', '?', '#']) || path.chars().any(char::is_control) {
        return None;
    }
    let mut normalize = path.contains('\\');
    for part in path.split(['/', '\\']) {
        match part {
            ".." => return None,
            "" | "." => normalize = true,
            _ => {}
        }
    }
    if !normalize { return Some(Cow::Borrowed(path)); }
    if path == "." || path.ends_with("/.") || path.ends_with("\\.") { return None; }
    let mut key = String::with_capacity(path.len());
    for part in path.split(['/', '\\']).filter(|s| !s.is_empty() && *s != ".") {
        if !key.is_empty() { key.push('/'); }
        key.push_str(part);
    }
    Some(Cow::Owned(key))
}

fn entries(v: &V) -> &[V] {
    match v {
        V::Array(list) => list,
        V::String(_) | V::Object(_) => std::slice::from_ref(v),
        _ => &[],
    }
}

fn applies(rule: &V, target: &V) -> bool {
    match rule.get("version") {
        None => true,
        Some(V::String(need)) if need.len() <= 96 && need.trim() == "*" => true,
        Some(V::String(need)) if need.len() <= 96 && !need.trim().is_empty() => {
            target["version"].as_str().is_some_and(|got| {
                got.len() <= 96 && got != "?" && (got == need.as_str() || matches_version(got, need) == Some(true))
            })
        }
        _ => false,
    }
}

// The positive-dependency checker can skip these entries as well.
pub(super) fn is_exclusion(dep: &V) -> bool {
    dep["conflict"] == true || dep["isConflict"] == true
        || matches!(dep["type"].as_str(), Some("conflict" | "incompatible"))
}

fn detect<'a>(active: &[(usize, &'a V)], notes: &mut [Notes<'a>]) {
    let mut providers: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut remaining_aliases = TOTAL_ALIASES;
    for (i, &(_, item)) in active.iter().enumerate() {
        let aliases = item["alias"].as_array().map(Vec::as_slice).unwrap_or_default();
        let n = aliases.len().min(MAX_KEYS).min(remaining_aliases);
        remaining_aliases -= n;
        notes[i].partial |= aliases.len() > n;
        for key in std::iter::once(&item["name"]).chain(aliases.iter().take(n)).filter_map(V::as_str) {
            if !identifier(key) { continue; }
            let owners = providers.entry(key).or_default();
            if owners.last() == Some(&i) { continue; }
            for &j in owners.iter().rev().take(MAX_PEERS) {
                let same = item["name"] == key && active[j].1["name"] == key;
                link(notes, i, j, if same { Reason::Name } else { Reason::Alias(key) });
            }
            notes[i].more |= owners.len() > MAX_PEERS;
            owners.push(i);
        }
    }
    for (i, &(_, item)) in active.iter().enumerate() {
        for field in ["conflicts", "conflictInfo", "dependenceInfo"] {
            let rules = entries(&item["_boot"][field]);
            notes[i].partial |= rules.len() > MAX_KEYS;
            for rule in rules.iter().take(MAX_KEYS) {
                if field == "dependenceInfo" && !is_exclusion(rule) { continue; }
                let Some(key) = rule.as_str().or_else(|| rule["modName"].as_str())
                    .or_else(|| rule["name"].as_str()).filter(|s| identifier(s)) else { continue };
                let Some(targets) = providers.get(key) else { continue };
                notes[i].partial |= targets.len() > MAX_PEERS;
                for &j in targets.iter().take(MAX_PEERS) {
                    if i != j && applies(rule, active[j].1) { link(notes, i, j, Reason::Exclusive); }
                }
            }
        }
    }
    drop(providers);

    // Store only a head per distinct key. The linked owner list avoids a heap
    // allocation per unique image; a repeated path within one package is free.
    let mut heads: HashMap<Cow<'_, str>, usize> = HashMap::new();
    let mut owners: Vec<(usize, Option<usize>)> = Vec::new();
    let (mut remaining, mut bytes) = (TOTAL_IMAGES, IMAGE_BYTES);
    for (i, &(_, item)) in active.iter().enumerate() {
        if item["name"] == "GameOriginalImagePack" { continue; }
        let Some(list) = item["_boot"]["imgFileList"].as_array() else { continue };
        let n = list.len().min(MAX_IMAGES).min(remaining);
        notes[i].partial |= n < list.len();
        remaining -= n;
        for entry in &list[..n] {
            let Some(raw) = entry.as_str() else { continue };
            if raw.len() > 1024 || raw.len() > bytes { notes[i].partial = true; continue; }
            bytes -= raw.len();
            let Some(key) = image_key(raw) else { continue };
            let previous = heads.get(&key).copied();
            if previous.is_some_and(|p| owners[p].0 == i) { continue; }
            let mut cursor = previous;
            for _ in 0..MAX_PEERS {
                let Some(p) = cursor else { break };
                let (j, next) = owners[p];
                link(notes, i, j, Reason::Image(raw));
                cursor = next;
            }
            notes[i].more |= cursor.is_some();
            heads.insert(key, owners.len());
            owners.push((i, previous));
        }
    }
}

fn brief(s: &str) -> String {
    let mut chars = s.chars();
    let mut out: String = chars.by_ref().take(72).collect();
    if chars.next().is_some() { out.push('…'); }
    out
}

fn message(peer: &Peer<'_>, other: &V, embedded: bool) -> String {
    let mut label = brief(other["name"].as_str().unwrap_or_default());
    if embedded { label.push_str("（内嵌）"); }
    else if peer.same_name {
        if let Some(file) = other["file"].as_str() { label.push_str(&format!("（{}）", brief(file))); }
    }
    let mut reasons = Vec::new();
    if peer.same_name { reasons.push("同名，建议只保留一个版本".to_owned()); }
    else if let Some(key) = peer.alias {
        reasons.push(format!("别名冲突「{}」，请核对前置模组来源", brief(key)));
    }
    if peer.exclusive { reasons.push("存在互斥声明，建议二选一".to_owned()); }
    if let Some(path) = peer.image {
        reasons.push(format!("声明了 {} 个相同图片路径（如 {}），可能覆盖，请核对加载顺序", peer.count, brief(path)));
    }
    format!("与「{label}」{}", reasons.join("；"))
}

pub(super) fn annotate(items: &mut [V], built: &mut [V]) {
    let embedded = built.len();
    let active: Vec<_> = built.iter().chain(items.iter()).enumerate().filter(|(idx, item)| {
        (*idx < embedded || item["enabled"] == true) && item["valid"] != false
            && item["name"].as_str().is_some_and(identifier)
    }).collect();
    let mut notes: Vec<_> = active.iter().map(|_| Notes::default()).collect();
    detect(&active, &mut notes);
    let mut results = Vec::new();
    for (i, row) in notes.iter().enumerate() {
        let mut messages = Vec::new();
        for peer in &row.peers {
            let (idx, other) = active[peer.index];
            let msg = V::String(message(peer, other, idx < embedded));
            if !messages.contains(&msg) { messages.push(msg); }
        }
        if row.more { messages.push(json!("还有其他冲突未列出，请分批启用模组排查。")); }
        results.push((active[i].0, messages, row.partial));
    }
    for item in built.iter_mut().chain(items.iter_mut()) {
        if let Some(map) = item.as_object_mut() {
            map.remove("_boot");
            map.insert("conflicts".into(), V::Array(Vec::new()));
        }
    }
    for (idx, messages, partial) in results {
        let item = if idx < embedded { &mut built[idx] } else { &mut items[idx - embedded] };
        item["conflicts"] = V::Array(messages);
        if let Some(warnings) = item["warnings"].as_array_mut() {
            let advice = "请先启用匹配版本的前置模组，并将其排在本模组之前。";
            if warnings.iter().filter_map(V::as_str).any(|s| !s.starts_with("GameVersion ") && !s.starts_with("前置未识别：GameVersion ")
                && (s.starts_with("前置未识别：") || s.contains(" 要求 ") && s.contains("，当前 ")))
                && !warnings.iter().any(|s| s == advice) { warnings.push(json!(advice)); }
            if partial { warnings.push(json!("声明过多或过长，冲突检测仅覆盖部分内容。")); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn package(name: &str, boot: V) -> V {
        json!({"name":name,"version":"1.2","alias":[],"enabled":true,"valid":true,"warnings":[],"_boot":boot})
    }

    #[test]
    fn identity_is_symmetric_and_inactive_entries_are_clean() {
        let mut built = [json!({"name":"Base","alias":["Shared"],"_boot":{}})];
        let mut items = [package("Base", json!({})), package("Shared", json!({})),
            package("Skin", json!({})), package("Base", json!({})), package("Base", json!({}))];
        items[2]["alias"] = json!(["Shared", "Shared", "Skin"]);
        items[3]["enabled"] = json!(false);
        items[4]["valid"] = json!(false);
        annotate(&mut items, &mut built);
        assert_eq!(built[0]["conflicts"].as_array().unwrap().len(), 3);
        assert!(items[0]["conflicts"][0].as_str().unwrap().contains("与「Base（内嵌）」同名"));
        assert_eq!(items[2]["conflicts"].as_array().unwrap().len(), 2);
        assert!(items[1]["conflicts"].to_string().contains("Skin"));
        assert!(items[2]["conflicts"].to_string().contains("别名冲突"));
        for item in &items[3..] { assert_eq!(item["conflicts"], json!([])); }
        for item in items.iter().chain(&built) { assert!(item.get("_boot").is_none()); }
    }

    #[test]
    fn explicit_rules_resolve_aliases_and_respect_versions_not_plain_dependencies() {
        let mut items = [package("A", json!({"conflicts":["b", "A"],"conflictInfo":{"modName":"B","version":"^1"},
            "dependenceInfo":[{"modName":"C"},{"modName":"D","type":"conflict"}]})),
            package("B", json!({"conflicts":"A"})), package("C", json!({"conflictInfo":[{"name":"A","version":">=2"}]})),
            package("D", json!({}))];
        items[1]["alias"] = json!(["b"]);
        items[2]["warnings"] = json!(["前置未识别：Loader *"]);
        annotate(&mut items, &mut []);
        assert_eq!(items[0]["conflicts"].as_array().unwrap().len(), 2);
        assert_eq!(items[1]["conflicts"].as_array().unwrap().len(), 1);
        assert!(items[3]["conflicts"][0].as_str().unwrap().contains("「A」存在互斥声明"));
        assert_eq!(items[2]["conflicts"], json!([]));
        assert_eq!(items[2]["warnings"][0], "前置未识别：Loader *");
        assert!(items[2]["warnings"][1].as_str().unwrap().contains("排在本模组之前"));
    }

    #[test]
    fn one_sided_alias_rule_and_image_overlap_share_one_message_per_side() {
        let mut items = [package("Left", json!({"conflictInfo":[{"modName":"Alt","version":">=1.1"}],
            "imgFileList":["img/a.png"]})), package("Right", json!({"imgFileList":["img/a.png"]}))];
        items[1]["alias"] = json!(["Alt"]);
        annotate(&mut items, &mut []);
        for (item, other) in items.iter().zip(["Right", "Left"]) {
            assert_eq!(item["conflicts"].as_array().unwrap().len(), 1);
            let msg = item["conflicts"][0].as_str().unwrap();
            assert!(msg.contains(other) && msg.contains("互斥") && msg.contains("可能覆盖"));
        }
    }

    #[test]
    fn image_overlap_counts_unique_paths_and_excludes_original_pack() {
        let images = json!({"imgFileList":["img/a.png","img/a.png","img/b.png","../x","img/c.png"]});
        let mut built = [package("GameOriginalImagePack", images.clone()), package("Art", images)];
        let mut items = [package("Patch", json!({"imgFileList":["./img/a.png","img\\a.png","img//b.png","../x","img/C.png","else/c.png"]}))];
        annotate(&mut items, &mut built);
        assert_eq!(built[0]["conflicts"], json!([]));
        for item in [&built[1], &items[0]] {
            let msg = item["conflicts"][0].as_str().unwrap();
            assert!(msg.contains("2 个相同图片路径") && msg.contains("可能覆盖"));
        }
    }

    #[test]
    fn dense_groups_are_bounded_and_still_report_late_packages() {
        let mut items: Vec<_> = (0..100).map(|i| package(&format!("P{i}"), json!({"imgFileList":["img/common.png"]}))).collect();
        annotate(&mut items, &mut []);
        for item in items {
            assert!((1..=MAX_PEERS + 1).contains(&item["conflicts"].as_array().unwrap().len()));
        }
    }
}
