//! F5 clothing filters and manual scene cover.
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, ClientToScreen, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW,
    CreatePen, CreateRoundRectRgn, CreateSolidBrush, DeleteDC, DeleteObject, EndPaint, FillRect,
    GetTextExtentPoint32W, InvalidateRect, RoundRect, SelectObject, SetBkMode, SetPixelV,
    SetTextColor, SetWindowRgn, TextOutW, HDC, PAINTSTRUCT, PS_SOLID, SRCCOPY, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_DOWN, VK_LEFT, VK_RETURN, VK_RIGHT, VK_UP,
};
use windows_sys::Win32::UI::Input::XboxController::{
    XInputGetState, XINPUT_GAMEPAD_A, XINPUT_GAMEPAD_DPAD_DOWN, XINPUT_GAMEPAD_DPAD_LEFT,
    XINPUT_GAMEPAD_DPAD_RIGHT, XINPUT_GAMEPAD_DPAD_UP, XINPUT_GAMEPAD_RIGHT_SHOULDER, XINPUT_STATE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, EnumWindows, GetClientRect,
    GetForegroundWindow, GetWindowThreadProcessId, IsWindowVisible, MsgWaitForMultipleObjects,
    PeekMessageW, RegisterClassW, SetLayeredWindowAttributes, SetWindowPos, ShowWindow,
    TranslateMessage, HWND_TOPMOST, LWA_ALPHA, MSG, PM_REMOVE, QS_ALLINPUT, SWP_NOACTIVATE,
    SWP_SHOWWINDOW, SW_HIDE, WM_PAINT, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::settings;

static OPEN: AtomicBool = AtomicBool::new(false);
/// The place in the main screen's items.
static ROW: AtomicUsize = AtomicUsize::new(0);
static OVERLAY: AtomicUsize = AtomicUsize::new(0);
/// Whether the menu was last driven with the pad: the key hints then name the pad's buttons.
static PAD: AtomicBool = AtomicBool::new(false);

pub fn is_open() -> bool {
    OPEN.load(Relaxed)
}

const PAGE: u32 = rgb(0x14, 0x14, 0x15);
const CARD: u32 = rgb(0x19, 0x19, 0x1B);
const RAISED: u32 = rgb(0x23, 0x23, 0x25);
/// The primary text at 8% over the page, and a raised surface's top edge.
const HAIR: u32 = rgb(0x25, 0x25, 0x26);
const SHINE: u32 = rgb(0x30, 0x30, 0x32);
const DOTS: u32 = rgb(0x37, 0x37, 0x39);
const TEXT: u32 = rgb(0xED, 0xED, 0xED);
const SECOND: u32 = rgb(0xA1, 0xA1, 0xA6);
const MUTED: u32 = rgb(0x85, 0x85, 0x8B);
const ACCENT: u32 = rgb(0xE0, 0x38, 0x7F);

// The measures, all on a 4 px grid.
const WIDTH: i32 = 560;
const HEAD_H: i32 = 48;
const EDGE: i32 = 20;
/// A card: 8 px from the window's edge, 4 px of padding, its rows 12 px further in.
const CARD_X: i32 = 8;
const CARD_W: i32 = WIDTH - 2 * CARD_X;
const ITEM_X: i32 = CARD_X + 4;
const ITEM_W: i32 = CARD_W - 8;

const ROW_H: i32 = 32;
const FOOT_H: i32 = 76;
const MOST_HEIGHT: i32 = 752;

const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    r as u32 | (g as u32) << 8 | (b as u32) << 16
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Item {
    Npc,
    Group(usize),
    Rule(usize),
}
const LABELS: [&str; 13] = [
    "Tank tops",
    "Cropped tops",
    "Shorts",
    "Bikinis & swimsuits",
    "Skirts & dresses",
    "Underwear only",
    "Missing top or bottom",
    "Unverified coverage",
    "Tank tops",
    "Shorts",
    "Swim briefs",
    "Underwear only",
    "Missing bottoms",
];
static EXPANDED: AtomicUsize = AtomicUsize::new(2);
fn range(g: usize) -> std::ops::Range<usize> {
    if g == 0 {
        0..8
    } else {
        8..13
    }
}
fn groups() -> Vec<Vec<Item>> {
    let mut rows = vec![vec![Item::Npc]];
    for g in 0..2 {
        let mut group = vec![Item::Group(g)];
        if settings::npc() && EXPANDED.load(Relaxed) == g {
            group.extend(range(g).map(Item::Rule));
        }
        rows.push(group);
    }
    rows
}
fn items() -> Vec<Item> {
    groups().into_iter().flatten().collect()
}
fn layout() -> (Vec<(Item, RECT)>, Vec<RECT>, i32) {
    let mut places = Vec::new();
    let mut cards = Vec::new();
    let mut y = HEAD_H + 8;
    for group in groups() {
        let top = y;
        y += 4;
        for item in group {
            places.push((
                item,
                RECT {
                    left: ITEM_X,
                    top: y,
                    right: ITEM_X + ITEM_W,
                    bottom: y + ROW_H,
                },
            ));
            y += ROW_H;
        }
        y += 4;
        cards.push(RECT {
            left: CARD_X,
            top,
            right: CARD_X + CARD_W,
            bottom: y,
        });
        y += 8;
    }
    (places, cards, y + FOOT_H)
}
fn height() -> i32 {
    layout().2.min(MOST_HEIGHT)
}
fn item_text(item: Item) -> (&'static str, String) {
    let mask = settings::rules();
    match item {
        Item::Npc => (
            "Clothing filter",
            match mask {
                0 => "Off",
                settings::ALL_RULES => "On",
                _ => "On  /  Custom",
            }
            .into(),
        ),
        Item::Group(g) => {
            let n = range(g).filter(|i| mask & (1 << i) != 0).count();
            let open = mask != 0 && EXPANDED.load(Relaxed) == g;
            (
                ["Women", "Men"][g],
                format!(
                    "{} / {} blocked    {}",
                    n,
                    range(g).len(),
                    if open { "-" } else { "+" }
                ),
            )
        }
        Item::Rule(i) => (
            LABELS[i],
            if mask & (1 << i) != 0 {
                "Blocked"
            } else {
                "Allowed"
            }
            .into(),
        ),
    }
}
fn item_help(item: Item) -> String {
    match item {
        Item::Npc => "On blocks all categories. Off allows all. Pause hides the scene.",
        Item::Group(_) if !settings::npc() => {
            "Turn on the clothing filter to edit individual categories."
        }
        Item::Group(_) => "Expand or collapse. Changes save automatically.",
        Item::Rule(2) | Item::Rule(9) => "Includes swim shorts.",
        Item::Rule(4) => "Includes long styles when the hem length is unknown.",
        Item::Rule(7) => "Includes garments with uncertain sleeve, waist or knee coverage.",
        Item::Rule(_) => "One blocked item rules out an outfit. Changes save automatically.",
    }
    .into()
}
fn change(item: Item) {
    match item {
        Item::Npc => {
            settings::toggle_npc();
            EXPANDED.store(2, Relaxed);
        }
        Item::Group(g) => {
            if settings::npc() {
                EXPANDED.store(if EXPANDED.load(Relaxed) == g { 2 } else { g }, Relaxed);
                ROW.store(1 + g, Relaxed);
            }
        }
        Item::Rule(i) => {
            settings::toggle_rule(i);
            if !settings::npc() {
                ROW.store(0, Relaxed);
                EXPANDED.store(2, Relaxed);
            }
        }
    }
}
/// Where text sits in the width given to it.
#[derive(Clone, Copy, PartialEq)]
enum At {
    Left,
    Right,
    Middle,
}

/// What the menu is drawn with: the place to draw, and its fonts. Segoe UI throughout; the two
/// names in Bahnschrift, which ships with Windows 10 and later (without it Windows picks its own).
struct Draw {
    dc: HDC,
    name: *mut core::ffi::c_void,
    normal: *mut core::ffi::c_void,
    note: *mut core::ffi::c_void,
    small: *mut core::ffi::c_void,
    key: *mut core::ffi::c_void,
}

impl Draw {
    fn fill(&self, r: RECT, color: u32) {
        // SAFETY: plain drawing on the window's own DC, between BeginPaint and EndPaint.
        unsafe {
            let b = CreateSolidBrush(color);
            FillRect(self.dc, &r, b);
            DeleteObject(b);
        }
    }

    /// A rectangle with round corners, filled, with an edge of one pixel if one is given.
    fn round(&self, r: RECT, radius: i32, color: u32, edge: Option<u32>) {
        // SAFETY: as above; the brush and pen are ours and put back before they are deleted.
        unsafe {
            let (brush, pen) = (
                CreateSolidBrush(color),
                CreatePen(PS_SOLID, 1, edge.unwrap_or(color)),
            );
            let (b0, p0) = (SelectObject(self.dc, brush), SelectObject(self.dc, pen));
            RoundRect(
                self.dc,
                r.left,
                r.top,
                r.right,
                r.bottom,
                radius * 2,
                radius * 2,
            );
            SelectObject(self.dc, b0);
            SelectObject(self.dc, p0);
            DeleteObject(brush);
            DeleteObject(pen);
        }
    }

    fn size(&self, s: &str, font: *mut core::ffi::c_void) -> (i32, i32) {
        let w = wide(s);
        let mut size = SIZE { cx: 0, cy: 0 };
        // SAFETY: as above.
        unsafe {
            SelectObject(self.dc, font);
            GetTextExtentPoint32W(self.dc, w.as_ptr(), w.len() as i32, &mut size);
        }
        (size.cx, size.cy)
    }

    /// Text in the middle of a box's height, at its left, its right or its middle. Returns the
    /// text's width.
    fn text(&self, r: RECT, at: At, s: &str, color: u32, font: *mut core::ffi::c_void) -> i32 {
        let (cx, cy) = self.size(s, font);
        let x = match at {
            At::Left => r.left,
            At::Right => r.right - cx,
            At::Middle => r.left + (r.right - r.left - cx) / 2,
        };
        let w = wide(s);
        // SAFETY: as above.
        unsafe {
            SetTextColor(self.dc, color);
            TextOutW(
                self.dc,
                x,
                r.top + (r.bottom - r.top - cy) / 2,
                w.as_ptr(),
                w.len() as i32,
            );
        }
        cx
    }

    /// The place chosen: a raised surface with a lighter top edge, and the accent's tick.
    fn chosen(&self, r: RECT) {
        self.round(r, 4, RAISED, None);
        self.fill(
            RECT {
                left: r.left + 3,
                top: r.top,
                right: r.right - 3,
                bottom: r.top + 1,
            },
            SHINE,
        );
        let mid = (r.top + r.bottom) / 2;
        self.fill(
            RECT {
                left: r.left,
                top: mid - 8,
                right: r.left + 2,
                bottom: mid + 8,
            },
            ACCENT,
        );
    }

    fn key_width(&self, label: &str) -> i32 {
        (self.size(label, self.key).0 + 12).max(20)
    }

    /// A keycap with its top left at `x`, `y`. Returns the place after it.
    fn keycap(&self, x: i32, y: i32, label: &str) -> i32 {
        let w = self.key_width(label);
        let r = RECT {
            left: x,
            top: y,
            right: x + w,
            bottom: y + 20,
        };
        self.round(r, 4, RAISED, Some(HAIR));
        self.text(r, At::Middle, label, SECOND, self.key);
        x + w
    }

    /// Keycaps and what they do, from `x` on. Returns the place after it, 16 px further.
    fn hint(&self, x: i32, y: i32, keys: &[&str], what: &str) -> i32 {
        let mut x = x;
        for (n, key) in keys.iter().enumerate() {
            x = self.keycap(x + if n == 0 { 0 } else { 2 }, y, key);
        }
        x += 6;
        x + self.text(
            RECT {
                left: x,
                top: y,
                right: WIDTH,
                bottom: y + 20,
            },
            At::Left,
            what,
            MUTED,
            self.small,
        ) + 16
    }

    /// The same, ending at `right`.
    fn hint_right(&self, right: i32, y: i32, keys: &[&str], what: &str) {
        let width: i32 = keys.iter().map(|k| self.key_width(k)).sum::<i32>()
            + 2 * (keys.len() as i32 - 1)
            + 6
            + self.size(what, self.small).0;
        self.hint(right - width, y, keys, what);
    }

    /// A row: its name at the left, what it is set to at the right, dots between; chosen, with
    /// the steps at either side of what it is set to.
    fn row(&self, r: RECT, name: &str, value: &str, here: bool) {
        if here {
            self.chosen(r);
        }
        let inner = RECT {
            left: r.left + 12,
            top: r.top,
            right: r.right - 12,
            bottom: r.bottom,
        };
        let left = inner.left
            + self.text(
                inner,
                At::Left,
                name,
                if here { TEXT } else { SECOND },
                self.normal,
            );
        let mut right = inner.right;
        if here {
            right -= self.text(
                RECT { right, ..inner },
                At::Right,
                "\u{203A}",
                MUTED,
                self.normal,
            ) + 8;
        }
        right -= self.text(
            RECT { right, ..inner },
            At::Right,
            value,
            if here { TEXT } else { SECOND },
            self.normal,
        );
        if here {
            right -= self.text(
                RECT {
                    right: right - 8,
                    ..inner
                },
                At::Right,
                "\u{2039}",
                MUTED,
                self.normal,
            ) + 8;
        }
        let y = (r.top + r.bottom) / 2 + 4;
        let mut x = left + 12;
        while x < right - 12 {
            // SAFETY: as above.
            unsafe { SetPixelV(self.dc, x, y, DOTS) };
            x += 3;
        }
    }
}

unsafe fn paint(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = unsafe { std::mem::zeroed() };
    let screen = unsafe { BeginPaint(hwnd, &mut ps) };
    // Drawn into a picture of our own and put on the window in one piece. Drawn straight onto the
    // window, each repaint (twice a second, and at every key) showed for a moment with only its
    // ground and cards on it: a slight flicker, seen with the redrawn menu on 2026-12-07.
    let dc = unsafe { CreateCompatibleDC(screen) };
    let picture = unsafe { CreateCompatibleBitmap(screen, WIDTH, MOST_HEIGHT) };
    let before = unsafe { SelectObject(dc, picture) };
    let font = |face: &str, size: i32, weight: i32| {
        let face = wide(&format!("{face}\0"));
        // SAFETY: a font of our own, deleted at the end of this routine. A height below zero is
        // the size of the letters in pixels.
        unsafe {
            CreateFontW(
                -size,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                0,
                0,
                0,
                5,
                0,
                face.as_ptr(),
            )
        }
    };
    let d = Draw {
        dc,
        name: font("Bahnschrift SemiCondensed", 28, 600),
        normal: font("Segoe UI", 14, 400),
        note: font("Segoe UI", 13, 400),
        small: font("Segoe UI", 12, 400),
        key: font("Segoe UI", 11, 400),
    };
    let title = font("Segoe UI", 14, 600);
    unsafe { SetBkMode(dc, TRANSPARENT as i32) };
    let pad = PAD.load(Relaxed);
    let h = height();
    d.fill(
        RECT {
            left: 0,
            top: 0,
            right: WIDTH,
            bottom: MOST_HEIGHT,
        },
        PAGE,
    );
    d.round(
        RECT {
            left: 0,
            top: 0,
            right: WIDTH,
            bottom: h,
        },
        16,
        PAGE,
        Some(HAIR),
    );
    d.fill(
        RECT {
            left: 1,
            top: HEAD_H - 1,
            right: WIDTH - 1,
            bottom: HEAD_H,
        },
        HAIR,
    );
    let head = RECT {
        left: EDGE,
        top: 0,
        right: WIDTH - EDGE,
        bottom: HEAD_H,
    };

    {
        let (places, cards, _) = layout();
        d.text(head, At::Left, "NPC Clothing", TEXT, title);
        if pad {
            d.hint_right(WIDTH - EDGE, 14, &["RB", "\u{2192}"], "Close");
        } else {
            d.hint_right(
                WIDTH - EDGE,
                14,
                &[settings::menu_key_name().as_str()],
                "Close",
            );
        }
        for card in &cards {
            d.round(*card, 8, CARD, None);
        }
        let at = ROW.load(Relaxed).min(places.len() - 1);
        for (n, (item, r)) in places.iter().enumerate() {
            let here = n == at;
            let (name, value) = item_text(*item);
            let mut rect = *r;
            if matches!(item, Item::Rule(_)) {
                rect.left += 18;
            }
            d.row(rect, name, &value, here);
        }
        let top = places.last().map_or(HEAD_H, |p| p.1.bottom) + 4 + 8;
        d.text(
            RECT {
                left: EDGE,
                top,
                right: WIDTH - EDGE,
                bottom: top + 20,
            },
            At::Left,
            &item_help(places[at].0),
            SECOND,
            d.note,
        );
        let y = top + 32;
        let mut x = EDGE;
        x = d.hint(
            x,
            y,
            &if pad {
                vec!["D-pad"]
            } else {
                vec!["\u{2191}", "\u{2193}"]
            },
            "Move",
        );

        d.hint(x, y, &[if pad { "A" } else { "Enter" }], "Change");
    }
    unsafe {
        for f in [d.name, d.normal, d.note, d.small, d.key, title] {
            DeleteObject(f);
        }
        BitBlt(screen, 0, 0, WIDTH, MOST_HEIGHT, dc, 0, 0, SRCCOPY);
        SelectObject(dc, before);
        DeleteObject(picture);
        DeleteDC(dc);
        EndPaint(hwnd, &ps);
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_PAINT {
        unsafe { paint(hwnd) };
        return 0;
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

// Opaque, click-through scene cover. The game keeps receiving input and audio.
static COVER: AtomicUsize = AtomicUsize::new(0);
fn new_cover() -> HWND {
    use windows_sys::Win32::Graphics::Gdi::{GetStockObject, BLACK_BRUSH};
    let name = wide("NpcSceneCover\0");
    unsafe {
        let cls = WNDCLASSW {
            lpfnWndProc: Some(DefWindowProcW),
            hInstance: GetModuleHandleW(std::ptr::null()),
            lpszClassName: name.as_ptr(),
            hbrBackground: GetStockObject(BLACK_BRUSH),
            ..std::mem::zeroed()
        };
        RegisterClassW(&cls);
        let handle = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            name.as_ptr(),
            name.as_ptr(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            cls.hInstance,
            std::ptr::null(),
        );
        if !handle.is_null() {
            SetLayeredWindowAttributes(handle, 0, 255, LWA_ALPHA);
            COVER.store(handle as usize, Relaxed);
        }
        handle
    }
}
fn position_cover(cover: HWND, active: bool) -> bool {
    if cover.is_null() {
        return false;
    }
    unsafe {
        if active {
            let game = game_window();
            let mut rect: RECT = std::mem::zeroed();
            let mut origin = POINT { x: 0, y: 0 };
            if !game.is_null()
                && GetClientRect(game, &mut rect) != 0
                && rect.right > 0
                && rect.bottom > 0
                && ClientToScreen(game, &mut origin) != 0
            {
                return SetWindowPos(
                    cover,
                    HWND_TOPMOST,
                    origin.x,
                    origin.y,
                    rect.right,
                    rect.bottom,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                ) != 0;
            }
        }
        ShowWindow(cover, SW_HIDE);
    }
    false
}
fn game_window() -> HWND {
    struct Find {
        pid: u32,
        ours: usize,
        best: HWND,
        area: i64,
    }
    unsafe extern "system" fn each(hwnd: HWND, lparam: LPARAM) -> i32 {
        let f = unsafe { &mut *(lparam as *mut Find) };
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if pid == f.pid
            && hwnd as usize != f.ours
            && hwnd as usize != COVER.load(Relaxed)
            && unsafe { IsWindowVisible(hwnd) } != 0
        {
            let mut r: RECT = unsafe { std::mem::zeroed() };
            unsafe { GetClientRect(hwnd, &mut r) };
            let area = i64::from(r.right - r.left) * i64::from(r.bottom - r.top);
            if area > f.area {
                f.area = area;
                f.best = hwnd;
            }
        }
        1
    }
    let mut f = Find {
        pid: unsafe { GetCurrentProcessId() },
        ours: OVERLAY.load(Relaxed),
        best: std::ptr::null_mut(),
        area: 0,
    };
    unsafe { EnumWindows(Some(each), &mut f as *mut Find as LPARAM) };
    f.best
}

fn foreground_is_ours() -> bool {
    let w = unsafe { GetForegroundWindow() };
    if w.is_null() {
        return false;
    }
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(w, &mut pid) };
    pid == unsafe { GetCurrentProcessId() }
}

/// The menu's thread: makes the window, then every 16 ms reads the keys and the pad.
pub fn run() {
    let class = wide("ProtagonistSwapMenu\0");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(wndproc),
        hInstance: unsafe { GetModuleHandleW(std::ptr::null()) },
        lpszClassName: class.as_ptr(),
        ..unsafe { std::mem::zeroed() }
    };
    unsafe { RegisterClassW(&wc) };
    let title = wide("NPC Clothing\0");
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            0,
            0,
            WIDTH,
            MOST_HEIGHT,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            wc.hInstance,
            std::ptr::null(),
        )
    };
    if hwnd.is_null() {
        crate::log("menu: its window could not be made");
        return;
    }
    OVERLAY.store(hwnd as usize, Relaxed);
    unsafe { SetLayeredWindowAttributes(hwnd, 0, 242, LWA_ALPHA) };
    crate::log(&format!(
        "menu ready: {} (or RB + D-pad Right on an Xbox pad) opens it",
        settings::menu_key_name()
    ));

    let mut keys_before = [false; 6];
    // The cover is only created on first use.
    let mut cover = std::ptr::null_mut::<core::ffi::c_void>();
    let mut cover_key = false;
    let mut covered = false;
    let mut visible_cover = false;
    // How long Up or Down (key or D-pad) has been held, in frames: a held one moves on.
    let mut held: [u32; 2] = [0, 0];
    let mut pad_before: u16 = 0;
    let mut shown = false;
    let mut frame = 0u64;
    // The height the window's round corners were last cut for.
    let mut cut_for = 0;
    loop {
        frame += 1;
        let mut msg: MSG = unsafe { std::mem::zeroed() };
        while unsafe { PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) } != 0 {
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        let front = foreground_is_ours();
        // The keyboard: edges of F5, the arrows and Enter (our own reads, not the hidden ones).
        let vks = [
            settings::menu_key(),
            VK_UP,
            VK_DOWN,
            VK_LEFT,
            VK_RIGHT,
            VK_RETURN,
        ];
        let mut pressed = [false; 6];
        for (i, vk) in vks.iter().enumerate() {
            let down = unsafe { GetAsyncKeyState(i32::from(*vk)) } as u16 & 0x8000 != 0;
            pressed[i] = front && down && !keys_before[i];
            keys_before[i] = down;
        }
        // The first Xbox pad that answers.
        let mut pad: u16 = 0;
        for user in 0..4 {
            let mut st: XINPUT_STATE = unsafe { std::mem::zeroed() };
            if unsafe { XInputGetState(user, &mut st) } == 0 {
                pad = st.Gamepad.wButtons;
                break;
            }
        }
        let pad_new = pad & !pad_before;
        pad_before = pad;
        let pad_on = |b: u16| front && pad_new & b != 0;
        // Up and Down held: after a third of a second, one step every third frame.
        let up_down = [
            unsafe { GetAsyncKeyState(i32::from(VK_UP)) } as u16 & 0x8000 != 0
                || pad & XINPUT_GAMEPAD_DPAD_UP != 0,
            unsafe { GetAsyncKeyState(i32::from(VK_DOWN)) } as u16 & 0x8000 != 0
                || pad & XINPUT_GAMEPAD_DPAD_DOWN != 0,
        ];
        let mut again = [false; 2];
        for i in 0..2 {
            held[i] = if front && up_down[i] { held[i] + 1 } else { 0 };
            again[i] = held[i] > 20 && held[i] % 3 == 0;
        }
        // Pause/Break or Ctrl+End, independent of NPC filtering and the F5 menu.
        let down = |key| (unsafe { GetAsyncKeyState(key) } as u16 & 0x8000) != 0;
        let cover_down = (settings::menu_key() != 0x13 && down(0x13)) || (down(0x11) && down(0x23));
        if front && cover_down && !cover_key {
            covered = !covered;
            if covered && cover.is_null() {
                cover = new_cover();
            }
            if cover.is_null() {
                covered = false;
                crate::log("Scene cover unavailable");
            }
        }
        cover_key = cover_down;
        if (front && covered) != visible_cover || (visible_cover && frame % 8 == 0) {
            visible_cover = position_cover(cover, front && covered);
        }
        let pad_toggle = front
            && pad & XINPUT_GAMEPAD_RIGHT_SHOULDER != 0
            && pad_new & XINPUT_GAMEPAD_DPAD_RIGHT != 0;
        let toggle = pressed[0] || pad_toggle;
        let mut dirty = false;
        // The hints name the keys of what was used last.
        let by_pad = front && pad_new != 0;
        let by_keys = pressed.iter().any(|p| *p);
        if (by_pad || by_keys) && PAD.swap(by_pad, Relaxed) != by_pad {
            dirty = true;
        }
        if toggle {
            let open = !OPEN.load(Relaxed);
            OPEN.store(open, Relaxed);
            dirty = true;
        } else if OPEN.load(Relaxed) {
            let list = items();
            let row = ROW.load(Relaxed).min(list.len() - 1);
            let item = list[row];
            if pressed[1] || pad_on(XINPUT_GAMEPAD_DPAD_UP) || again[0] {
                ROW.store((row + list.len() - 1) % list.len(), Relaxed);
                dirty = true;
            }
            if pressed[2] || pad_on(XINPUT_GAMEPAD_DPAD_DOWN) || again[1] {
                ROW.store((row + 1) % list.len(), Relaxed);
                dirty = true;
            }
            if pressed[3]
                || pressed[4]
                || pressed[5]
                || pad_on(XINPUT_GAMEPAD_DPAD_LEFT)
                || pad_on(XINPUT_GAMEPAD_DPAD_RIGHT)
                || pad_on(XINPUT_GAMEPAD_A)
            {
                change(item);
                dirty = true;
            }
        }
        // Shown while open and the game is in front; placed over the game window's top left.
        let want = OPEN.load(Relaxed) && front;
        if want {
            let game = game_window();
            let mut p = POINT { x: 40, y: 40 };
            if !game.is_null() {
                unsafe { ClientToScreen(game, &mut p) };
            }
            let h = height();
            if h != cut_for {
                // The window's own shape: round corners, for the height it has now. The region
                // is the window's from here on.
                unsafe {
                    SetWindowRgn(hwnd, CreateRoundRectRgn(0, 0, WIDTH + 1, h + 1, 32, 32), 1)
                };
                cut_for = h;
                dirty = true;
            }
            unsafe {
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    p.x,
                    p.y,
                    WIDTH,
                    h,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                )
            };
            // Also twice a second: what is known of a character (its looks, whether it can be
            // worn) comes in from the game's thread after the choice.
            if dirty || !shown || frame % 30 == 0 {
                unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
            }
        } else if shown {
            unsafe { ShowWindow(hwnd, SW_HIDE) };
        }
        shown = want;
        // Wake early for window messages.
        unsafe { MsgWaitForMultipleObjects(0, std::ptr::null(), 0, 16, QS_ALLINPUT) };
    }
}

#[cfg(test)]
#[test]
#[ignore = "isolated disk and menu test"]
fn menu_roundtrip() {
    let dir = std::env::current_dir()
        .unwrap()
        .join("target")
        .join(format!("prefs-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    crate::SELF_PATH.set(dir.join("test.dll")).unwrap();
    let ini = settings::file().unwrap();
    std::fs::write(
        &ini,
        "mod = on\nnpc_clothing = off\njason = cal\nlucia = mandy\nswap_places = on\n",
    )
    .unwrap();
    settings::reload();
    assert!(!settings::npc());
    assert_eq!(items(), vec![Item::Npc, Item::Group(0), Item::Group(1)]);
    change(Item::Npc);
    let clean = std::fs::read_to_string(&ini).unwrap();
    assert!(!["jason", "lucia", "swap_places", "cal"]
        .iter()
        .any(|s| clean.contains(s)));
    assert_eq!(settings::rules(), settings::ALL_RULES);
    change(Item::Group(0));
    assert!(items().contains(&Item::Rule(7)));
    assert!(!items().contains(&Item::Rule(8)));
    assert!(layout().2 <= MOST_HEIGHT);
    change(Item::Rule(0));
    change(Item::Group(1));
    assert_eq!(items()[ROW.load(Relaxed)], Item::Group(1));
    assert!(items().contains(&Item::Rule(12)));
    change(Item::Rule(9));
    let saved = std::fs::read(&ini).unwrap();
    let expected = settings::ALL_RULES ^ 1 ^ (1 << 9);
    assert_eq!(settings::rules(), expected);
    change(Item::Npc);
    assert_eq!(settings::rules(), 0);
    settings::reload();
    assert!(!settings::npc());
    std::fs::write(&ini, &saved).unwrap();
    settings::reload();
    assert_eq!(settings::rules(), expected);
    assert_eq!(item_text(Item::Rule(0)).1, "Allowed");
    assert_eq!(item_text(Item::Rule(8)).1, "Blocked");
    assert_eq!(item_text(Item::Rule(9)).1, "Allowed");
    assert_eq!(item_text(Item::Rule(2)).1, "Blocked");
}
