//! Themes: match system, light, dark, two Monkeytype themes (9009, olivia) and the four Catppuccin flavours.
//! Each theme is a token block in style.css (`:root[data-theme=…]`); this module only switches the attribute,
//! remembers the choice and resolves token colours for the canvas.

use std::cell::RefCell;
use std::collections::HashMap;
use wasm_bindgen::JsCast;

pub struct Theme {
    pub id: &'static str,
    pub label: &'static str,
    pub group: &'static str,
}

pub const THEMES: [Theme; 9] = [
    Theme { id: "system", label: "Match system", group: "" },
    Theme { id: "light", label: "Light", group: "" },
    Theme { id: "dark", label: "Dark", group: "" },
    Theme { id: "9009", label: "9009", group: "Monkeytype" },
    Theme { id: "olivia", label: "Olivia", group: "Monkeytype" },
    Theme { id: "catppuccin-latte", label: "Latte", group: "Catppuccin" },
    Theme { id: "catppuccin-frappe", label: "Frappé", group: "Catppuccin" },
    Theme { id: "catppuccin-macchiato", label: "Macchiato", group: "Catppuccin" },
    Theme { id: "catppuccin-mocha", label: "Mocha", group: "Catppuccin" },
];

pub fn label(id: &str) -> String {
    THEMES.iter().find(|t| t.id == id).map(|t| if t.group.is_empty() { t.label.to_string() } else { format!("{} {}", t.group, t.label) }).unwrap_or_default()
}

pub fn current() -> String {
    let t = crate::store::read(crate::store::THEME_KEY).unwrap_or_default();
    if THEMES.iter().any(|x| x.id == t) {
        t
    } else {
        "system".into()
    }
}

pub fn apply(id: &str) {
    let doc = web_sys::window().unwrap().document().unwrap();
    let root = doc.document_element().unwrap();
    if id == "system" {
        let _ = root.remove_attribute("data-theme");
    } else {
        let _ = root.set_attribute("data-theme", id);
    }
    crate::store::write(crate::store::THEME_KEY, id);
    invalidate();
    // Browser chrome follows the top bar colour.
    let bar = color("--surface");
    if let Ok(list) = doc.query_selector_all("meta[name=theme-color]") {
        for i in 0..list.length() {
            if let Some(m) = list.item(i).and_then(|n| n.dyn_into::<web_sys::Element>().ok()) {
                let _ = m.set_attribute("content", &bar);
                let _ = m.remove_attribute("media");
            }
        }
    }
}

thread_local! {
    static PROBE: RefCell<Option<web_sys::HtmlElement>> = const { RefCell::new(None) };
    static CACHE: RefCell<HashMap<&'static str, String>> = RefCell::new(HashMap::new());
}

/// Forget resolved colours (theme or system scheme changed).
pub fn invalidate() {
    CACHE.with(|c| c.borrow_mut().clear());
}

/// A token's colour as the page resolves it now. Tokens are `light-dark()` pairs or theme overrides, so they are
/// read through a hidden probe element's computed colour; results are cached until the theme changes.
pub fn color(token: &'static str) -> String {
    if let Some(c) = CACHE.with(|c| c.borrow().get(token).cloned()) {
        return c;
    }
    let v = PROBE.with(|p| {
        let mut p = p.borrow_mut();
        let w = web_sys::window().unwrap();
        let doc = w.document().unwrap();
        let el = p.get_or_insert_with(|| {
            let e: web_sys::HtmlElement = doc.create_element("i").unwrap().unchecked_into();
            let _ = e.style().set_property("display", "none");
            let _ = doc.body().unwrap().append_child(&e);
            e
        });
        let _ = el.style().set_property("color", &format!("var({token})"));
        w.get_computed_style(el).ok().flatten().and_then(|s| s.get_property_value("color").ok()).unwrap_or_default()
    });
    CACHE.with(|c| c.borrow_mut().insert(token, v.clone()));
    v
}

pub fn font() -> String {
    let w = web_sys::window().unwrap();
    let body = w.document().unwrap().body().unwrap();
    w.get_computed_style(&body).ok().flatten().and_then(|s| s.get_property_value("font-family").ok()).unwrap_or_else(|| "system-ui".into())
}
