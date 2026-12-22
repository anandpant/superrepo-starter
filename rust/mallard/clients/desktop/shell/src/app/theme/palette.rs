use gpui_kit::component::{ThemeConfig, ThemeSet};
use serde_json::{Value, json};

pub struct Palette {
    pub name: &'static str,
    pub dark: bool,
    pub surface: &'static str,
    pub panel: &'static str,
    pub sidebar: &'static str,
    pub text: &'static str,
    pub text_muted: &'static str,
    pub line: &'static str,
    pub edge: &'static str,
    pub selection: &'static str,
    pub accent: &'static str,
    pub accent_hover: &'static str,
    pub accent_pressed: &'static str,
    pub on_accent: &'static str,
    pub hover: &'static str,
    pub pressed: &'static str,
    pub focus: &'static str,
    pub keyword: &'static str,
    pub function: &'static str,
    pub string: &'static str,
    pub number: &'static str,
    pub danger: &'static str,
    pub warning: &'static str,
    pub success: &'static str,
}

pub const LIGHT: Palette = Palette {
    name: "Mallard Light",
    dark: false,
    surface: "#ffffff",
    panel: "#f4f5f7",
    sidebar: "#eeeff2",
    text: "#22262c",
    text_muted: "#555c66",
    line: "#d3d6db",
    edge: "#767c85",
    selection: "#dceafb",
    accent: "#215b99",
    accent_hover: "#3c6fa5",
    accent_pressed: "#1d4f85",
    on_accent: "#ffffff",
    hover: "#e4e6ea",
    pressed: "#c9ccd1",
    focus: "#216eb6",
    keyword: "#783f93",
    function: "#136b66",
    string: "#8a4b0f",
    number: "#215b99",
    danger: "#b42318",
    warning: "#8a5a00",
    success: "#1a7037",
};

pub const DARK: Palette = Palette {
    name: "Mallard Dark",
    dark: true,
    surface: "#1f2125",
    panel: "#292b30",
    sidebar: "#2c2e34",
    text: "#eceef1",
    text_muted: "#bfc3c9",
    line: "#46494f",
    edge: "#8c9098",
    selection: "#33465a",
    accent: "#a6cffa",
    accent_hover: "#95bbe4",
    accent_pressed: "#90b4d9",
    on_accent: "#142c44",
    hover: "#3a3d43",
    pressed: "#33363c",
    focus: "#9ccdff",
    keyword: "#e5b9ef",
    function: "#8ad4bd",
    string: "#f2c48d",
    number: "#a6cffa",
    danger: "#ffaba3",
    warning: "#f2cc60",
    success: "#86dca6",
};

pub fn themes() -> (ThemeConfig, ThemeConfig) {
    let set: ThemeSet = serde_json::from_value(json!({
        "name": "Mallard",
        "themes": [LIGHT.config(), DARK.config()],
    }))
    .expect("Mallard's themes match gpui-kit's schema");
    let mut themes = set.themes.into_iter();
    let light = themes.next().expect("light theme");
    let dark = themes.next().expect("dark theme");
    (light, dark)
}

impl Palette {
    fn config(&self) -> Value {
        let p = self;
        let stripe = mix(p.panel, p.surface, 0.55);
        let colors: serde_json::Map<String, Value> = [
            ("background", json!(p.surface)),
            ("foreground", json!(p.text)),
            ("border", json!(p.line)),
            ("input.border", json!(p.edge)),
            ("caret", json!(p.text)),
            ("ring", json!(p.focus)),
            ("selection.background", json!(p.accent)),
            (
                "overlay",
                json!(if p.dark { "#00000040" } else { "#0000001a" }),
            ),
            ("window.border", json!(p.edge)),
            ("muted.background", json!(p.panel)),
            ("muted.foreground", json!(p.text_muted)),
            ("accent.background", json!(p.hover)),
            ("accent.foreground", json!(p.text)),
            ("button.background", json!(p.surface)),
            ("button.foreground", json!(p.text)),
            ("button.hover.background", json!(p.hover)),
            ("button.active.background", json!(p.pressed)),
            ("primary.background", json!(p.accent)),
            ("primary.foreground", json!(p.on_accent)),
            ("primary.hover.background", json!(p.accent_hover)),
            ("primary.active.background", json!(p.accent_pressed)),
            ("button.primary.background", json!(p.accent)),
            ("button.primary.foreground", json!(p.on_accent)),
            ("button.primary.hover.background", json!(p.accent_hover)),
            ("button.primary.active.background", json!(p.accent_pressed)),
            ("secondary.background", json!(p.panel)),
            ("secondary.foreground", json!(p.text)),
            ("secondary.hover.background", json!(p.hover)),
            ("secondary.active.background", json!(p.pressed)),
            ("button.secondary.background", json!(p.surface)),
            ("button.secondary.foreground", json!(p.text)),
            ("button.secondary.hover.background", json!(p.hover)),
            ("button.secondary.active.background", json!(p.pressed)),
            ("danger.background", json!(p.danger)),
            ("danger.foreground", json!(p.surface)),
            ("danger.hover.background", json!(p.danger)),
            ("danger.active.background", json!(p.danger)),
            ("button.danger.background", json!(p.surface)),
            ("button.danger.foreground", json!(p.danger)),
            ("button.danger.hover.background", json!(p.hover)),
            ("button.danger.active.background", json!(p.pressed)),
            ("warning.background", json!(p.warning)),
            ("warning.foreground", json!(p.surface)),
            ("warning.hover.background", json!(p.warning)),
            ("warning.active.background", json!(p.warning)),
            ("button.warning.background", json!(p.surface)),
            ("button.warning.foreground", json!(p.warning)),
            ("button.warning.hover.background", json!(p.hover)),
            ("button.warning.active.background", json!(p.pressed)),
            ("success.background", json!(p.success)),
            ("success.foreground", json!(p.surface)),
            ("success.hover.background", json!(p.success)),
            ("success.active.background", json!(p.success)),
            ("button.success.background", json!(p.surface)),
            ("button.success.foreground", json!(p.success)),
            ("button.success.hover.background", json!(p.hover)),
            ("button.success.active.background", json!(p.pressed)),
            ("info.background", json!(p.accent)),
            ("info.foreground", json!(p.on_accent)),
            ("info.hover.background", json!(p.accent_hover)),
            ("info.active.background", json!(p.accent_pressed)),
            ("button.info.background", json!(p.surface)),
            ("button.info.foreground", json!(p.accent)),
            ("button.info.hover.background", json!(p.hover)),
            ("button.info.active.background", json!(p.pressed)),
            ("link", json!(p.accent)),
            ("link.hover", json!(p.accent)),
            ("link.active", json!(p.accent)),
            ("list.background", json!("#00000000")),
            ("list.even.background", json!("#00000000")),
            ("list.head.background", json!("#00000000")),
            ("list.hover.background", json!(p.hover)),
            ("list.active.background", json!(format!("{}33", p.accent))),
            ("list.active.border", json!(p.accent)),
            ("list.highlight.foreground", json!(p.accent)),
            ("table.background", json!(p.surface)),
            ("table.even.background", json!(stripe)),
            ("table.head.background", json!(p.panel)),
            ("table.head.foreground", json!(p.text)),
            ("table.foot.background", json!(p.panel)),
            ("table.foot.foreground", json!(p.text_muted)),
            ("table.hover.background", json!(p.hover)),
            ("table.active.background", json!(format!("{}33", p.accent))),
            ("table.active.border", json!(p.accent)),
            ("table.row.border", json!(p.line)),
            ("tab.background", json!("#00000000")),
            ("tab.foreground", json!(p.text)),
            ("tab.active.background", json!(p.surface)),
            ("tab.active.foreground", json!(p.accent)),
            ("tab_bar.background", json!(p.panel)),
            ("tab_bar.segmented.background", json!(p.panel)),
            ("sidebar.background", json!(p.sidebar)),
            ("sidebar.foreground", json!(p.text)),
            ("sidebar.border", json!(p.line)),
            ("sidebar.accent.background", json!(p.selection)),
            ("sidebar.accent.foreground", json!(p.text)),
            ("sidebar.primary.background", json!(p.accent)),
            ("sidebar.primary.foreground", json!(p.on_accent)),
            ("title_bar.background", json!(p.panel)),
            ("title_bar.border", json!(p.line)),
            ("status_bar.background", json!(p.panel)),
            ("status_bar.border", json!(p.edge)),
            ("popover.background", json!(p.surface)),
            ("popover.foreground", json!(p.text)),
            ("accordion.background", json!(p.surface)),
            ("group_box.background", json!(p.panel)),
            ("group_box.foreground", json!(p.text)),
            ("description_list.label.background", json!(p.panel)),
            ("description_list.label.foreground", json!(p.text_muted)),
            ("skeleton.background", json!(p.panel)),
            ("switch.background", json!(p.edge)),
            ("switch.thumb.background", json!(p.surface)),
            ("slider.background", json!(p.accent)),
            ("slider.thumb.background", json!(p.surface)),
            ("progress.bar.background", json!(p.accent)),
            ("drag.border", json!(p.accent)),
            ("drop_target.background", json!(format!("{}33", p.accent))),
            ("scrollbar.background", json!("#00000000")),
            ("scrollbar.thumb.background", json!(format!("{}b3", p.edge))),
            ("scrollbar.thumb.hover.background", json!(p.edge)),
            ("base.red", json!(p.danger)),
            ("base.red.light", json!(p.danger)),
            ("base.green", json!(p.success)),
            ("base.green.light", json!(p.success)),
            ("base.blue", json!(p.accent)),
            ("base.blue.light", json!(p.accent)),
            ("base.yellow", json!(p.warning)),
            ("base.yellow.light", json!(p.warning)),
            ("base.magenta", json!(p.keyword)),
            ("base.magenta.light", json!(p.keyword)),
            ("base.cyan", json!(p.function)),
            ("base.cyan.light", json!(p.function)),
        ]
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect();
        let colored = |color: &str| json!({ "color": color });
        let highlight = json!({
            "editor.background": p.surface,
            "editor.foreground": p.text,
            "editor.active_line.background": p.panel,
            "editor.line_number": p.text_muted,
            "editor.active_line_number": p.text,
            "editor.invisible": format!("{}66", p.text_muted),
            "syntax": {
                "keyword": { "color": p.keyword, "font_weight": 600 },
                "function": colored(p.function),
                "string": colored(p.string),
                "string.escape": colored(p.string),
                "number": colored(p.number),
                "boolean": colored(p.number),
                "constant": colored(p.number),
                "comment": { "color": p.text_muted, "font_style": "italic" },
                "comment.doc": { "color": p.text_muted, "font_style": "italic" },
                "type": colored(p.keyword),
                "operator": colored(p.text),
                "punctuation": colored(p.text_muted),
                "property": colored(p.text),
                "variable": colored(p.text),
                "variable.special": colored(p.accent),
                "title": { "color": p.text, "font_weight": 600 },
                "emphasis": { "font_style": "italic" },
                "emphasis.strong": { "font_weight": 700 },
                "link_text": colored(p.accent),
                "link_uri": colored(p.accent),
                "text.literal": colored(p.string),
                "text.code.span": colored(p.string),
            },
        });
        json!({
            "name": p.name,
            "mode": if p.dark { "dark" } else { "light" },
            "radius": 6,
            "radius.lg": 8,
            "shadow": false,
            "colors": colors,
            "highlight": highlight,
        })
    }
}

fn rgb(hex: &str) -> [f32; 3] {
    let hex = hex.trim_start_matches('#');
    let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).expect("hex colour") as f32;
    [channel(0), channel(2), channel(4)]
}

fn mix(a: &str, b: &str, share: f32) -> String {
    let (a, b) = (rgb(a), rgb(b));
    let c = |i: usize| (a[i] * share + b[i] * (1. - share)).round() as u8;
    format!("#{:02x}{:02x}{:02x}", c(0), c(1), c(2))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: &str, b: &str) -> f32 {
        let luminance = |hex: &str| {
            let [r, g, b] = rgb(hex).map(|c| {
                let c = c / 255.;
                if c <= 0.04045 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            });
            0.2126 * r + 0.7152 * g + 0.0722 * b
        };
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn text_and_control_edges_meet_wcag_aa() {
        let mut failures = vec![];
        for p in [&LIGHT, &DARK] {
            let backgrounds = [
                ("surface", p.surface),
                ("panel", p.panel),
                ("sidebar", p.sidebar),
            ];
            let mut check = |what: &str, fg: &str, on: &str, bg: &str, min: f32| {
                let ratio = contrast(fg, bg);
                if ratio < min {
                    failures.push(format!("{}: {what} on {on} is {ratio:.2}:1", p.name));
                }
            };
            for (on, bg) in backgrounds {
                for (what, fg) in [
                    ("text", p.text),
                    ("muted text", p.text_muted),
                    ("accent", p.accent),
                    ("danger", p.danger),
                    ("warning", p.warning),
                    ("success", p.success),
                ] {
                    check(what, fg, on, bg, 4.5);
                }
                check("control edge", p.edge, on, bg, 3.);
                check("focus ring", p.focus, on, bg, 3.);
            }
            for (on, bg) in [
                ("hover", p.hover),
                ("pressed", p.pressed),
                ("selection", p.selection),
            ] {
                check("text", p.text, on, bg, 4.5);
            }
            for (on, bg) in [
                ("accent", p.accent),
                ("accent hover", p.accent_hover),
                ("accent pressed", p.accent_pressed),
            ] {
                check("text on accent", p.on_accent, on, bg, 4.5);
            }
            for (what, fg) in [
                ("keyword", p.keyword),
                ("function", p.function),
                ("string", p.string),
                ("number", p.number),
            ] {
                check(what, fg, "surface", p.surface, 4.5);
                check(what, fg, "panel", p.panel, 4.5);
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn both_themes_load() {
        let (light, dark) = themes();
        assert!(!light.mode.is_dark());
        assert!(dark.mode.is_dark());
    }
}
