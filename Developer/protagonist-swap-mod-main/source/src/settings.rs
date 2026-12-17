//! Saved clothing preferences. Unknown keys, including old swaps, are ignored.
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
        Mutex,
    },
};
/// Alpha 2.2: the key that opens and closes the menu (`menu_key` in the file: F1 to F12, or a
/// Windows virtual-key code like 0x77). F5 unless the file says otherwise.
static MENU_KEY: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(0x74);

pub fn menu_key() -> u16 {
    MENU_KEY.load(Relaxed)
}

/// Named keys besides F1-F12, A-Z, 0-9 and Numpad0-9.
const KEY_NAMES: [(u16, &str); 13] = [
    (0x2D, "Insert"),
    (0x2E, "Delete"),
    (0x24, "Home"),
    (0x23, "End"),
    (0x21, "PageUp"),
    (0x22, "PageDown"),
    (0x13, "Pause"),
    (0x91, "ScrollLock"),
    (0x09, "Tab"),
    (0x08, "Backspace"),
    (0xC0, "Tilde"),
    (0x6A, "NumpadMultiply"),
    (0x6D, "NumpadMinus"),
];

/// A key's name for the menu and the file: "F8", "Insert", "M", "Numpad5", or the code as "0x77".
pub fn key_name(k: u16) -> String {
    match k {
        0x70..=0x7B => format!("F{}", k - 0x6F),
        0x41..=0x5A | 0x30..=0x39 => (k as u8 as char).to_string(),
        0x60..=0x69 => format!("Numpad{}", k - 0x60),
        _ => KEY_NAMES
            .iter()
            .find(|n| n.0 == k)
            .map_or_else(|| format!("{k:#04x}"), |n| n.1.to_string()),
    }
}

pub fn menu_key_name() -> String {
    key_name(menu_key())
}

/// Whether a key may open the menu: not the keys the menu itself uses (arrows, Enter, Escape),
/// not mouse buttons, Shift, Ctrl, Alt or the Windows keys.
pub fn key_allowed(k: u16) -> bool {
    (0x08..=0xFE).contains(&k)
        && !matches!(k, 0x0D | 0x1B | 0x25..=0x28 | 0x10..=0x12 | 0xA0..=0xA5 | 0x5B | 0x5C)
}

fn parse_menu_key(v: &str) -> Option<u16> {
    let v = v.trim();
    let k = if let Some(hex) = v.strip_prefix("0x").or_else(|| v.strip_prefix("0X")) {
        u16::from_str_radix(hex, 16).ok()?
    } else {
        (0x08..=0xFEu16).find(|k| key_name(*k).eq_ignore_ascii_case(v))?
    };
    key_allowed(k).then_some(k)
}

#[cfg(feature = "field-study")]
pub const MANDY_OPTIONS: [&str; 3] = ["off", "track", "hoodie"];
#[cfg(feature = "field-study")]
static MANDY: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "field-study")]
pub fn mandy_index() -> usize {
    MANDY.load(Relaxed)
}
static STORY: AtomicBool = AtomicBool::new(true);
pub fn story() -> bool {
    STORY.load(Relaxed)
}
pub const ALL_RULES: usize = 0x1fff;
pub const BASE_RULES: usize = 0x1cff;
static BLOCK: AtomicUsize = AtomicUsize::new(BASE_RULES);
pub fn rules() -> usize {
    BLOCK.load(Relaxed)
}
pub fn npc() -> bool {
    rules() != 0
}
pub fn toggle_npc() {
    let _held = FILE.lock().unwrap_or_else(|e| e.into_inner());
    BLOCK.store(if npc() { 0 } else { ALL_RULES }, Relaxed);
    save();
}
pub fn toggle_rule(i: usize) {
    let _held = FILE.lock().unwrap_or_else(|e| e.into_inner());
    if npc() && i < 13 {
        BLOCK.fetch_xor(1 << i, Relaxed);
        save();
    }
}
fn read_rules(text: &str) -> usize {
    let mut enabled = false;
    let mut mask = ALL_RULES;
    for line in text.lines() {
        if let Some((k, v)) = line.split(';').next().unwrap_or("").split_once('=') {
            let v = v.trim();
            match k.trim().to_ascii_lowercase().as_str() {
                "npc_clothing" => enabled = v.eq_ignore_ascii_case("on") || v == "1",
                "blocked_categories" => {
                    mask = usize::from_str_radix(v, 16).unwrap_or(ALL_RULES) & ALL_RULES
                }
                _ => {}
            }
        }
    }
    if enabled {
        mask
    } else {
        0
    }
}
fn rule_text(mask: usize) -> String {
    format!(
        "npc_clothing = {}\r\nblocked_categories = {mask:04x}",
        if mask == 0 { "off" } else { "on" }
    )
}
#[test]
fn saved_preferences() {
    for mask in 0..=ALL_RULES {
        assert_eq!(read_rules(&rule_text(mask)), mask);
    }
    assert_eq!(read_rules("npc_clothing = on"), ALL_RULES);
    assert_eq!(
        read_rules("npc_clothing = off\nblocked_categories = 1fff"),
        0
    );
}
static RESTORE: AtomicBool = AtomicBool::new(false);
static FILE: Mutex<()> = Mutex::new(());
pub fn restore() -> bool {
    RESTORE.load(Relaxed)
}
pub fn file() -> Option<PathBuf> {
    crate::SELF_PATH
        .get()
        .map(|p| p.with_file_name("protagonist-swap.ini"))
}

fn text_now() -> String {
    format!("; NPC Clothing | Pause toggles scene cover.\r\nmod = {}\r\n{}\r\nstory_outfits = {}\r\nmenu_key = {}\r\n",
 if restore(){"off"}else{"on"}, rule_text(rules()),if story(){"on"}else{"off"},menu_key_name())
}
fn summary() -> String {
    format!(
        "NPC clothing {} categories={:04x} story={} key={}",
        if restore() { "disabled" } else { "active" },
        rules(),
        story(),
        menu_key_name()
    )
}
pub fn reload() -> Option<String> {
    let _held = FILE.lock().unwrap_or_else(|e| e.into_inner());
    let path = file()?;
    if !path.exists() {
        let _ = std::fs::write(&path, text_now());
    }
    let text = std::fs::read_to_string(&path).ok()?;
    let before = summary();
    BLOCK.store(read_rules(&text), Relaxed);
    for line in text.lines() {
        let line = line.split(';').next().unwrap_or("").trim();
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let (k, v) = (k.trim().to_ascii_lowercase(), v.trim().to_ascii_lowercase());

        match k.as_str() {
            #[cfg(feature = "field-study")]
            "mandy_outfit" => MANDY.store(
                MANDY_OPTIONS.iter().position(|id| *id == v).unwrap_or(0),
                Relaxed,
            ),
            "story_outfits" => STORY.store(matches!(v.as_str(), "on" | "1"), Relaxed),
            "mod" => RESTORE.store(matches!(v.as_str(), "off" | "0"), Relaxed),
            "menu_key" => MENU_KEY.store(parse_menu_key(&v).unwrap_or(0x74), Relaxed),

            _ => {}
        }
    }
    let after = summary();
    (after != before).then_some(after)
}
fn save() {
    let Some(path) = file() else { return };
    let tmp = path.with_extension("ini.new");
    if let Err(err) = std::fs::write(&tmp, text_now()).and_then(|_| std::fs::rename(&tmp, &path)) {
        crate::log(&format!("Could not save clothing settings: {err}"));
    }
}
